//! Typed validation transcripts and local broker envelopes. Parsing supplies no
//! execution, registry admission, finality or payment authority. Consumers must
//! verify the proposal, original funded proofs and an independent execution.
use crate::{
    reference_result::{Collector, ReferenceResult},
    runtime, settlement,
};
use anyhow::{ensure, Context, Result};
use dainet_settlement::{reference_funding::scoped_work_id, validation_work::*};
use prost::Message;

pub const BROKER_PURPOSE: u32 = 6;
pub const MAX_PROPOSAL: usize = 2048;
pub const MAX_EVIDENCE: usize = 48 * 1024;

/// Exact signed bytes, not a claim that their signature/policy is valid.
pub fn proposal_commitment(bytes: &[u8]) -> Result<[u8; 32]> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= MAX_PROPOSAL,
        "validation proposal size"
    );
    Ok(blake3::derive_key(
        "dainet/funded-validation-proposal/v1",
        bytes,
    ))
}

#[derive(Clone, PartialEq, Message)]
pub struct BrokerRequest {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, optional, tag = "2")]
    pub job: Option<ValidationJob>,
    #[prost(message, optional, tag = "3")]
    pub funding: Option<runtime::FundedExecution>,
    #[prost(bytes = "vec", tag = "4")]
    pub proposal: Vec<u8>,
}
impl BrokerRequest {
    /// Shape/commitment checks only. The installed adapter is supplied by the
    /// local broker, never accepted from this envelope as executable authority.
    pub fn parse(request: &runtime::Request, installed_adapter: &[u8; 32]) -> Result<Self> {
        ensure!(
            request.version == 1
                && request.purpose == BROKER_PURPOSE
                && request.encoded_len() <= 65536
                && request.prompt == PROMPT
                && request.max_tokens == MAX_TOKENS
                && request.mode == "local"
                && request.device == "cpu"
                && request.assistant_prefix.is_empty()
                && request.stage_input.is_empty()
                && request.providers.is_empty()
                && request.max_budget == 0
                && request.budget_parent.is_empty(),
            "validation broker request shape"
        );
        let value: Self = crate::public_work::canonical(&request.certificate, 65536)?;
        let job = value.job.as_ref().context("validation broker job")?;
        job.units()?;
        let funding = value
            .funding
            .as_ref()
            .context("validation broker funding")?;
        ensure!(
            value.version == 1
                && job.adapter == installed_adapter
                && request.model_root == format!("blake3:{}", hex::encode(&job.model))
                && job.proposal == proposal_commitment(&value.proposal)?
                && funding.model_certificate.is_empty()
                && funding.payer == job.payer
                && funding.runtime == validation_runtime(installed_adapter)?
                && funding.suite == validation_suite()
                && funding.work_policy.len() == 32
                && funding.work_policy.iter().any(|b| *b != 0)
                && (1..=3).contains(&funding.role)
                && funding.executor.len() == 32
                && funding.executor != job.payer
                && funding.executor != job.proposer
                && (funding.role != 1 || funding.executor == job.provider)
                && funding.intent.len() == 32
                && funding.start_nonce.len() == 32
                && funding.start_nonce.iter().any(|b| *b != 0)
                && funding.work_id
                    == scoped_work_id(&funding.intent, funding.role, &funding.executor)?,
            "validation broker job/proposal/role scope"
        );
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(n: u8) -> Vec<u8> {
        ed25519_dalek::SigningKey::from_bytes(&[n; 32])
            .verifying_key()
            .to_bytes()
            .to_vec()
    }
    // Synthetic event bytes test parsing/binding only, never executed ML.
    fn evidence(tokens: &[u32]) -> Evidence {
        let proposal = b"unsigned structural fixture; not registry authority".to_vec();
        let job = ValidationJob {
            version: 1,
            genesis: vec![1; 32],
            reservation_genesis: vec![2; 32],
            assignment: vec![3; 32],
            model: vec![4; 32],
            payer: key(1),
            provider: key(2),
            request_nonce: vec![5; 32],
            proposal: proposal_commitment(&proposal).unwrap().to_vec(),
            proposer: key(1),
            adapter: vec![6; 32],
        };
        let mut events = vec![];
        for (index, id) in tokens.iter().enumerate() {
            runtime::Event {
                version: 1,
                job_id: "ab".repeat(16),
                kind: 1,
                token_id: *id,
                text: "fixture".into(),
                generated_tokens: index as u32 + 1,
                input_tokens: 24,
                ..Default::default()
            }
            .encode_length_delimited(&mut events)
            .unwrap();
        }
        runtime::Event {
            version: 1,
            job_id: "ab".repeat(16),
            kind: 2,
            generated_tokens: tokens.len() as u32,
            input_tokens: 24,
            ..Default::default()
        }
        .encode_length_delimited(&mut events)
        .unwrap();
        Evidence::from_events(Evidence {
            version: 5,
            work_id: scoped_work_id(&[7; 32], 1, &job.provider).unwrap(),
            job: Some(job),
            intent: vec![7; 32],
            start_nonce: vec![8; 32],
            proposal,
            events,
            result: vec![],
            passed: false,
        })
        .unwrap()
    }
    #[test]
    fn completed_positive_and_negative_validation_cannot_lie_about_the_verdict() {
        for (tokens, passed) in [(EXPECTED_TOKENS, true), (&[99, 2][..], false)] {
            let value = evidence(tokens);
            assert_eq!(value.passed, passed);
            assert_eq!(Evidence::parse(&value.encode_to_vec()).unwrap(), value);
            let mut changed = value.clone();
            changed.passed = !passed;
            assert!(changed.inspect().is_err());
            changed = value.clone();
            changed.events.pop();
            assert!(changed.inspect().is_err());
            changed = value.clone();
            changed.events.extend([0x80, 0]);
            assert!(changed.inspect().is_err());
            changed = value.clone();
            changed.proposal[0] ^= 1;
            assert!(changed.inspect().is_err());
            changed = value.clone();
            changed.job.as_mut().unwrap().request_nonce[0] ^= 1;
            assert!(changed.inspect().is_err());
            changed = value.clone();
            changed.start_nonce[0] ^= 1;
            assert_ne!(changed.commitment().unwrap(), value.commitment().unwrap());
        }
    }
    #[test]
    fn validation_dispatch_and_recomputation_keep_scope_without_local_timing_identity() {
        let value = evidence(EXPECTED_TOKENS);
        let work = Work {
            version: 1,
            job: value.job.clone(),
            proposal: value.proposal.clone(),
        };
        assert_eq!(Work::parse(&work.encode_to_vec()).unwrap(), work);
        let dispatch = Dispatch {
            version: 5,
            network: "fixture".into(),
            fingerprint: "aa".repeat(32),
            intent: value.intent.clone(),
            work: Some(work.clone()),
        };
        assert_eq!(
            Dispatch::parse(&dispatch.encode_to_vec(), "fixture", &dispatch.fingerprint).unwrap(),
            dispatch
        );
        assert!(
            Dispatch::parse(&dispatch.encode_to_vec(), "other", &dispatch.fingerprint).is_err()
        );
        assert!(Dispatch::parse(&dispatch.encode_to_vec(), "fixture", &"bb".repeat(32)).is_err());
        let mut noncanonical = work.encode_to_vec();
        noncanonical.extend([0x78, 1]);
        assert!(Work::parse(&noncanonical).is_err());
        let mut events = settlement::evidence_events(&settlement::EvidenceReference {
            events: value.events.clone(),
            ..Default::default()
        })
        .unwrap();
        let mut alternate = Vec::new();
        for event in &mut events {
            event.job_id = "cd".repeat(16);
            event.elapsed_ms = 123;
            event.encode_length_delimited(&mut alternate).unwrap();
        }
        let alternate = Evidence::from_events(Evidence {
            events: alternate,
            ..value.clone()
        })
        .unwrap();
        assert_ne!(alternate.commitment().unwrap(), value.commitment().unwrap());
        assert_eq!(
            value
                .expected_commitment(&alternate.inspect().unwrap())
                .unwrap(),
            value.commitment().unwrap()
        );
        let negative = evidence(&[99, 2]);
        let mismatch = value
            .expected_commitment(&negative.inspect().unwrap())
            .unwrap();
        assert_ne!(mismatch, value.commitment().unwrap());
        assert_eq!(
            mismatch,
            value
                .expected_commitment(&negative.inspect().unwrap())
                .unwrap()
        );
        assert_eq!(
            negative
                .expected_commitment(&negative.inspect().unwrap())
                .unwrap(),
            negative.commitment().unwrap()
        );
    }
    #[test]
    fn typed_broker_envelope_rejects_inference_substitution_and_proposer_execution() {
        let value = evidence(EXPECTED_TOKENS);
        let job = value.job.as_ref().unwrap();
        let body = BrokerRequest {
            version: 1,
            job: Some(job.clone()),
            proposal: value.proposal.clone(),
            funding: Some(runtime::FundedExecution {
                payer: job.payer.clone(),
                intent: value.intent.clone(),
                executor: job.provider.clone(),
                work_id: value.work_id.clone(),
                start_nonce: value.start_nonce.clone(),
                role: 1,
                runtime: validation_runtime(&job.adapter).unwrap().to_vec(),
                suite: validation_suite().to_vec(),
                work_policy: vec![9; 32],
                ..Default::default()
            }),
        };
        let request = runtime::Request {
            version: 1,
            purpose: BROKER_PURPOSE,
            model_root: format!("blake3:{}", hex::encode(&job.model)),
            prompt: PROMPT.into(),
            max_tokens: MAX_TOKENS,
            mode: "local".into(),
            device: "cpu".into(),
            certificate: body.encode_to_vec(),
            ..Default::default()
        };
        BrokerRequest::parse(&request, &[6; 32]).unwrap();
        assert!(BrokerRequest::parse(&request, &[5; 32]).is_err());
        for field in 0..4 {
            let mut changed = request.clone();
            match field {
                0 => changed.purpose = 4,
                1 => changed.prompt.push('!'),
                2 => changed.max_tokens = 8,
                _ => changed.certificate.extend([0x78, 1]),
            }
            assert!(BrokerRequest::parse(&changed, &[6; 32]).is_err());
        }
        let mut changed = body;
        changed.funding.as_mut().unwrap().executor = job.proposer.clone();
        let mut request = request;
        request.certificate = changed.encode_to_vec();
        assert!(BrokerRequest::parse(&request, &[6; 32]).is_err());
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct Evidence {
    /// Distinct from inference (1/2), transfer (3) and custody (4).
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, optional, tag = "2")]
    pub job: Option<ValidationJob>,
    #[prost(bytes = "vec", tag = "3")]
    pub intent: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub work_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub start_nonce: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub proposal: Vec<u8>,
    /// Canonical length-delimited existing runtime events; never Python code.
    #[prost(bytes = "vec", tag = "7")]
    pub events: Vec<u8>,
    #[prost(bytes = "vec", tag = "8")]
    pub result: Vec<u8>,
    /// Derived from a complete transcript, not trusted from a provider's claim.
    #[prost(bool, tag = "9")]
    pub passed: bool,
}
impl Evidence {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let value: Self = crate::public_work::canonical(bytes, MAX_EVIDENCE)?;
        value.inspect()?;
        Ok(value)
    }
    fn collect(&self) -> Result<ReferenceResult> {
        ensure!(
            self.version == 5 && self.encoded_len() <= MAX_EVIDENCE,
            "validation evidence version/size"
        );
        let job = self.job.as_ref().context("validation evidence job")?;
        ensure!(
            job.proposal == proposal_commitment(&self.proposal)?
                && self.intent.len() == 32
                && self.intent.iter().any(|b| *b != 0)
                && self.start_nonce.len() == 32
                && self.start_nonce.iter().any(|b| *b != 0)
                && self.work_id == scoped_work_id(&self.intent, 1, &job.provider)?,
            "validation evidence scope"
        );
        // Reuse the existing bounded canonical event decoder without treating
        // this distinct job as an inference prompt or inference evidence.
        let events = settlement::evidence_events(&settlement::EvidenceReference {
            events: self.events.clone(),
            ..Default::default()
        })?;
        let first = events.first().context("validation events missing")?;
        let mut collector = Collector::new(&first.job_id, job.commitment()?, MAX_TOKENS, 65536)?;
        for event in &events {
            collector.push(event)?;
        }
        collector.finish()
    }
    pub fn inspect(&self) -> Result<ReferenceResult> {
        let result = self.collect()?;
        ensure!(
            self.result == result.commitment()
                && self.passed == (result.token_ids() == EXPECTED_TOKENS),
            "validation result or verdict mismatch"
        );
        Ok(result)
    }
    pub fn commitment(&self) -> Result<[u8; 32]> {
        self.inspect()?;
        Ok(blake3::derive_key(
            "dainet/funded-validation-evidence/v1",
            &self.encode_to_vec(),
        ))
    }
    /// Build only from an actually collected worker stream at the execution
    /// boundary. This convenience function does not certify that it was run.
    pub fn from_events(mut value: Self) -> Result<Self> {
        let result = value.collect()?;
        value.result = result.commitment().to_vec();
        value.passed = result.token_ids() == EXPECTED_TOKENS;
        value.inspect()?;
        Ok(value)
    }
}

