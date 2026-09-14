//! Explicit reservation-rules v2 controls, not legacy funding messages.
use super::reservations::ReservationBook;
use crate::{canonical, commitment, public};
use anyhow::{ensure, Context, Result};
use ed25519_dalek::Signature;
use prost::{Message, Oneof};
const DOMAIN: &[u8] = b"dainet/experimental-reference-control/v1\0";
#[derive(Clone, PartialEq, Message)]
pub struct Operation {
    #[prost(oneof = "operation::Action", tags = "20,21")]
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
    /// 1 start, 2 payer cancellation, 3 provider result commitment.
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
                            !r.result.is_empty() && self.height < f.review_deadline,
                            "review needs committed result and deadline"
                        ),
                        _ => anyhow::bail!("adjudication start needs dispute lifecycle"),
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
