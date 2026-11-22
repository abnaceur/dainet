//! Exact finite two-stage work scopes. Parsing does not authorize execution,
//! model admission, parent spending or payment; those need independently checked
//! funding, durable owner consent and the service's actual execution path.
use crate::{
    canonical, commitment, public,
    reference_funding::{Assignment, Reservation, ValidatedFunding},
};
use anyhow::{ensure, Context, Result};
use prost::Message;

pub const MAX_PARENT: usize = 6144;
pub const MAX_JOB: usize = 16 * 1024;
pub const MAX_CREDITS: u64 = 1_000_000_000;

pub fn pipeline_runtime(adapter: &[u8]) -> Result<[u8; 32]> {
    commitment(adapter)?;
    Ok(blake3::derive_key(
        "dainet/funded-pipeline-runtime/v1",
        adapter,
    ))
}
pub fn pipeline_suite() -> [u8; 32] {
    blake3::derive_key("dainet/funded-pipeline-suite/v1", b"gpt2-fixed-2-layer-32-embedding-16-vocabulary-2-head-128-position/cpu/context<=64/greedy/tokens<=4/exact-independent-stage-v1")
}

#[derive(Clone, PartialEq, Message)]
pub struct Parent {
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
    pub adapter: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub payer: Vec<u8>,
    #[prost(bytes = "vec", repeated, tag = "8")]
    pub providers: Vec<Vec<u8>>,
    #[prost(bytes = "vec", tag = "9")]
    pub nonce: Vec<u8>,
    #[prost(string, tag = "10")]
    pub prompt: String,
    #[prost(uint32, tag = "11")]
    pub max_tokens: u32,
    #[prost(bool, tag = "12")]
    pub hybrid: bool,
    #[prost(uint64, repeated, packed = "true", tag = "13")]
    pub stage_ceilings: Vec<u64>,
    #[prost(uint64, tag = "14")]
    pub maximum_debit: u64,
    #[prost(uint64, tag = "15")]
    pub expires_at: u64,
    #[prost(bytes = "vec", tag = "16")]
    pub profile: Vec<u8>,
}
impl Parent {
    pub fn decode_canonical(bytes: &[u8]) -> Result<Self> {
        let value: Self = canonical(bytes, MAX_PARENT)?;
        value.validate()?;
        Ok(value)
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1 && self.encoded_len() <= MAX_PARENT,
            "pipeline parent version/size"
        );
        for v in [
            &self.genesis,
            &self.reservation_genesis,
            &self.assignment,
            &self.model,
            &self.adapter,
            &self.nonce,
            &self.profile,
        ] {
            commitment(v)?;
        }
        public(&self.payer)?;
        ensure!(
            self.providers.len() == 2 && self.stage_ceilings.len() == 2,
            "exactly two stage providers and ceilings required"
        );
        for key in &self.providers {
            public(key)?;
        }
        ensure!(
            self.providers[0] != self.providers[1]
                && self.providers[1] != self.payer
                && (self.providers[0] == self.payer) == self.hybrid,
            "pipeline provider separation or hybrid scope"
        );
        ensure!(
            !self.prompt.is_empty()
                && self.prompt.len() <= 4096
                && (1..=4).contains(&self.max_tokens)
                && (1..=i64::MAX as u64).contains(&self.expires_at),
            "pipeline prompt/token/expiry bounds"
        );
        ensure!(
            (1..=MAX_CREDITS).contains(&self.maximum_debit),
            "pipeline parent debit bound"
        );
        for (index, ceiling) in self.stage_ceilings.iter().enumerate() {
            ensure!(
                if index == 0 && self.hybrid {
                    *ceiling == 0
                } else {
                    (1..=MAX_CREDITS).contains(ceiling)
                },
                "pipeline stage ceiling"
            );
        }
        let total = self
            .stage_ceilings
            .iter()
            .try_fold(0u64, |n, c| {
                n.checked_add(*c).context("pipeline ceiling overflow")
            })?
            .checked_mul(u64::from(self.max_tokens))
            .context("pipeline total overflow")?;
        ensure!(
            total <= self.maximum_debit,
            "pipeline schedule exceeds approved total"
        );
        Ok(())
    }
    pub fn commitment(&self) -> Result<[u8; 32]> {
        self.validate()?;
        Ok(blake3::derive_key(
            "dainet/funded-pipeline-parent/v1",
            &self.encode_to_vec(),
        ))
    }
    pub fn validate_assignment(&self, assignment: &Assignment) -> Result<()> {
        self.validate()?;
        assignment.validate_for_rules(8)?;
        ensure!(
            self.genesis == assignment.genesis
                && self.assignment == assignment.id()?
                && self.model == assignment.model
                && assignment.runtime == pipeline_runtime(&self.adapter)?
                && assignment.suite == pipeline_suite(),
            "pipeline assignment/model/adapter scope"
        );
        for key in self.providers.iter().chain(std::iter::once(&self.payer)) {
            ensure!(
                !assignment.reviewers.contains(key) && !assignment.adjudicators.contains(key),
                "pipeline route cannot judge its own work"
            );
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct StageJob {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, optional, tag = "2")]
    pub parent: Option<Parent>,
    #[prost(uint32, tag = "3")]
    pub stage: u32,
    #[prost(bytes = "vec", tag = "4")]
    pub generated: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub activation: Vec<u8>,
    #[prost(uint32, tag = "6")]
    pub prompt_tokens: u32,
    /// Exact preceding normalized stage result, checked by the parent controller.
    /// It is a commitment, not a supplied finality or execution proof.
    #[prost(bytes = "vec", tag = "7")]
    pub previous_result: Vec<u8>,
}
impl StageJob {
    pub fn decode_canonical(bytes: &[u8]) -> Result<Self> {
        let value: Self = canonical(bytes, MAX_JOB)?;
        value.validate()?;
        Ok(value)
    }
    pub fn validate(&self) -> Result<&Parent> {
        ensure!(
            self.version == 1 && self.encoded_len() <= MAX_JOB && matches!(self.stage, 1 | 2),
            "pipeline stage version/size"
        );
        let parent = self.parent.as_ref().context("pipeline parent missing")?;
        parent.validate()?;
        ensure!(
            self.generated.len() % 4 == 0
                && self.generated.len() / 4 < parent.max_tokens as usize
                && self
                    .generated
                    .chunks_exact(4)
                    .all(|t| u32::from_le_bytes(t.try_into().unwrap()) < 16),
            "pipeline generated prefix bound"
        );
        if self.stage == 1 && self.generated.is_empty() {
            ensure!(
                self.previous_result.is_empty(),
                "first pipeline stage has no predecessor"
            );
        } else {
            commitment(&self.previous_result)?;
        }
        if self.stage == 1 {
            ensure!(
                self.activation.is_empty() && self.prompt_tokens == 0,
                "stage one cannot supply activations"
            );
        } else {
            let length = self.prompt_tokens as usize + self.generated.len() / 4;
            ensure!(
                self.prompt_tokens > 0
                    && length <= 64
                    && self.activation.len() == length * 128
                    && self
                        .activation
                        .chunks_exact(4)
                        .all(|v| f32::from_le_bytes(v.try_into().unwrap()).is_finite()),
                "pipeline activation context/shape/finite bound"
            );
        }
        Ok(parent)
    }
    pub fn commitment(&self) -> Result<[u8; 32]> {
        self.validate()?;
        Ok(blake3::derive_key(
            "dainet/funded-pipeline-stage/v1",
            &self.encode_to_vec(),
        ))
    }
    pub fn provider(&self) -> Result<&[u8]> {
        Ok(&self.validate()?.providers[self.stage as usize - 1])
    }
    pub fn validate_funding(
        &self,
        assignment: &Assignment,
        reservation: &Reservation,
    ) -> Result<()> {
        let parent = self.validate()?;
        parent.validate_assignment(assignment)?;
        ensure!(
            !(parent.hybrid && self.stage == 1),
            "local hybrid work cannot be paid"
        );
        let funding = reservation.funding.as_ref().context("pipeline funding")?;
        ValidatedFunding::verify_unsigned_decision_for_rules(
            8,
            funding.clone(),
            assignment,
            funding
                .provider_deadline
                .checked_sub(1)
                .context("pipeline funding deadline")?,
        )?;
        ensure!(
            funding.reservation_genesis == parent.reservation_genesis
                && funding.payer == parent.payer
                && funding.provider == self.provider()?
                && funding.job == self.commitment()?
                && funding.maximum_debit <= parent.stage_ceilings[self.stage as usize - 1],
            "pipeline funded stage scope/ceiling"
        );
        ensure!(
            funding
                .lines
                .iter()
                .find(|l| l.role == 1)
                .and_then(|l| l.terms.as_ref())
                .is_some_and(|l| l.maximum_units == 1),
            "pipeline funds one completed stage"
        );
        Ok(())
    }
}
