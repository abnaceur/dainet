//! Signed, non-authorizing quotes for governed reference work. The caller must
//! supply a locally authenticated assignment/height; these bytes confer no trust.
use anyhow::{ensure, Context, Result};
use dainet_settlement::{
    reference_funding::{Assignment, Funding, RoleLine, ValidatedFunding},
    wire::Line,
};
use prost::Message;
use std::collections::BTreeMap;

pub const QUOTE_OPERATION: u32 = 68;
pub const REQUEST_KIND: u32 = 21;
pub const QUOTE_KIND: u32 = 22;
pub const MAX_PLAN: usize = 24_576;
pub const MAX_SPECIFICATION: usize = 20 * 1024;
pub const MAX_QUOTE_REQUEST: usize = MAX_SPECIFICATION + 16;

#[derive(Clone, PartialEq, Message)]
pub struct Specification {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(string, tag = "2")]
    pub network: String,
    #[prost(string, tag = "3")]
    pub fingerprint: String,
    #[prost(bytes = "vec", tag = "4")]
    pub genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub reservation_genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub assignment: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub payer: Vec<u8>,
    #[prost(bytes = "vec", tag = "8")]
    pub provider: Vec<u8>,
    #[prost(bytes = "vec", tag = "9")]
    pub intent: Vec<u8>,
    #[prost(bytes = "vec", tag = "10")]
    pub job: Vec<u8>,
    #[prost(uint32, tag = "11")]
    pub maximum_output_tokens: u32,
    #[prost(uint64, tag = "12")]
    pub maximum_debit: u64,
    #[prost(uint64, tag = "13")]
    pub sequence: u64,
    #[prost(uint64, tag = "14")]
    pub provider_deadline: u64,
    #[prost(uint64, tag = "15")]
    pub review_deadline: u64,
    #[prost(uint64, tag = "16")]
    pub final_deadline: u64,
    /// Version 3 only. Explicit useful-byte service; never encoded as a prompt.
    #[prost(message, optional, tag = "17")]
    pub transfer: Option<dainet_settlement::service_work::TransferJob>,
    /// Version 4 only. Exact byte-seconds with the declared sampling policy.
    #[prost(message, optional, tag = "18")]
    pub custody: Option<dainet_settlement::custody_work::CustodyJob>,
    /// Version 5 only. Exact proposed-model validation, not registry admission.
    #[prost(message, optional, tag = "19")]
    pub validation: Option<crate::validation::Work>,
    /// Version 6 only. Exact finite parent and one fixed pipeline stage.
    #[prost(message, optional, tag = "20")]
    pub pipeline: Option<dainet_settlement::pipeline_work::StageJob>,
}
#[derive(Clone, PartialEq, Message)]
pub struct QuoteRequest {
    #[prost(message, optional, tag = "1")]
    pub specification: Option<Specification>,
    #[prost(uint32, tag = "2")]
    pub role: u32,
}
#[derive(Clone, PartialEq, Message)]
pub struct Quote {
    #[prost(bytes = "vec", tag = "1")]
    pub specification_hash: Vec<u8>,
    #[prost(uint32, tag = "2")]
    pub role: u32,
    #[prost(uint64, tag = "3")]
    pub maximum_units: u64,
    #[prost(uint64, tag = "4")]
    pub price_numerator: u64,
    #[prost(uint64, tag = "5")]
    pub price_denominator: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct Plan {
    #[prost(message, optional, tag = "1")]
    pub specification: Option<Specification>,
    #[prost(bytes = "vec", repeated, tag = "2")]
    pub quotes: Vec<Vec<u8>>,
}

pub fn canonical<T: Message + Default>(bytes: &[u8], maximum: usize) -> Result<T> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= maximum,
        "public work frame size"
    );
    let value = T::decode(bytes)?;
    ensure!(
        value.encode_to_vec() == bytes,
        "noncanonical public work frame"
    );
    Ok(value)
}
impl Specification {
    fn funding_terms(&self) -> Funding {
        Funding {
            version: if self.version >= 2 { 3 } else { 2 },
            genesis: self.genesis.clone(),
            payer: self.payer.clone(),
            sequence: self.sequence,
            intent: self.intent.clone(),
            assignment: self.assignment.clone(),
            job: self.job.clone(),
            provider: self.provider.clone(),
            lines: vec![],
            maximum_debit: self.maximum_debit,
            provider_deadline: self.provider_deadline,
            review_deadline: self.review_deadline,
            final_deadline: self.final_deadline,
            reservation_genesis: self.reservation_genesis.clone(),
        }
    }
    pub fn scoped_intent(&self) -> Result<Vec<u8>> {
        ensure!(matches!(self.version, 2..=6), "scoped quote version");
        dainet_settlement::reference_funding::scoped_intent(&self.funding_terms())
    }
    pub fn hash(&self) -> [u8; 32] {
        blake3::derive_key(
            "dainet/reference-quote-specification/v1",
            &self.encode_to_vec(),
        )
    }
    pub fn validate(&self, assignment: &Assignment, height: u64) -> Result<()> {
        assignment.validate()?;
        self.provider_units()?;
        ensure!(
            matches!(self.version, 1..=6)
                && self.encoded_len()
                    <= if self.version == 6 {
                        MAX_SPECIFICATION
                    } else if self.version == 5 {
                        4096
                    } else {
                        2048
                    }
                && !self.network.is_empty()
                && self.network.len() <= 128
                && self.fingerprint.len() == 64
                && self
                    .fingerprint
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                && self.genesis == assignment.genesis
                && self.assignment == assignment.id()?
                && [
                    &self.reservation_genesis,
                    &self.payer,
                    &self.provider,
                    &self.intent,
                    &self.job
                ]
                .iter()
                .all(|v| v.len() == 32)
                && self.payer != self.provider
                && self.sequence > 0
                && (1..=1_000_000_000).contains(&self.maximum_debit)
                && height
                    .checked_add(2)
                    .is_some_and(|h| h < self.provider_deadline)
                && self.provider_deadline < self.review_deadline
                && self
                    .review_deadline
                    .checked_add(assignment.challenge_blocks)
                    .is_some_and(|h| h < self.final_deadline)
                && self.final_deadline
                    <= height
                        .checked_add(assignment.maximum_lifetime_blocks)
                        .context("quote lifetime overflow")?,
            "public quote specification scope or deadlines"
        );
        if self.version >= 2 {
            ensure!(self.intent == self.scoped_intent()?, "quote intent scope");
        }
        if let Some(job) = &self.transfer {
            assignment.validate_for_rules(7)?;
            ensure!(
                job.genesis == self.genesis
                    && job.reservation_genesis == self.reservation_genesis
                    && job.assignment == self.assignment
                    && job.model == assignment.model
                    && job.payer == self.payer
                    && job.provider == self.provider
                    && job.commitment()?.as_slice() == self.job
                    && assignment.runtime == dainet_settlement::service_work::transfer_runtime()
                    && assignment.suite == dainet_settlement::service_work::transfer_suite(),
                "transfer quote assignment/content mismatch"
            );
        }
        if let Some(job) = &self.custody {
            assignment.validate_for_rules(7)?;
            ensure!(
                job.genesis == self.genesis
                    && job.reservation_genesis == self.reservation_genesis
                    && job.assignment == self.assignment
                    && job.model == assignment.model
                    && job.payer == self.payer
                    && job.provider == self.provider
                    && job.commitment()?.as_slice() == self.job
                    && assignment.runtime == dainet_settlement::custody_work::custody_runtime()
                    && assignment.suite == dainet_settlement::custody_work::custody_suite(),
                "custody quote assignment/content mismatch"
            );
        }
        if let Some(work) = &self.validation {
            let job = work.validate()?;
            job.validate_assignment(assignment)?;
            ensure!(
                job.genesis == self.genesis
                    && job.reservation_genesis == self.reservation_genesis
                    && job.assignment == self.assignment
                    && job.payer == self.payer
                    && job.provider == self.provider
                    && job.commitment()?.as_slice() == self.job,
                "validation quote scope mismatch"
            );
        }
        if let Some(job) = &self.pipeline {
            let parent = job.validate()?;
            parent.validate_assignment(assignment)?;
            ensure!(
                parent.genesis == self.genesis
                    && parent.reservation_genesis == self.reservation_genesis
                    && parent.assignment == self.assignment
                    && parent.payer == self.payer
                    && hex::encode(&parent.profile) == self.fingerprint
                    && job.provider()? == self.provider
                    && job.commitment()?.as_slice() == self.job
                    && self.maximum_debit == parent.stage_ceilings[job.stage as usize - 1],
                "pipeline quote differs from exact parent scope/ceiling"
            );
        }
        Ok(())
    }
    pub fn provider_units(&self) -> Result<u64> {
        match (
            self.version,
            &self.transfer,
            &self.custody,
            &self.validation,
            &self.pipeline,
        ) {
            (1 | 2, None, None, None, None) if (1..=32).contains(&self.maximum_output_tokens) => {
                Ok(u64::from(self.maximum_output_tokens))
            }
            (3, Some(job), None, None, None) if self.maximum_output_tokens == 0 => job.units(),
            (4, None, Some(job), None, None) if self.maximum_output_tokens == 0 => job.units(),
            (5, None, None, Some(work), None) if self.maximum_output_tokens == 0 => {
                work.validate()?.units()
            }
            (6, None, None, None, Some(job)) if self.maximum_output_tokens == 0 => {
                let parent = job.validate()?;
                ensure!(
                    !(parent.hybrid && job.stage == 1),
                    "local hybrid stage cannot be paid"
                );
                Ok(1)
            }
            _ => anyhow::bail!("quote work class or unit mismatch"),
        }
    }
    pub fn payees(&self, assignment: &Assignment) -> Vec<(u32, Vec<u8>)> {
        std::iter::once((1, self.provider.clone()))
            .chain(assignment.reviewers.iter().cloned().map(|k| (2, k)))
            .chain(assignment.adjudicators.iter().cloned().map(|k| (3, k)))
            .collect()
    }
}

