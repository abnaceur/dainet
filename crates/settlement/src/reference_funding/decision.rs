//! Rules-v3 funded reference decisions and finalization. This remains an
//! experimental ordered-state transition: callers must supply authenticated
//! finality separately and public daemon activation remains disabled.
use super::{Reservation, ReservationBook};
use crate::{charge, commitment, public};
use anyhow::{ensure, Context, Result};
use ed25519_dalek::Signature;
use prost::Message;
use std::collections::BTreeSet;

const DECISION_DOMAIN: &[u8] = b"dainet/experimental-reference-decision/v1\0";

/// Projection only: the caller must authenticate this reservation and height
/// through finality proofs. Uses the same payout calculation as ordered state.
pub fn finalized_outcome(reservation: &Reservation, height: u64) -> Result<(bool, u64, u64)> {
    ensure!(reservation.remaining == 0, "reservation is still open");
    let funding = reservation.funding.as_ref().context("missing funding")?;
    let reserved = funding.lines.iter().try_fold(0_u64, |total, line| {
        let terms = line.terms.as_ref().context("missing terms")?;
        total
            .checked_add(charge(terms, terms.maximum_units)?)
            .context("reserved overflow")
    })?;
    ensure!(
        reserved <= funding.maximum_debit,
        "reserved exceeds approval"
    );
    let certificate = if reservation.settle_at > 0 && height >= reservation.settle_at {
        if reservation.adjudication_conflict.is_empty() && reservation.adjudication.is_some() {
            reservation.adjudication.as_ref()
        } else if reservation.challenge.is_empty() {
            reservation.review.as_ref()
        } else {
            None
        }
    } else {
        None
    };
    if let Some(certificate) = certificate {
        let payouts = ReservationBook::certificate_payouts(reservation, certificate)?;
        let charged = payouts.iter().try_fold(0_u64, |total, (_, amount)| {
            total.checked_add(*amount).context("payout overflow")
        })?;
        ensure!(charged <= reserved, "charge exceeds reservation");
        Ok((
            certificate
                .decision
                .as_ref()
                .context("missing decision")?
                .accepted,
            charged,
            reserved - charged,
        ))
    } else {
        ensure!(
            height >= funding.final_deadline,
            "closed reservation lacks final outcome"
        );
        Ok((false, 0, reserved))
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct Decision {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    /// 1 initial review, 2 adjudication.
    #[prost(uint32, tag = "2")]
    pub phase: u32,
    #[prost(bytes = "vec", tag = "3")]
    pub genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub intent: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub assignment: Vec<u8>,
    #[prost(uint64, tag = "6")]
    pub assignment_epoch: u64,
    #[prost(bytes = "vec", tag = "7")]
    pub job: Vec<u8>,
    #[prost(bytes = "vec", tag = "8")]
    pub suite: Vec<u8>,
    #[prost(bytes = "vec", tag = "9")]
    pub provider_work_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "10")]
    pub provider_start_nonce: Vec<u8>,
    #[prost(bytes = "vec", tag = "11")]
    pub provider_result: Vec<u8>,
    #[prost(bytes = "vec", tag = "12")]
    pub expected_result: Vec<u8>,
    #[prost(bool, tag = "13")]
    pub accepted: bool,
    #[prost(uint64, tag = "14")]
    pub provider_units: u64,
    /// Empty for initial review. Adjudication binds the exact committed challenge.
    #[prost(bytes = "vec", tag = "15")]
    pub challenge: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct DecisionVote {
    #[prost(bytes = "vec", tag = "1")]
    pub key: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub work_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub start_nonce: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub signature: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct DecisionCertificate {
    #[prost(message, optional, tag = "1")]
    pub decision: Option<Decision>,
    #[prost(message, repeated, tag = "2")]
    pub votes: Vec<DecisionVote>,
}

pub fn decision_vote_signing_bytes(
    decision: &Decision,
    work_id: &[u8],
    start_nonce: &[u8],
) -> Vec<u8> {
    let mut bytes = DECISION_DOMAIN.to_vec();
    bytes.extend(decision.encode_to_vec());
    bytes.extend_from_slice(work_id);
    bytes.extend_from_slice(start_nonce);
    bytes
}

fn same_verdict(left: &Decision, right: &Decision) -> bool {
    left.provider_result == right.provider_result
        && left.expected_result == right.expected_result
        && left.accepted == right.accepted
        && left.provider_units == right.provider_units
}

/// Validate one independently signed committee fragment without requiring a
/// quorum. This lets bounded orchestrators discard malformed/duplicate traffic
/// before selecting an exact-decision quorum; final aggregation revalidates all
/// inputs and remains authoritative.
pub fn validate_decision_fragment(
    assignment: &super::Assignment,
    reservation: &Reservation,
    phase: u32,
    height: u64,
    fragment: &DecisionCertificate,
) -> Result<(Decision, DecisionVote)> {
    validate_decision_fragment_for_rules(3, assignment, reservation, phase, height, fragment)
}

pub fn validate_decision_fragment_for_rules(
    rules: u32,
    assignment: &super::Assignment,
    reservation: &Reservation,
    phase: u32,
    height: u64,
    fragment: &DecisionCertificate,
) -> Result<(Decision, DecisionVote)> {
    ensure!(matches!(rules, 3..=8), "unsupported funded rules");
    assignment.validate()?;
    ensure!(matches!(phase, 1 | 2), "decision phase");
    let funding = reservation.funding.as_ref().context("missing funding")?;
    ensure!(
        funding.version == if rules >= 7 { 3 } else { 2 }
            && funding.assignment == assignment.id()?
            && funding.provider != funding.payer
            && reservation.remaining > 0
            && reservation.result_conflict.is_empty()
            && !reservation.result.is_empty(),
        "reservation is not decision-ready"
    );
    ensure!(
        (phase == 1
            && reservation.review.is_none()
            && reservation.challenge.is_empty()
            && height < funding.review_deadline)
            || (phase == 2
                && !reservation.challenge.is_empty()
                && reservation.adjudication.is_none()
                && reservation.adjudication_conflict.is_empty()
                && height < funding.final_deadline),
        "decision phase is not active"
    );
    ensure!(fragment.votes.len() == 1, "fragment must contain one vote");
    let candidate = fragment
        .decision
        .as_ref()
        .context("fragment missing decision")?;
    let provider = funding
        .lines
        .iter()
        .find(|entry| entry.role == 1)
        .and_then(|entry| entry.terms.as_ref())
        .context("missing funded provider line")?;
    ensure!(
        candidate.version == 1
            && candidate.phase == phase
            && candidate.genesis == funding.reservation_genesis
            && candidate.intent == funding.intent
            && candidate.assignment == funding.assignment
            && candidate.assignment_epoch == assignment.epoch
            && candidate.job == funding.job
            && candidate.suite == assignment.suite
            && candidate.provider_work_id == provider.work_id
            && candidate.provider_start_nonce.len() == 32
            && reservation.starts.iter().any(|start| {
                start.work_id == provider.work_id && start.nonce == candidate.provider_start_nonce
            })
            && candidate.provider_result == reservation.result
            && ((phase == 1 && candidate.challenge.is_empty())
                || (phase == 2 && candidate.challenge == reservation.challenge)),
        "decision fragment scope mismatch"
    );
    if candidate.accepted {
        ensure!(
            candidate.expected_result == reservation.result
                && candidate.provider_units > 0
                && candidate.provider_units <= provider.maximum_units,
            "invalid accepted decision"
        );
    } else {
        ensure!(
            candidate.expected_result.len() == 32
                && candidate.expected_result != reservation.result
                && candidate.provider_units == 0,
            "invalid rejected decision"
        );
    }
    let (committee, role) = if phase == 1 {
        (&assignment.reviewers, 2)
    } else {
        (&assignment.adjudicators, 3)
    };
    let vote = fragment.votes[0].clone();
    ensure!(
        committee.contains(&vote.key) && vote.key != funding.payer && vote.key != funding.provider,
        "unauthorized decision voter"
    );
    let line = funding
        .lines
        .iter()
        .find(|entry| {
            entry.role == role
                && entry
                    .terms
                    .as_ref()
                    .is_some_and(|terms| terms.payee == vote.key && terms.work_id == vote.work_id)
        })
        .and_then(|entry| entry.terms.as_ref())
        .context("decision vote is not funded")?;
    ensure!(
        line.maximum_units == 1
            && line.policy == assignment.policy
            && line.job_commitment == funding.job
            && reservation
                .starts
                .iter()
                .any(|start| { start.work_id == vote.work_id && start.nonce == vote.start_nonce }),
        "decision vote lacks exact funded start"
    );
    public(&vote.key)?.verify_strict(
        &decision_vote_signing_bytes(candidate, &vote.work_id, &vote.start_nonce),
        &Signature::from_slice(&vote.signature)?,
    )?;
    Ok((candidate.clone(), vote))
}

/// Combine independently signed single-vote fragments after checking their
/// funded committee role, exact finalized start and identical verdict. The
/// ordered application remains authoritative and revalidates the certificate.
pub fn aggregate_decision_fragments(
    assignment: &super::Assignment,
    reservation: &Reservation,
    phase: u32,
    height: u64,
    fragments: &[DecisionCertificate],
) -> Result<DecisionCertificate> {
    aggregate_decision_fragments_for_rules(3, assignment, reservation, phase, height, fragments)
}

pub fn aggregate_decision_fragments_for_rules(
    rules: u32,
    assignment: &super::Assignment,
    reservation: &Reservation,
    phase: u32,
    height: u64,
    fragments: &[DecisionCertificate],
) -> Result<DecisionCertificate> {
    ensure!(matches!(rules, 3..=8), "unsupported funded rules");
    assignment.validate()?;
    ensure!(matches!(phase, 1 | 2), "decision phase");
    let funding = reservation.funding.as_ref().context("missing funding")?;
    ensure!(
        funding.version == if rules >= 7 { 3 } else { 2 }
            && funding.assignment == assignment.id()?
            && funding.provider != funding.payer
            && reservation.remaining > 0
            && reservation.result_conflict.is_empty()
            && !reservation.result.is_empty(),
        "reservation is not decision-ready"
    );
    ensure!(
        (phase == 1
            && reservation.review.is_none()
            && reservation.challenge.is_empty()
            && height < funding.review_deadline)
            || (phase == 2
                && !reservation.challenge.is_empty()
                && reservation.adjudication.is_none()
                && reservation.adjudication_conflict.is_empty()
                && height < funding.final_deadline),
        "decision phase is not active"
    );
    let provider = funding
        .lines
        .iter()
        .find(|entry| entry.role == 1)
        .and_then(|entry| entry.terms.as_ref())
        .context("missing funded provider line")?;
    let (committee, role, quorum) = if phase == 1 {
        (&assignment.reviewers, 2, assignment.review_quorum()?)
    } else {
        (
            &assignment.adjudicators,
            3,
            assignment.adjudication_quorum()?,
        )
    };
    ensure!(
        fragments.len() >= quorum && fragments.len() <= committee.len(),
        "decision quorum not reached"
    );
    let mut decision: Option<Decision> = None;
    let mut votes = Vec::with_capacity(fragments.len());
    let mut seen = BTreeSet::new();
    for fragment in fragments {
        ensure!(fragment.votes.len() == 1, "fragment must contain one vote");
        let candidate = fragment
            .decision
            .as_ref()
            .context("fragment missing decision")?;
        ensure!(
            candidate.version == 1
                && candidate.phase == phase
                && candidate.genesis == funding.reservation_genesis
                && candidate.intent == funding.intent
                && candidate.assignment == funding.assignment
                && candidate.assignment_epoch == assignment.epoch
                && candidate.job == funding.job
                && candidate.suite == assignment.suite
                && candidate.provider_work_id == provider.work_id
                && candidate.provider_start_nonce.len() == 32
                && reservation.starts.iter().any(|start| {
                    start.work_id == provider.work_id
                        && start.nonce == candidate.provider_start_nonce
                })
                && candidate.provider_result == reservation.result
                && ((phase == 1 && candidate.challenge.is_empty())
                    || (phase == 2 && candidate.challenge == reservation.challenge)),
            "decision fragment scope mismatch"
        );
        if candidate.accepted {
            ensure!(
                candidate.expected_result == reservation.result
                    && candidate.provider_units > 0
                    && candidate.provider_units <= provider.maximum_units,
                "invalid accepted decision"
            );
        } else {
            ensure!(
                candidate.expected_result.len() == 32
                    && candidate.expected_result != reservation.result
                    && candidate.provider_units == 0,
                "invalid rejected decision"
            );
        }
        ensure!(
            decision
                .as_ref()
                .is_none_or(|existing| existing == candidate),
            "decision fragments disagree"
        );
        decision.get_or_insert_with(|| candidate.clone());
        let vote = fragment.votes[0].clone();
        ensure!(
            seen.insert(vote.key.clone())
                && committee.contains(&vote.key)
                && vote.key != funding.payer
                && vote.key != funding.provider,
            "unauthorized or duplicate decision voter"
        );
        let line = funding
            .lines
            .iter()
            .find(|entry| {
                entry.role == role
                    && entry.terms.as_ref().is_some_and(|terms| {
                        terms.payee == vote.key && terms.work_id == vote.work_id
                    })
            })
            .and_then(|entry| entry.terms.as_ref())
            .context("decision vote is not funded")?;
        ensure!(
            line.maximum_units == 1
                && line.policy == assignment.policy
                && line.job_commitment == funding.job
                && reservation.starts.iter().any(|start| {
                    start.work_id == vote.work_id && start.nonce == vote.start_nonce
                }),
            "decision vote lacks exact funded start"
        );
        public(&vote.key)?.verify_strict(
            &decision_vote_signing_bytes(candidate, &vote.work_id, &vote.start_nonce),
            &Signature::from_slice(&vote.signature)?,
        )?;
        votes.push(vote);
    }
    votes.sort_by(|left, right| left.key.cmp(&right.key));
    let certificate = DecisionCertificate { decision, votes };
    ensure!(
        certificate.encoded_len() <= super::MAX_FUNDING_BYTES,
        "decision certificate exceeds bound"
    );
    Ok(certificate)
}

impl ReservationBook {
    fn validate_decision_certificate(
        &self,
        certificate: &DecisionCertificate,
        phase: u32,
    ) -> Result<Decision> {
        ensure!(self.version >= 3, "decisions require reservation rules v3");
        let decision = certificate
            .decision
            .as_ref()
            .context("missing funded decision")?;
        ensure!(
            decision.version == 1 && decision.phase == phase,
            "decision version/phase"
        );
        let reservation = self
            .reservations
            .get(&decision.intent)
            .context("unknown decision reservation")?;
        let funding = reservation.funding.as_ref().context("missing funding")?;
        let assignment = self.assignment_for(&funding.assignment)?;
        ensure!(
            reservation.remaining > 0
                && decision.genesis == self.id
                && decision.assignment == funding.assignment
                && decision.assignment_epoch == assignment.epoch
                && decision.job == funding.job
                && decision.suite == assignment.suite,
            "decision scope mismatch"
        );
        ensure!(
            reservation.result_conflict.is_empty()
                && !reservation.result.is_empty()
                && decision.provider_result == reservation.result,
            "provider result unavailable or equivocated"
        );
        commitment(&decision.provider_work_id)?;
        commitment(&decision.provider_start_nonce)?;
        commitment(&decision.provider_result)?;
        commitment(&decision.expected_result)?;
        let provider = funding
            .lines
            .iter()
            .find(|role| role.role == 1)
            .and_then(|role| role.terms.as_ref())
            .context("missing provider line")?;
        ensure!(
            provider.payee == funding.provider
                && provider.work_id == decision.provider_work_id
                && reservation.starts.iter().any(|start| {
                    start.work_id == decision.provider_work_id
                        && start.nonce == decision.provider_start_nonce
                }),
            "decision lacks exact provider start"
        );
        if decision.accepted {
            ensure!(
                decision.expected_result == decision.provider_result
                    && decision.provider_units > 0
                    && decision.provider_units <= provider.maximum_units,
                "accepted decision result/units"
            );
        } else {
            ensure!(
                decision.expected_result != decision.provider_result
                    && decision.provider_units == 0,
                "rejected decision result/units"
            );
        }
        let (committee, role, quorum) = match phase {
            1 => {
                ensure!(
                    decision.challenge.is_empty() && self.height < funding.review_deadline,
                    "initial review challenge/deadline"
                );
                (&assignment.reviewers, 2, assignment.review_quorum()?)
            }
            2 => {
                ensure!(
                    !reservation.challenge.is_empty()
                        && decision.challenge == reservation.challenge
                        && self.height < funding.final_deadline,
                    "adjudication challenge/deadline"
                );
                (
                    &assignment.adjudicators,
                    3,
                    assignment.adjudication_quorum()?,
                )
            }
            _ => anyhow::bail!("unsupported decision phase"),
        };
        ensure!(
            certificate.votes.len() >= quorum && certificate.votes.len() <= committee.len(),
            "decision quorum"
        );
        let mut previous: Option<&Vec<u8>> = None;
        let mut seen = BTreeSet::new();
        for vote in &certificate.votes {
            public(&vote.key)?;
            commitment(&vote.work_id)?;
            commitment(&vote.start_nonce)?;
            ensure!(
                committee.contains(&vote.key)
                    && vote.key != funding.payer
                    && vote.key != funding.provider
                    && previous.is_none_or(|key| key < &vote.key)
                    && seen.insert(&vote.key),
                "decision voter authorization/order"
            );
            previous = Some(&vote.key);
            let line = funding
                .lines
                .iter()
                .find(|entry| {
                    entry.role == role
                        && entry.terms.as_ref().is_some_and(|terms| {
                            terms.payee == vote.key && terms.work_id == vote.work_id
                        })
                })
                .and_then(|entry| entry.terms.as_ref())
                .context("decision vote not funded")?;
            ensure!(
                reservation.starts.iter().any(|start| {
                    start.work_id == line.work_id && start.nonce == vote.start_nonce
                }),
                "decision vote lacks exact committed start"
            );
            public(&vote.key)?.verify_strict(
                &decision_vote_signing_bytes(decision, &vote.work_id, &vote.start_nonce),
                &Signature::from_slice(&vote.signature)?,
            )?;
        }
        Ok(decision.clone())
    }

    pub(super) fn decision_certificate(
        &mut self,
        certificate: DecisionCertificate,
        phase: u32,
    ) -> Result<()> {
        let decision = self.validate_decision_certificate(&certificate, phase)?;
        let challenge_blocks = self.assignment_for(&decision.assignment)?.challenge_blocks;
        let reservation = self
            .reservations
            .get_mut(&decision.intent)
            .context("missing decision reservation")?;
        match phase {
            1 => {
                if let Some(existing) = &reservation.review {
                    if existing == &certificate
                        || (self.version >= 6 && existing.decision.as_ref() == Some(&decision))
                    {
                        return Ok(());
                    }
                    ensure!(
                        reservation.conflicting_review.is_none(),
                        "multiple review conflicts"
                    );
                    let conflict = blake3::derive_key(
                        "dainet/experimental-reference-review-conflict/v1",
                        &certificate.encode_to_vec(),
                    )
                    .to_vec();
                    reservation.challenge = conflict;
                    reservation.conflicting_review = Some(certificate);
                    reservation.settle_at = 0;
                    return Ok(());
                }
                reservation.review = Some(certificate);
                reservation.settle_at = self
                    .height
                    .checked_add(challenge_blocks)
                    .context("review settlement height overflow")?;
            }
            2 => {
                if let Some(existing) = &reservation.adjudication {
                    if existing == &certificate
                        || (self.version >= 6 && existing.decision.as_ref() == Some(&decision))
                    {
                        return Ok(());
                    }
                    ensure!(
                        reservation.adjudication_conflict.is_empty(),
                        "multiple adjudication conflicts"
                    );
                    reservation.adjudication_conflict = blake3::derive_key(
                        "dainet/experimental-reference-adjudication-conflict/v1",
                        &certificate.encode_to_vec(),
                    )
                    .to_vec();
                    reservation.settle_at = 0;
                    return Ok(());
                }
                reservation.adjudication = Some(certificate);
                reservation.settle_at = self
                    .height
                    .checked_add(1)
                    .context("settle height overflow")?;
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn role_amount(reservation: &Reservation, role: u32, payee: &[u8], units: u64) -> Result<u64> {
        let funding = reservation.funding.as_ref().context("missing funding")?;
        let terms = funding
            .lines
            .iter()
            .find(|entry| {
                entry.role == role
                    && entry
                        .terms
                        .as_ref()
                        .is_some_and(|terms| terms.payee == payee)
            })
            .and_then(|entry| entry.terms.as_ref())
            .context("unfunded settlement role")?;
        charge(terms, units)
    }

    fn certificate_payouts(
        reservation: &Reservation,
        final_certificate: &DecisionCertificate,
    ) -> Result<Vec<(Vec<u8>, u64)>> {
        let funding = reservation.funding.as_ref().context("missing funding")?;
        let decision = final_certificate
            .decision
            .as_ref()
            .context("missing final decision")?;
        let mut payouts: Vec<(Vec<u8>, u64)> = Vec::new();
        if decision.accepted {
            payouts.push((
                funding.provider.clone(),
                Self::role_amount(reservation, 1, &funding.provider, decision.provider_units)?,
            ));
        }
        let review_is_payable = reservation.review.as_ref().is_some_and(|certificate| {
            certificate
                .decision
                .as_ref()
                .is_some_and(|initial| same_verdict(initial, decision))
        });
        if review_is_payable {
            for vote in &reservation.review.as_ref().expect("checked review").votes {
                payouts.push((
                    vote.key.clone(),
                    Self::role_amount(reservation, 2, &vote.key, 1)?,
                ));
            }
        }
        if decision.phase == 2 {
            for vote in &final_certificate.votes {
                payouts.push((
                    vote.key.clone(),
                    Self::role_amount(reservation, 3, &vote.key, 1)?,
                ));
            }
        }
        Ok(payouts)
    }

    fn finalize_certificate(
        &mut self,
        intent: &[u8],
        final_certificate: DecisionCertificate,
    ) -> Result<()> {
        let reservation = self
            .reservations
            .get(intent)
            .context("missing final reservation")?
            .clone();
        let funding = reservation.funding.as_ref().context("missing funding")?;
        let payouts = Self::certificate_payouts(&reservation, &final_certificate)?;
        let total = payouts.iter().try_fold(0_u64, |sum, (_, amount)| {
            sum.checked_add(*amount).context("payout overflow")
        })?;
        ensure!(total <= reservation.remaining, "payout exceeds reservation");
        let mut unique = BTreeSet::new();
        for (payee, amount) in &payouts {
            ensure!(unique.insert(payee), "duplicate payout recipient");
            let account = self
                .accounts
                .get_mut(payee)
                .context("missing payout account")?;
            crate::account_totals::AccountTotals::receive(account, *amount)?;
            account.available = account
                .available
                .checked_add(*amount)
                .context("payout balance overflow")?;
        }
        let refund = reservation.remaining - total;
        let payer = self
            .accounts
            .get_mut(&funding.payer)
            .context("missing payer")?;
        crate::account_totals::AccountTotals::close(payer, reservation.remaining, total)?;
        payer.available = payer
            .available
            .checked_add(refund)
            .context("refund overflow")?;
        self.reservations
            .get_mut(intent)
            .context("missing final reservation")?
            .remaining = 0;
        Ok(())
    }

    fn refund_intent(&mut self, intent: &[u8]) -> Result<()> {
        let reservation = self
            .reservations
            .get(intent)
            .context("missing refund reservation")?
            .clone();
        if reservation.remaining == 0 {
            return Ok(());
        }
        let funding = reservation.funding.as_ref().context("missing funding")?;
        let payer = self
            .accounts
            .get_mut(&funding.payer)
            .context("missing payer")?;
        crate::account_totals::AccountTotals::close(payer, reservation.remaining, 0)?;
        payer.available = payer
            .available
            .checked_add(reservation.remaining)
            .context("refund overflow")?;
        self.reservations
            .get_mut(intent)
            .context("missing refund reservation")?
            .remaining = 0;
        Ok(())
    }

    pub(super) fn advance_v3(&mut self) -> Result<()> {
        let intents: Vec<Vec<u8>> = self.reservations.keys().cloned().collect();
        for intent in intents {
            enum Action {
                Finalize(Box<DecisionCertificate>),
                Refund,
                None,
            }
            let action = {
                let reservation = self
                    .reservations
                    .get(&intent)
                    .context("missing reservation")?;
                if reservation.remaining == 0 {
                    Action::None
                } else {
                    let funding = reservation.funding.as_ref().context("missing funding")?;
                    if reservation.adjudication_conflict.is_empty()
                        && reservation.adjudication.is_some()
                        && reservation.settle_at > 0
                        && self.height >= reservation.settle_at
                    {
                        Action::Finalize(Box::new(
                            reservation.adjudication.clone().expect("checked"),
                        ))
                    } else if reservation.challenge.is_empty()
                        && reservation.review.is_some()
                        && reservation.settle_at > 0
                        && self.height >= reservation.settle_at
                    {
                        Action::Finalize(Box::new(reservation.review.clone().expect("checked")))
                    } else if self.height >= funding.final_deadline {
                        Action::Refund
                    } else {
                        Action::None
                    }
                }
            };
            match action {
                Action::Finalize(certificate) => {
                    self.finalize_certificate(&intent, *certificate)?
                }
                Action::Refund => self.refund_intent(&intent)?,
                Action::None => {}
            }
        }
        self.check_conservation()
    }
}
