//! Next experimental funding envelope. Not accepted by the legacy settlement
//! application or public daemon. Validation authenticates terms, not finality,
//! an available balance, an independent committee, or completed work.
use crate::{canonical, charge, commitment, public, wire::Line};
use anyhow::{ensure, Context, Result};
use ed25519_dalek::Signature;
use prost::Message;
use std::collections::BTreeSet;
mod catalog;
mod control;
mod decision;
mod reservations;
mod retirement;
pub use control::{control_signing_bytes, operation, Control, Operation, RoleStart, SignedControl};
pub use decision::{
    aggregate_decision_fragments, aggregate_decision_fragments_for_rules,
    decision_vote_signing_bytes, finalized_outcome, validate_decision_fragment,
    validate_decision_fragment_for_rules, Decision, DecisionCertificate, DecisionVote,
};
pub use reservations::{Reservation, ReservationBook, ReservationGenesis};
pub use retirement::{scoped_intent, scoped_work_id, RETIRED_HOLD_GRACE_BLOCKS};

const DOMAIN: &[u8] = b"dainet/experimental-reference-funding/v1\0";
pub const MAX_FUNDING_BYTES: usize = 16_384;

/// Supplied by the governed assignment adapter, never taken from the payer's
/// transaction as its own authority. Legacy encodings omit registry_policy.
#[derive(Clone, PartialEq, Message)]
pub struct Assignment {
    #[prost(bytes = "vec", tag = "1")]
    pub genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub policy: Vec<u8>,
    #[prost(uint64, tag = "3")]
    pub epoch: u64,
    #[prost(bytes = "vec", tag = "4")]
    pub model: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub runtime: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub suite: Vec<u8>,
    #[prost(bytes = "vec", repeated, tag = "7")]
    pub reviewers: Vec<Vec<u8>>,
    #[prost(bytes = "vec", repeated, tag = "8")]
    pub adjudicators: Vec<Vec<u8>>,
    #[prost(uint64, tag = "9")]
    pub challenge_blocks: u64,
    #[prost(uint64, tag = "10")]
    pub maximum_lifetime_blocks: u64,
    /// Rules v5 only. Exact registry policy digest; never a peer-selected policy.
    #[prost(bytes = "vec", tag = "11")]
    pub registry_policy: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct RoleLine {
    /// 1 compute, 2 reference decision, 3 dispute adjudication.
    #[prost(uint32, tag = "1")]
    pub role: u32,
    #[prost(message, optional, tag = "2")]
    pub terms: Option<Line>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Funding {
    /// 1 reservation/ordered-control semantics; 2 funded decision/payment semantics.
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub payer: Vec<u8>,
    #[prost(uint64, tag = "4")]
    pub sequence: u64,
    #[prost(bytes = "vec", tag = "5")]
    pub intent: Vec<u8>,
    /// Hash of the complete exact governed Assignment, including both committees.
    #[prost(bytes = "vec", tag = "6")]
    pub assignment: Vec<u8>,
    /// Exact ReferenceJob commitment; raw prompts are not placed in the ledger.
    #[prost(bytes = "vec", tag = "7")]
    pub job: Vec<u8>,
    #[prost(bytes = "vec", tag = "8")]
    pub provider: Vec<u8>,
    /// Canonically sorted by (role, payee); all work IDs are unique.
    #[prost(message, repeated, tag = "9")]
    pub lines: Vec<RoleLine>,
    #[prost(uint64, tag = "10")]
    pub maximum_debit: u64,
    #[prost(uint64, tag = "11")]
    pub provider_deadline: u64,
    #[prost(uint64, tag = "12")]
    pub review_deadline: u64,
    #[prost(uint64, tag = "13")]
    pub final_deadline: u64,
    /// Binds initial finite allocations as well as the assignment/network.
    #[prost(bytes = "vec", tag = "14")]
    pub reservation_genesis: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct SignedFunding {
    #[prost(message, optional, tag = "1")]
    pub funding: Option<Funding>,
    #[prost(bytes = "vec", tag = "2")]
    pub signature: Vec<u8>,
}

pub fn signing_bytes(funding: &Funding) -> Vec<u8> {
    [DOMAIN, &funding.encode_to_vec()].concat()
}

impl Assignment {
    pub fn validate_for_rules(&self, rules: u32) -> Result<()> {
        ensure!(matches!(rules, 1..=8), "unsupported assignment rules");
        self.validate()?;
        ensure!(
            if rules >= 5 {
                self.registry_policy.len() == 32
            } else {
                self.registry_policy.is_empty()
            },
            "registry authority requires reservation rules v5 or newer"
        );
        Ok(())
    }
    pub fn validate(&self) -> Result<()> {
        if !self.registry_policy.is_empty() {
            commitment(&self.registry_policy)?;
        }
        for hash in [
            &self.genesis,
            &self.policy,
            &self.model,
            &self.runtime,
            &self.suite,
        ] {
            commitment(hash)?;
        }
        ensure!(self.epoch > 0, "zero assignment epoch");
        ensure!(
            self.challenge_blocks > 0
                && self.maximum_lifetime_blocks <= 1_000_000
                && self.maximum_lifetime_blocks > self.challenge_blocks,
            "assignment deadline bounds"
        );
        let mut all = BTreeSet::new();
        for committee in [&self.reviewers, &self.adjudicators] {
            ensure!((4..=16).contains(&committee.len()), "committee bounds");
            let mut previous: Option<&Vec<u8>> = None;
            for key in committee {
                public(key)?;
                ensure!(
                    previous.is_none_or(|p| p < key),
                    "committee not sorted unique"
                );
                ensure!(all.insert(key), "review/adjudication role collision");
                previous = Some(key);
            }
        }
        Ok(())
    }

    pub fn id(&self) -> Result<Vec<u8>> {
        self.validate()?;
        Ok(blake3::derive_key(
            "dainet/experimental-reference-assignment/v1",
            &self.encode_to_vec(),
        )
        .to_vec())
    }

    pub fn review_quorum(&self) -> Result<usize> {
        self.validate()?;
        Ok(self.reviewers.len() * 2 / 3 + 1)
    }

    pub fn adjudication_quorum(&self) -> Result<usize> {
        self.validate()?;
        Ok(self.adjudicators.len() * 2 / 3 + 1)
    }
}

/// Read-only validated terms for a future atomic reservation transition. This
/// type intentionally grants neither a runtime start nor a payment capability.
pub struct ValidatedFunding {
    terms: Funding,
    reserved: u64,
    line_caps: Vec<u64>,
}
impl ValidatedFunding {
    /// Read-only validation for a payer's unsigned funding preview. This checks
    /// the complete assignment, role, deadline and budget structure but grants
    /// no authority; final signing still requires fresh account/finality proofs.
    pub fn verify_unsigned_decision(
        funding: Funding,
        assignment: &Assignment,
        height: u64,
    ) -> Result<Self> {
        Self::validate_terms(funding, assignment, height, 2)
    }

    /// Explicit rules selection is mandatory; the envelope cannot choose its
    /// own replay/retirement semantics for a legacy caller.
    pub fn verify_unsigned_decision_for_rules(
        rules: u32,
        funding: Funding,
        assignment: &Assignment,
        height: u64,
    ) -> Result<Self> {
        ensure!(matches!(rules, 3..=8), "unsupported funded rules");
        Self::validate_terms(funding, assignment, height, if rules >= 7 { 3 } else { 2 })
    }

    /// Validate the funded review/adjudication rules used by the governed
    /// reference application. This remains read-only and grants no execution.
    pub fn verify_decision(bytes: &[u8], assignment: &Assignment, height: u64) -> Result<Self> {
        Self::verify_version(bytes, assignment, height, 2)
    }

    pub fn verify_decision_for_rules(
        rules: u32,
        bytes: &[u8],
        assignment: &Assignment,
        height: u64,
    ) -> Result<Self> {
        ensure!(matches!(rules, 3..=8), "unsupported funded rules");
        Self::verify_version(bytes, assignment, height, if rules >= 7 { 3 } else { 2 })
    }

    /// Compatibility verifier for the original funding-v1 envelope. New rules
    /// must opt in through the reservation rule version instead of silently
    /// widening what legacy callers accept.
    pub fn verify(bytes: &[u8], assignment: &Assignment, height: u64) -> Result<Self> {
        Self::verify_version(bytes, assignment, height, 1)
    }

    pub(super) fn verify_for_rules(
        bytes: &[u8],
        assignment: &Assignment,
        height: u64,
        funding_version: u32,
    ) -> Result<Self> {
        ensure!(
            matches!(funding_version, 1..=3),
            "unsupported funding version"
        );
        Self::verify_version(bytes, assignment, height, funding_version)
    }

    fn verify_version(
        bytes: &[u8],
        assignment: &Assignment,
        height: u64,
        funding_version: u32,
    ) -> Result<Self> {
        let envelope: SignedFunding = canonical(bytes, MAX_FUNDING_BYTES)?;
        let terms = envelope.funding.context("missing funding")?;
        ensure!(
            terms.version == funding_version,
            "unsupported funding version"
        );
        ensure!(
            terms.genesis == assignment.genesis && terms.assignment == assignment.id()?,
            "assignment mismatch"
        );
        public(&terms.payer)?.verify_strict(
            &signing_bytes(&terms),
            &Signature::from_slice(&envelope.signature)?,
        )?;
        Self::validate_terms(terms, assignment, height, funding_version)
    }

    fn validate_terms(
        terms: Funding,
        assignment: &Assignment,
        height: u64,
        funding_version: u32,
    ) -> Result<Self> {
        ensure!(
            terms.version == funding_version,
            "unsupported funding version"
        );
        ensure!(
            terms.genesis == assignment.genesis && terms.assignment == assignment.id()?,
            "assignment mismatch"
        );
        public(&terms.provider)?;
        ensure!(
            terms.payer != terms.provider && terms.sequence > 0,
            "payer/provider or sequence invalid"
        );
        commitment(&terms.intent)?;
        commitment(&terms.job)?;
        commitment(&terms.reservation_genesis)?;
        if funding_version == 3 {
            ensure!(
                terms.intent == scoped_intent(&terms)?,
                "funding intent scope"
            );
        }
        let challenge_end = terms
            .review_deadline
            .checked_add(assignment.challenge_blocks)
            .context("challenge height overflow")?;
        let maximum_end = height
            .checked_add(assignment.maximum_lifetime_blocks)
            .context("lifetime height overflow")?;
        ensure!(
            height < terms.provider_deadline
                && terms.provider_deadline < terms.review_deadline
                && challenge_end < terms.final_deadline
                && terms.final_deadline <= maximum_end,
            "funding deadlines"
        );
        let expected = 1 + assignment.reviewers.len() + assignment.adjudicators.len();
        ensure!(terms.lines.len() == expected, "incomplete funded roles");
        let mut work_ids = BTreeSet::new();
        let mut participants = BTreeSet::new();
        let mut previous: Option<(u32, &Vec<u8>)> = None;
        let mut reserved = 0_u64;
        let mut caps = Vec::with_capacity(expected);
        for role in &terms.lines {
            let line = role.terms.as_ref().context("missing role terms")?;
            public(&line.payee)?;
            commitment(&line.work_id)?;
            if funding_version == 3 {
                ensure!(
                    line.work_id == scoped_work_id(&terms.intent, role.role, &line.payee)?,
                    "funding work scope"
                );
            }
            ensure!(work_ids.insert(&line.work_id), "duplicate work ID");
            ensure!(
                participants.insert(&line.payee) && line.payee != terms.payer,
                "funding role collision"
            );
            let ordered = (role.role, &line.payee);
            ensure!(
                previous.is_none_or(|p| p < ordered),
                "roles not sorted unique"
            );
            previous = Some(ordered);
            let assigned = match role.role {
                1 => line.payee == terms.provider,
                2 => assignment.reviewers.contains(&line.payee),
                3 => assignment.adjudicators.contains(&line.payee),
                _ => false,
            };
            ensure!(assigned, "unassigned paid role");
            ensure!(
                line.policy == assignment.policy && line.job_commitment == terms.job,
                "role policy/job mismatch"
            );
            // Decisions/adjudication purchase one complete service, never an
            // unbounded count of self-reported cycles or repeated objections.
            ensure!(
                line.maximum_units > 0 && (role.role == 1 || line.maximum_units == 1),
                "role work units"
            );
            let cap = charge(line, line.maximum_units)?;
            ensure!(cap > 0, "unfunded role");
            reserved = reserved
                .checked_add(cap)
                .context("parent budget overflow")?;
            caps.push(cap);
        }
        ensure!(
            reserved <= terms.maximum_debit,
            "parent exceeds payer ceiling"
        );
        Ok(Self {
            terms,
            reserved,
            line_caps: caps,
        })
    }

    pub fn terms(&self) -> &Funding {
        &self.terms
    }
    pub fn reserved(&self) -> u64 {
        self.reserved
    }
    pub fn line_caps(&self) -> &[u64] {
        &self.line_caps
    }
}