/// All signatures are verified at the current time for new payer approval. An
/// already finalized hold is subsequently authenticated through consensus proofs.
pub fn funding(plan: &Plan, assignment: &Assignment, height: u64, now: u64) -> Result<Funding> {
    ensure!(plan.encoded_len() <= MAX_PLAN, "public plan size");
    let spec = plan
        .specification
        .as_ref()
        .context("quote specification missing")?;
    spec.validate(assignment, height)?;
    let payees = spec.payees(assignment);
    ensure!(
        plan.quotes.len() == payees.len(),
        "incomplete public quote bundle"
    );
    let mut lines = BTreeMap::new();
    for bytes in &plan.quotes {
        let signed = crate::verify(bytes, QUOTE_KIND, now)?;
        let body = signed.body();
        let quote: Quote = canonical(&body.payload, 1024)?;
        ensure!(
            body.issued_at <= now.saturating_add(5)
                && body.expires_at - body.issued_at <= 300
                && quote.specification_hash == spec.hash()
                && payees.contains(&(quote.role, body.issuer.clone()))
                && body.issuer != spec.payer
                && quote.maximum_units
                    == if quote.role == 1 {
                        spec.provider_units()?
                    } else {
                        1
                    }
                && (1..=1_000_000_000).contains(&quote.price_numerator)
                && (1..=1_000_000_000).contains(&quote.price_denominator),
            "public quote signer, terms or expiry mismatch"
        );
        let mut material = spec.intent.clone();
        material.extend_from_slice(&quote.role.to_be_bytes());
        material.extend_from_slice(&body.issuer);
        let line = RoleLine {
            role: quote.role,
            terms: Some(Line {
                work_id: blake3::derive_key("dainet/public-funding-work/v1", &material).to_vec(),
                payee: body.issuer.clone(),
                policy: assignment.policy.clone(),
                job_commitment: spec.job.clone(),
                maximum_units: quote.maximum_units,
                price_numerator: quote.price_numerator,
                price_denominator: quote.price_denominator,
            }),
        };
        ensure!(
            lines
                .insert((quote.role, body.issuer.clone()), line)
                .is_none(),
            "duplicate public quote payee"
        );
    }
    let mut value = spec.funding_terms();
    value.lines = lines.into_values().collect();
    ValidatedFunding::verify_unsigned_decision_for_rules(
        if spec.version >= 5 {
            8
        } else if spec.version >= 2 {
            7
        } else {
            3
        },
        value.clone(),
        assignment,
        height,
    )?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dainet_identity::Identity;
    fn fixture() -> (Assignment, Plan) {
        fixture_version(1)
    }
    fn fixture_version(version: u32) -> (Assignment, Plan) {
        let provider = Identity::generate();
        let payer = Identity::generate();
        let mut reviewers: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
        let mut adjudicators: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
        reviewers.sort_by_key(Identity::public_key);
        adjudicators.sort_by_key(Identity::public_key);
        let mut assignment = Assignment {
            genesis: vec![1; 32],
            policy: vec![2; 32],
            epoch: 1,
            model: vec![3; 32],
            runtime: vec![4; 32],
            suite: vec![5; 32],
            reviewers: reviewers.iter().map(|k| k.public_key().to_vec()).collect(),
            adjudicators: adjudicators
                .iter()
                .map(|k| k.public_key().to_vec())
                .collect(),
            challenge_blocks: 2,
            maximum_lifetime_blocks: 100,
            registry_policy: vec![],
        };
        if version == 3 {
            assignment.runtime = dainet_settlement::service_work::transfer_runtime().to_vec();
            assignment.suite = dainet_settlement::service_work::transfer_suite().to_vec();
            assignment.registry_policy = vec![9; 32];
        }
        if version == 4 {
            assignment.runtime = dainet_settlement::custody_work::custody_runtime().to_vec();
            assignment.suite = dainet_settlement::custody_work::custody_suite().to_vec();
            assignment.registry_policy = vec![9; 32];
        }
        if version == 5 {
            assignment.runtime = dainet_settlement::validation_work::validation_runtime(&[4; 32])
                .unwrap()
                .to_vec();
            assignment.suite = dainet_settlement::validation_work::validation_suite().to_vec();
            assignment.registry_policy = vec![9; 32];
        }
        if version == 6 {
            assignment.runtime = dainet_settlement::pipeline_work::pipeline_runtime(&[4; 32])
                .unwrap()
                .to_vec();
            assignment.suite = dainet_settlement::pipeline_work::pipeline_suite().to_vec();
            assignment.registry_policy = vec![9; 32];
        }
        let mut spec = Specification {
            version,
            network: "quote-test".into(),
            fingerprint: "aa".repeat(32),
            genesis: assignment.genesis.clone(),
            reservation_genesis: vec![6; 32],
            assignment: assignment.id().unwrap(),
            payer: payer.public_key().to_vec(),
            provider: provider.public_key().to_vec(),
            intent: vec![7; 32],
            job: vec![8; 32],
            maximum_output_tokens: 4,
            transfer: None,
            custody: None,
            validation: None,
            pipeline: None,
            maximum_debit: 24,
            sequence: 1,
            provider_deadline: 20,
            review_deadline: 30,
            final_deadline: 40,
        };
        if version >= 3 {
            let transfer = dainet_settlement::service_work::TransferJob {
                version: 1,
                genesis: spec.genesis.clone(),
                reservation_genesis: spec.reservation_genesis.clone(),
                assignment: spec.assignment.clone(),
                model: assignment.model.clone(),
                payer: spec.payer.clone(),
                provider: spec.provider.clone(),
                recipient: spec.payer.clone(),
                request_nonce: vec![10; 32],
                chunks: vec![dainet_settlement::service_work::TransferChunk {
                    digest: blake3::derive_key("dainet/chunk/v1", b"transfer").to_vec(),
                    bytes: 8,
                }],
            };
            spec.job = transfer.commitment().unwrap().to_vec();
            spec.transfer = Some(transfer);
            spec.maximum_output_tokens = 0;
            spec.maximum_debit = 40;
        }
        if version == 4 {
            let t = spec.transfer.take().unwrap();
            let custody = dainet_settlement::custody_work::CustodyJob {
                version: 1,
                genesis: t.genesis,
                reservation_genesis: t.reservation_genesis,
                assignment: t.assignment,
                model: t.model,
                payer: t.payer,
                provider: t.provider,
                request_nonce: t.request_nonce,
                chunks: t.chunks,
                lease_seconds: 30,
                response_seconds: 15,
            };
            spec.job = custody.commitment().unwrap().to_vec();
            spec.custody = Some(custody);
        }
        if version == 5 {
            spec.transfer = None;
            let proposal = vec![42; 2048]; // Maximum structural proposal, no registry authority claim.
            let job = dainet_settlement::validation_work::ValidationJob {
                version: 1,
                genesis: spec.genesis.clone(),
                reservation_genesis: spec.reservation_genesis.clone(),
                assignment: spec.assignment.clone(),
                model: assignment.model.clone(),
                payer: spec.payer.clone(),
                provider: spec.provider.clone(),
                request_nonce: vec![11; 32],
                proposal: crate::validation::proposal_commitment(&proposal)
                    .unwrap()
                    .to_vec(),
                proposer: spec.payer.clone(),
                adapter: vec![4; 32],
            };
            spec.job = job.commitment().unwrap().to_vec();
            spec.validation = Some(crate::validation::Work {
                version: 1,
                job: Some(job),
                proposal,
            });
        }
        if version == 6 {
            spec.transfer = None;
            let parent = dainet_settlement::pipeline_work::Parent {
                version: 1,
                genesis: spec.genesis.clone(),
                reservation_genesis: spec.reservation_genesis.clone(),
                assignment: spec.assignment.clone(),
                model: assignment.model.clone(),
                adapter: vec![4; 32],
                payer: spec.payer.clone(),
                providers: vec![
                    Identity::generate().public_key().to_vec(),
                    spec.provider.clone(),
                ],
                nonce: vec![11; 32],
                prompt: "x".repeat(4096),
                max_tokens: 1,
                hybrid: false,
                stage_ceilings: vec![40, 40],
                maximum_debit: 80,
                expires_at: 1000,
                profile: vec![0xaa; 32],
            };
            let job = dainet_settlement::pipeline_work::StageJob {
                version: 1,
                parent: Some(parent),
                stage: 2,
                generated: vec![],
                activation: vec![0; 8192],
                prompt_tokens: 64,
                previous_result: vec![12; 32],
            };
            spec.job = job.commitment().unwrap().to_vec();
            spec.pipeline = Some(job);
        }
        if version >= 2 {
            spec.intent = spec.scoped_intent().unwrap();
        }
        let quotes = std::iter::once((1, &provider))
            .chain(reviewers.iter().map(|k| (2, k)))
            .chain(adjudicators.iter().map(|k| (3, k)))
            .map(|(role, key)| {
                crate::sign(
                    key,
                    QUOTE_KIND,
                    1,
                    100,
                    200,
                    Quote {
                        specification_hash: spec.hash().to_vec(),
                        role,
                        maximum_units: if role == 1 {
                            spec.provider_units().unwrap()
                        } else {
                            1
                        },
                        price_numerator: 2,
                        price_denominator: if version == 4 && role == 1 { 30 } else { 1 },
                    }
                    .encode_to_vec(),
                )
                .unwrap()
            })
            .collect();
        (
            assignment,
            Plan {
                specification: Some(spec),
                quotes,
            },
        )
    }
    #[test]
    fn pipeline_quotes_bind_maximum_input_parent_ceiling_and_one_stage() {
        let (assignment, plan) = fixture_version(6);
        let spec = plan.specification.as_ref().unwrap();
        assert!(spec.encoded_len() > 12 * 1024 && spec.encoded_len() < MAX_SPECIFICATION);
        assert_eq!(spec.provider_units().unwrap(), 1);
        let value = funding(&plan, &assignment, 10, 101).unwrap();
        spec.pipeline
            .as_ref()
            .unwrap()
            .validate_funding(
                &assignment,
                &dainet_settlement::reference_funding::Reservation {
                    funding: Some(value),
                    ..Default::default()
                },
            )
            .unwrap();
        let encoded = QuoteRequest {
            specification: Some(spec.clone()),
            role: 1,
        }
        .encode_to_vec();
        canonical::<QuoteRequest>(&encoded, MAX_QUOTE_REQUEST).unwrap();
        for field in 0..6 {
            let mut changed = plan.clone();
            let s = changed.specification.as_mut().unwrap();
            match field {
                0 => s.version = 5,
                1 => s.maximum_output_tokens = 1,
                2 => s.maximum_debit = 39,
                3 => {
                    s.pipeline
                        .as_mut()
                        .unwrap()
                        .parent
                        .as_mut()
                        .unwrap()
                        .profile[0] ^= 1
                }
                4 => s.pipeline.as_mut().unwrap().activation[0] ^= 1,
                _ => s.intent[0] ^= 1,
            }
            assert!(funding(&changed, &assignment, 10, 101).is_err());
        }
    }
    #[test]
    fn validation_quotes_bind_proposal_single_suite_and_reject_cross_service_replay() {
        let (assignment, plan) = fixture_version(5);
        let spec = plan.specification.as_ref().unwrap();
        assert!(spec.encoded_len() > 2048);
        assert_eq!(spec.provider_units().unwrap(), 1);
        let value = funding(&plan, &assignment, 10, 101).unwrap();
        assert_eq!(value.lines[0].terms.as_ref().unwrap().maximum_units, 1);
        assert!(
            ValidatedFunding::verify_unsigned_decision_for_rules(8, value, &assignment, 10).is_ok()
        );
        for field in 0..6 {
            let mut changed = plan.clone();
            let s = changed.specification.as_mut().unwrap();
            match field {
                0 => s.version = 4,
                1 => s.maximum_output_tokens = 1,
                2 => s.validation.as_mut().unwrap().proposal[0] ^= 1,
                3 => {
                    s.validation
                        .as_mut()
                        .unwrap()
                        .job
                        .as_mut()
                        .unwrap()
                        .proposer = assignment.reviewers[0].clone()
                }
                4 => s.intent[0] ^= 1,
                _ => {
                    s.validation
                        .as_mut()
                        .unwrap()
                        .job
                        .as_mut()
                        .unwrap()
                        .request_nonce[0] ^= 1
                }
            }
            assert!(funding(&changed, &assignment, 10, 101).is_err());
        }
    }
    #[test]
    fn custody_quotes_bind_exact_byte_seconds_and_sampling_without_cross_service_prices() {
        let (assignment, plan) = fixture_version(4);
        let value = funding(&plan, &assignment, 10, 101).unwrap();
        assert_eq!(value.lines[0].terms.as_ref().unwrap().maximum_units, 240);
        assert_eq!(
            ValidatedFunding::verify_unsigned_decision_for_rules(7, value, &assignment, 10)
                .unwrap()
                .reserved(),
            32
        );
        for change in 0..8 {
            let mut bad = plan.clone();
            let spec = bad.specification.as_mut().unwrap();
            match change {
                0 => spec.version = 3,
                1 => spec.maximum_output_tokens = 1,
                2 => spec.transfer = Some(spec.custody.as_ref().unwrap().content()),
                3 => spec.custody = None,
                4 => spec.custody.as_mut().unwrap().lease_seconds += 1,
                5 => spec.custody.as_mut().unwrap().response_seconds += 1,
                6 => spec.custody.as_mut().unwrap().chunks[0].bytes += 1,
                _ => spec.maximum_debit = 31,
            }
            assert!(funding(&bad, &assignment, 10, 101).is_err());
        }
        let (transfer, _) = fixture_version(3);
        assert!(funding(&plan, &transfer, 10, 101).is_err());
    }
    #[test]
    fn transfer_quotes_bind_exact_bytes_destination_and_explicit_work_class() {
        let (assignment, plan) = fixture_version(3);
        let value = funding(&plan, &assignment, 10, 101).unwrap();
        assert_eq!(value.version, 3);
        assert_eq!(value.lines[0].terms.as_ref().unwrap().maximum_units, 8);
        assert_eq!(
            ValidatedFunding::verify_unsigned_decision_for_rules(7, value, &assignment, 10)
                .unwrap()
                .reserved(),
            32
        );
        for change in 0..9 {
            let mut altered = plan.clone();
            let spec = altered.specification.as_mut().unwrap();
            match change {
                0 => {
                    spec.version = 2;
                    spec.maximum_output_tokens = 8;
                    spec.transfer = None;
                }
                1 => spec.maximum_output_tokens = 8,
                2 => spec.transfer = None,
                3 => {
                    spec.transfer.as_mut().unwrap().recipient =
                        Identity::generate().public_key().to_vec()
                }
                4 => spec.transfer.as_mut().unwrap().chunks[0].bytes += 1,
                5 => spec.transfer.as_mut().unwrap().chunks[0].digest[0] ^= 1,
                6 => spec.transfer.as_mut().unwrap().request_nonce[0] ^= 1,
                7 => spec.maximum_debit = 31,
                _ => spec.final_deadline += 1,
            }
            assert!(funding(&altered, &assignment, 10, 101).is_err());
        }
        let mut oversized = plan.specification.clone().unwrap();
        oversized.network = "x".repeat(2049);
        assert!(oversized.validate(&assignment, 10).is_err());
        let mut cpu = assignment.clone();
        cpu.runtime = vec![4; 32];
        cpu.suite = vec![5; 32];
        assert!(funding(&plan, &cpu, 10, 101).is_err());
        let (legacy, mut mixed) = fixture_version(2);
        mixed.specification.as_mut().unwrap().transfer = plan.specification.unwrap().transfer;
        assert!(funding(&mixed, &legacy, 10, 101).is_err());
    }
    #[test]
    fn scoped_quotes_bind_sequence_and_require_explicit_funding_rules() {
        let (assignment, plan) = fixture_version(2);
        let funded = funding(&plan, &assignment, 10, 101).unwrap();
        assert_eq!(funded.version, 3);
        assert!(
            ValidatedFunding::verify_unsigned_decision(funded.clone(), &assignment, 10).is_err()
        );
        assert!(
            ValidatedFunding::verify_unsigned_decision_for_rules(7, funded, &assignment, 10)
                .is_ok()
        );
        for change in 0..4 {
            let mut altered = plan.clone();
            let spec = altered.specification.as_mut().unwrap();
            match change {
                0 => spec.sequence += 1,
                1 => spec.intent[0] ^= 1,
                2 => spec.version = 1,
                _ => spec.final_deadline += 1,
            }
            assert!(funding(&altered, &assignment, 10, 101).is_err());
        }
        let mut replacement = plan.specification.unwrap();
        let old = replacement.intent.clone();
        replacement.final_deadline += 1;
        replacement.intent = replacement.scoped_intent().unwrap();
        assert_ne!(replacement.intent, old);
        replacement.validate(&assignment, 10).unwrap();
    }
    #[test]
    fn signed_prices_bind_all_roles_and_the_entire_confirmed_spend() {
        let (assignment, plan) = fixture();
        let value = funding(&plan, &assignment, 10, 101).unwrap();
        assert_eq!(
            ValidatedFunding::verify_unsigned_decision(value, &assignment, 10)
                .unwrap()
                .reserved(),
            24
        );
        for field in 0..7 {
            let mut altered = plan.clone();
            let spec = altered.specification.as_mut().unwrap();
            match field {
                0 => spec.maximum_debit += 1,
                1 => spec.intent[0] ^= 1,
                2 => spec.job[0] ^= 1,
                3 => spec.sequence += 1,
                4 => spec.network.push('x'),
                5 => spec.reservation_genesis[0] ^= 1,
                _ => spec.final_deadline += 1,
            }
            assert!(funding(&altered, &assignment, 10, 101).is_err());
        }
        let mut missing = plan.clone();
        missing.quotes.pop();
        assert!(funding(&missing, &assignment, 10, 101).is_err());
        let mut duplicate = plan.clone();
        duplicate.quotes[1] = duplicate.quotes[0].clone();
        assert!(funding(&duplicate, &assignment, 10, 101).is_err());
        let mut forged = plan.clone();
        let last = forged.quotes[0].len() - 1;
        forged.quotes[0][last] ^= 1;
        assert!(funding(&forged, &assignment, 10, 101).is_err());
        assert!(funding(&plan, &assignment, 10, 200).is_err());
        assert!(funding(&plan, &assignment, 18, 101).is_err());
        let mut noncanonical = plan.encode_to_vec();
        noncanonical.extend_from_slice(&[0xa0, 0x06, 0x01]);
        assert!(canonical::<Plan>(&noncanonical, MAX_PLAN).is_err());
    }
}