/// Exact proposed work for quotes/dispatch. It grants no execution authority.
#[derive(Clone, PartialEq, Message)]
pub struct Work {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, optional, tag = "2")]
    pub job: Option<ValidationJob>,
    #[prost(bytes = "vec", tag = "3")]
    pub proposal: Vec<u8>,
}
impl Work {
    pub fn validate(&self) -> Result<&ValidationJob> {
        ensure!(
            self.version == 1 && self.encoded_len() <= 3072,
            "validation work version/size"
        );
        let job = self.job.as_ref().context("validation work job")?;
        job.units()?;
        ensure!(
            job.proposal == proposal_commitment(&self.proposal)?,
            "validation proposal commitment"
        );
        Ok(job)
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let value: Self = crate::public_work::canonical(bytes, 3072)?;
        value.validate()?;
        Ok(value)
    }
}

pub const OPERATION: u32 = 71;
pub const KIND: u32 = 25;
#[derive(Clone, PartialEq, Message)]
pub struct Dispatch {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(string, tag = "2")]
    pub network: String,
    #[prost(string, tag = "3")]
    pub fingerprint: String,
    #[prost(bytes = "vec", tag = "4")]
    pub intent: Vec<u8>,
    #[prost(message, optional, tag = "5")]
    pub work: Option<Work>,
}
impl Dispatch {
    pub fn parse(bytes: &[u8], network: &str, fingerprint: &str) -> Result<Self> {
        let value: Self = crate::public_work::canonical(bytes, 4096)?;
        ensure!(
            value.version == 5
                && !network.is_empty()
                && network.len() <= 128
                && value.network == network
                && fingerprint.len() == 64
                && fingerprint
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                && value.fingerprint == fingerprint
                && value.intent.len() == 32
                && value.intent.iter().any(|b| *b != 0),
            "validation dispatch scope"
        );
        value
            .work
            .as_ref()
            .context("validation dispatch work")?
            .validate()?;
        Ok(value)
    }
}

impl Evidence {
    pub fn verify_funding(
        &self,
        assignment: &dainet_settlement::reference_funding::Assignment,
        reservation: &dainet_settlement::reference_funding::Reservation,
    ) -> Result<()> {
        self.inspect()?;
        let job = self.job.as_ref().context("validation evidence job")?;
        job.validate_funding(assignment, reservation)?;
        let funding = reservation.funding.as_ref().context("validation funding")?;
        ensure!(
            self.intent == funding.intent
                && reservation
                    .starts
                    .iter()
                    .any(|s| s.work_id == self.work_id && s.nonce == self.start_nonce),
            "validation evidence finalized start scope"
        );
        Ok(())
    }
    /// Independent runtimes have distinct job IDs and elapsed times. A mismatch
    /// must bind the deterministic recomputed result, not those local timings.
    pub fn expected_commitment(&self, actual: &ReferenceResult) -> Result<[u8; 32]> {
        let reported = self.inspect()?;
        if actual.matches(&reported) {
            return self.commitment();
        }
        let mut bytes = self.commitment()?.to_vec();
        bytes.extend_from_slice(&actual.commitment());
        Ok(blake3::derive_key(
            "dainet/funded-validation-recomputation/v1",
            &bytes,
        ))
    }
}
