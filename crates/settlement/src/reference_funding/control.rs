//! Explicit reservation controls. Rules v2 preserve start/result/cancel semantics;
//! rules v3 add funded review certificates, bounded challenges and adjudication.
use super::{reservations::ReservationBook, DecisionCertificate};
use crate::{canonical, commitment, public};
use anyhow::{ensure, Context, Result};
use ed25519_dalek::Signature;
use prost::{Message, Oneof};
const DOMAIN: &[u8] = b"dainet/experimental-reference-control/v1\0";
#[derive(Clone, PartialEq, Message)]
pub struct Operation {
    #[prost(oneof = "operation::Action", tags = "20,21,22,23")]
    pub action: Option<operation::Action>,
}
pub mod operation {
    use super::*;
    #[derive(Clone, PartialEq, Oneof)]
    pub enum Action {
        #[prost(bytes = "vec", tag = "20")]
        Fund(Vec<u8>),
        #[prost(message, tag = "21")]
        Control(SignedControl),
        #[prost(message, tag = "22")]
        Review(DecisionCertificate),
        #[prost(message, tag = "23")]
        Adjudicate(DecisionCertificate),
    }
}
#[derive(Clone, PartialEq, Message)]
pub struct Control {
    #[prost(bytes = "vec", tag = "1")]
    pub genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub issuer: Vec<u8>,
    #[prost(uint64, tag = "3")]
    pub sequence: u64,
    #[prost(bytes = "vec", tag = "4")]
    pub intent: Vec<u8>,
    /// 1 start, 2 payer cancellation, 3 provider result, 4 review challenge.
    #[prost(uint32, tag = "5")]
    pub action: u32,
    #[prost(bytes = "vec", tag = "6")]
    pub work_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub nonce: Vec<u8>,
    #[prost(bytes = "vec", tag = "8")]
    pub result: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct SignedControl {
    #[prost(message, optional, tag = "1")]
    pub command: Option<Control>,
    #[prost(bytes = "vec", tag = "2")]
    pub signature: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct RoleStart {
    #[prost(bytes = "vec", tag = "1")]
    pub work_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub nonce: Vec<u8>,
    #[prost(uint64, tag = "3")]
    pub height: u64,
}
pub fn control_signing_bytes(c: &Control) -> Vec<u8> {
    [DOMAIN, &c.encode_to_vec()].concat()
}
impl ReservationBook {
    pub(super) fn operation(&mut self, bytes: &[u8]) -> Result<()> {
        if self.version == 1 {
            return self.reserve(bytes);
        }
        let op: Operation = canonical(bytes, super::MAX_FUNDING_BYTES)?;
        match op.action.context("missing operation")? {
            operation::Action::Fund(bytes) => self.reserve(&bytes),
            operation::Action::Control(signed) => self.control(signed),
            operation::Action::Review(certificate) => self.decision_certificate(certificate, 1),
            operation::Action::Adjudicate(certificate) => self.decision_certificate(certificate, 2),
        }
    }
    fn control(&mut self, signed: SignedControl) -> Result<()> {
        let c = signed.command.context("missing control")?;
        ensure!(c.genesis == self.id, "foreign control genesis");
        public(&c.issuer)?.verify_strict(
            &control_signing_bytes(&c),
            &Signature::from_slice(&signed.signature)?,
        )?;
        let account = self
            .accounts
            .get(&c.issuer)
            .context("unknown participant")?;
        ensure!(
            c.sequence
                == account
                    .sequence
                    .checked_add(1)
                    .context("sequence exhausted")?,
            "control sequence"
        );
        let assignment_id = &self
            .reservations
            .get(&c.intent)
            .context("unknown reservation")?
            .funding
            .as_ref()
            .context("missing funding")?
            .assignment;
        let assignment = self.assignment_for(assignment_id)?.clone();
        let r = self
            .reservations
            .get_mut(&c.intent)
            .context("unknown reservation")?;
        let f = r.funding.as_ref().context("missing funding")?;
        ensure!(
            r.remaining > 0 && self.height < f.final_deadline,
            "reservation closed"
        );
        if c.action == 2 {
            ensure!(
                c.issuer == f.payer
                    && c.work_id.is_empty()
                    && c.nonce.is_empty()
                    && c.result.is_empty()
                    && !r.cancelled,
                "invalid payer cancellation"
            );
            r.cancelled = true;
        } else if c.action == 4 {
            ensure!(self.version >= 3, "review challenges require rules v3");
            ensure!(
                c.work_id.is_empty()
                    && c.nonce.is_empty()
                    && r.review.is_some()
                    && r.challenge.is_empty()
                    && r.settle_at > self.height
                    && (c.issuer == f.payer
                        || c.issuer == f.provider
                        || assignment.reviewers.contains(&c.issuer)),
                "invalid review challenge"
            );
            commitment(&c.result)?;
            r.challenge = c.result;
            r.settle_at = 0;
        } else {
            commitment(&c.work_id)?;
            commitment(&c.nonce)?;
            let role = f
                .lines
                .iter()
                .find(|r| {
                    r.terms
                        .as_ref()
                        .is_some_and(|t| t.work_id == c.work_id && t.payee == c.issuer)
                })
                .context("unassigned role")?;
            match c.action {
                1 => {
                    ensure!(
                        !r.cancelled && r.result_conflict.is_empty() && c.result.is_empty(),
                        "starts stopped or malformed"
                    );
                    ensure!(
                        !r.starts.iter().any(|s| s.work_id == c.work_id),
                        "role already started"
                    );
                    match role.role {
                        1 => ensure!(self.height < f.provider_deadline, "provider start deadline"),
                        2 => ensure!(
                            !r.result.is_empty()
                                && r.review.is_none()
                                && self.height < f.review_deadline,
                            "review needs committed result and deadline"
                        ),
                        3 => ensure!(
                            self.version >= 3
                                && !r.challenge.is_empty()
                                && r.adjudication.is_none()
                                && r.adjudication_conflict.is_empty()
                                && self.height < f.final_deadline,
                            "adjudication needs active dispute and deadline"
                        ),
                        _ => anyhow::bail!("unsupported funded role"),
                    }
                    r.starts.push(RoleStart {
                        work_id: c.work_id,
                        nonce: c.nonce,
                        height: self.height,
                    });
                    r.starts.sort_by(|a, b| a.work_id.cmp(&b.work_id));
                }
                3 => {
                    ensure!(
                        role.role == 1 && self.height < f.provider_deadline,
                        "provider result role/deadline"
                    );
                    commitment(&c.result)?;
                    ensure!(
                        r.starts
                            .iter()
                            .any(|s| s.work_id == c.work_id && s.nonce == c.nonce),
                        "result lacks matching committed start"
                    );
                    if r.result.is_empty() {
                        r.result = c.result;
                    } else {
                        ensure!(
                            r.result != c.result && r.result_conflict.is_empty(),
                            "duplicate result/conflict"
                        );
                        r.result_conflict = c.result;
                    }
                }
                _ => anyhow::bail!("unsupported control"),
            }
        }
        self.accounts
            .get_mut(&c.issuer)
            .context("missing participant")?
            .sequence = c.sequence;
        Ok(())
    }
}
