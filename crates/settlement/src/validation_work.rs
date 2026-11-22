//! Read-only typed validation scope. This is neither model admission nor a
//! permission to execute/pay: fresh funded proofs and independent work remain
//! mandatory. Existing inference and storage jobs cannot use these commitments.
use crate::{
    canonical, commitment, public,
    reference_funding::{Assignment, Reservation, ValidatedFunding},
};
use anyhow::{ensure, Context, Result};
use prost::Message;

pub const MAX_JOB_BYTES: usize = 1024;
pub const PROMPT: &str = "What is the capital of France?";
pub const MAX_TOKENS: u32 = 32;
pub const EXPECTED_TOKENS: &[u32] = &[504, 3575, 282, 4649, 314, 7042, 30, 2];

/// The exact existing installed adapter remains independently checked by the
/// broker. A new service domain cannot silently redefine that adapter identity.
pub fn validation_runtime(adapter: &[u8]) -> Result<[u8; 32]> {
    commitment(adapter)?;
    Ok(blake3::derive_key(
        "dainet/funded-validation-runtime/v1",
        adapter,
    ))
}
pub fn validation_suite() -> [u8; 32] {
    blake3::derive_key(
        "dainet/funded-validation-suite/v1",
        b"smollm2-pinned-greedy-v1\0What is the capital of France?\0max=32\0tokens=504,3575,282,4649,314,7042,30,2",
    )
}

#[derive(Clone, PartialEq, Message)]
pub struct ValidationJob {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub reservation_genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub assignment: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub model: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub payer: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub provider: Vec<u8>,
    #[prost(bytes = "vec", tag = "8")]
    pub request_nonce: Vec<u8>,
    /// Domain-separated digest of the exact canonical signed registry proposal.
    /// A digest alone does not establish signature, eligibility or current scope.
    #[prost(bytes = "vec", tag = "9")]
    pub proposal: Vec<u8>,
    #[prost(bytes = "vec", tag = "10")]
    pub proposer: Vec<u8>,
    #[prost(bytes = "vec", tag = "11")]
    pub adapter: Vec<u8>,
}
impl ValidationJob {
    pub fn decode_canonical(bytes: &[u8]) -> Result<Self> {
        let value: Self = canonical(bytes, MAX_JOB_BYTES)?;
        value.units()?;
        Ok(value)
    }
    pub fn units(&self) -> Result<u64> {
        ensure!(
            self.version == 1 && self.encoded_len() <= MAX_JOB_BYTES,
            "validation job version/size"
        );
        for digest in [
            &self.genesis,
            &self.reservation_genesis,
            &self.assignment,
            &self.model,
            &self.request_nonce,
            &self.proposal,
            &self.adapter,
        ] {
            commitment(digest)?;
        }
        for key in [&self.payer, &self.provider, &self.proposer] {
            public(key)?;
        }
        ensure!(
            self.provider != self.payer && self.provider != self.proposer,
            "validation self-work or proposer execution"
        );
        Ok(1)
    }
    pub fn commitment(&self) -> Result<[u8; 32]> {
        self.units()?;
        Ok(blake3::derive_key(
            "dainet/funded-validation-job/v1",
            &self.encode_to_vec(),
        ))
    }
    pub fn validate_assignment(&self, assignment: &Assignment) -> Result<()> {
        self.units()?;
        assignment.validate_for_rules(8)?;
        ensure!(
            self.genesis == assignment.genesis
                && self.assignment == assignment.id()?
                && self.model == assignment.model
                && assignment.runtime == validation_runtime(&self.adapter)?
                && assignment.suite == validation_suite(),
            "validation assignment/model/adapter scope"
        );
        ensure!(
            !assignment.reviewers.contains(&self.proposer)
                && !assignment.adjudicators.contains(&self.proposer),
            "proposer cannot judge validation work"
        );
        Ok(())
    }
    /// The caller must authenticate the historical assignment and reservation.
    /// This method never discovers trust or admits an executable model.
    pub fn validate_funding(
        &self,
        assignment: &Assignment,
        reservation: &Reservation,
    ) -> Result<()> {
        self.validate_assignment(assignment)?;
        let funding = reservation.funding.as_ref().context("validation funding")?;
        ValidatedFunding::verify_unsigned_decision_for_rules(
            8,
            funding.clone(),
            assignment,
            funding
                .provider_deadline
                .checked_sub(1)
                .context("validation deadline")?,
        )?;
        ensure!(
            self.reservation_genesis == funding.reservation_genesis
                && self.payer == funding.payer
                && self.provider == funding.provider
                && self.commitment()?.as_slice() == funding.job,
            "validation funded scope"
        );
        ensure!(
            funding
                .lines
                .iter()
                .find(|l| l.role == 1)
                .and_then(|l| l.terms.as_ref())
                .is_some_and(|l| l.maximum_units == 1),
            "validation funds exactly one suite execution"
        );
        Ok(())
    }
}
