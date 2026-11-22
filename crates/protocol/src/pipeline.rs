//! Bounded stage transcripts for the fixed CPU pipeline. These structural
//! checks do not establish that a worker ran or that any payment is authorized.
use crate::runtime::Event;
use anyhow::{ensure, Context, Result};
use dainet_settlement::pipeline_work::StageJob;
use prost::Message;

pub const MAX_TRANSCRIPT: usize = 12 * 1024;
#[derive(Clone, PartialEq, Message)]
struct Normalized {
    #[prost(uint32, tag = "1")]
    version: u32,
    #[prost(bytes = "vec", tag = "2")]
    job: Vec<u8>,
    #[prost(uint32, tag = "3")]
    input_tokens: u32,
    #[prost(uint32, tag = "4")]
    token: u32,
    #[prost(string, tag = "5")]
    text: String,
    #[prost(bytes = "vec", tag = "6")]
    activation: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct StageResult {
    normalized: Normalized,
}
impl StageResult {
    pub fn commitment(&self) -> [u8; 32] {
        blake3::derive_key(
            "dainet/funded-pipeline-result/v1",
            &self.normalized.encode_to_vec(),
        )
    }
    /// Derive the only permitted successor from this exact completed stage.
    /// Callers must establish paid-result finality before advancing the parent.
    pub fn next_job(&self, job: &StageJob) -> Result<Option<StageJob>> {
        let parent = job.validate()?;
        ensure!(
            self.normalized.job == job.commitment()?,
            "pipeline successor result scope"
        );
        let mut next = StageJob {
            version: 1,
            parent: Some(parent.clone()),
            stage: if job.stage == 1 { 2 } else { 1 },
            generated: job.generated.clone(),
            previous_result: self.commitment().to_vec(),
            ..Default::default()
        };
        if job.stage == 1 {
            next.activation = self.activation().to_vec();
            next.prompt_tokens = self.input_tokens();
        } else {
            next.generated
                .extend_from_slice(&self.token().to_le_bytes());
            if next.generated.len() / 4 == parent.max_tokens as usize {
                return Ok(None);
            }
        }
        next.validate()?;
        Ok(Some(next))
    }
    pub fn input_tokens(&self) -> u32 {
        self.normalized.input_tokens
    }
    pub fn token(&self) -> u32 {
        self.normalized.token
    }
    pub fn text(&self) -> &str {
        &self.normalized.text
    }
    pub fn activation(&self) -> &[u8] {
        &self.normalized.activation
    }
    pub fn from_events(job: &StageJob, bytes: &[u8]) -> Result<Self> {
        job.validate()?;
        ensure!(
            !bytes.is_empty() && bytes.len() <= MAX_TRANSCRIPT,
            "pipeline transcript bound"
        );
        let mut input = bytes;
        let mut events = vec![];
        while !input.is_empty() {
            ensure!(
                events.len() < 2,
                "pipeline requires one output and one completion"
            );
            let before = input;
            let event =
                Event::decode_length_delimited(&mut input).context("pipeline event frame")?;
            let mut encoded = vec![];
            event.encode_length_delimited(&mut encoded)?;
            ensure!(
                encoded == before[..before.len() - input.len()],
                "noncanonical pipeline event"
            );
            events.push(event);
        }
        ensure!(events.len() == 2, "incomplete pipeline transcript");
        let output = &events[0];
        let completion = &events[1];
        ensure!(
            output.job_id.len() == 32
                && output
                    .job_id
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "pipeline worker job id"
        );
        for event in &events {
            ensure!(
                event.version == 1
                    && event.job_id == output.job_id
                    && event.generated_tokens == 1
                    && event.input_tokens == output.input_tokens
                    && event.error.is_empty()
                    && event.receipt.is_empty(),
                "pipeline transcript scope/completion"
            );
        }
        let context = output.input_tokens as usize + job.generated.len() / 4;
        ensure!(
            output.kind == 1
                && completion.kind == 2
                && output.input_tokens > 0
                && context <= 64
                && completion.token_id == 0
                && completion.text.is_empty()
                && completion.activation.is_empty(),
            "pipeline transcript shape/context"
        );
        if job.stage == 1 {
            ensure!(
                output.token_id == 0
                    && output.text.is_empty()
                    && output.activation.len() == context * 128
                    && output
                        .activation
                        .chunks_exact(4)
                        .all(|v| f32::from_le_bytes(v.try_into().unwrap()).is_finite()),
                "pipeline stage-one activation"
            );
        } else {
            ensure!(
                output.input_tokens == job.prompt_tokens
                    && output.token_id < 16
                    && output.text.len() <= 1024
                    && output.activation.is_empty(),
                "pipeline stage-two token"
            );
        }
        Ok(Self {
            normalized: Normalized {
                version: 1,
                job: job.commitment()?.to_vec(),
                input_tokens: output.input_tokens,
                token: output.token_id,
                text: output.text.clone(),
                activation: output.activation.clone(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dainet_settlement::pipeline_work::Parent;
    fn key(n: u8) -> Vec<u8> {
        ed25519_dalek::SigningKey::from_bytes(&[n; 32])
            .verifying_key()
            .to_bytes()
            .to_vec()
    }
    fn job(stage: u32) -> StageJob {
        StageJob {
            version: 1,
            parent: Some(Parent {
                version: 1,
                genesis: vec![1; 32],
                reservation_genesis: vec![2; 32],
                assignment: vec![3; 32],
                model: vec![4; 32],
                adapter: vec![5; 32],
                payer: key(1),
                providers: vec![key(2), key(3)],
                nonce: vec![6; 32],
                prompt: "hello".into(),
                max_tokens: 4,
                hybrid: false,
                stage_ceilings: vec![10, 10],
                maximum_debit: 80,
                expires_at: 1000,
                profile: vec![12; 32],
            }),
            stage,
            generated: vec![],
            activation: if stage == 2 { vec![0; 256] } else { vec![] },
            prompt_tokens: if stage == 2 { 2 } else { 0 },
            previous_result: if stage == 2 { vec![7; 32] } else { vec![] },
        }
    }
    fn events(stage: u32) -> Vec<Event> {
        vec![
            Event {
                version: 1,
                job_id: "ab".repeat(16),
                kind: 1,
                generated_tokens: 1,
                input_tokens: 2,
                activation: if stage == 1 { vec![0; 256] } else { vec![] },
                token_id: if stage == 2 { 3 } else { 0 },
                text: if stage == 2 {
                    " a".into()
                } else {
                    String::new()
                },
                ..Default::default()
            },
            Event {
                version: 1,
                job_id: "ab".repeat(16),
                kind: 2,
                generated_tokens: 1,
                input_tokens: 2,
                ..Default::default()
            },
        ]
    }
    fn encode(events: &[Event]) -> Vec<u8> {
        let mut bytes = vec![];
        for event in events {
            event.encode_length_delimited(&mut bytes).unwrap();
        }
        bytes
    }
    #[test]
    fn complete_stage_transcripts_bind_exact_inputs_but_normalize_local_job_and_time() {
        for stage in [1, 2] {
            let job = job(stage);
            let events = events(stage);
            let original = StageResult::from_events(&job, &encode(&events)).unwrap();
            let mut independent = events.clone();
            for event in &mut independent {
                event.job_id = "cd".repeat(16);
                event.elapsed_ms = 99;
            }
            assert_eq!(
                original,
                StageResult::from_events(&job, &encode(&independent)).unwrap()
            );
            let mut changed = job.clone();
            changed.parent.as_mut().unwrap().nonce[0] ^= 1;
            assert_ne!(
                original.commitment(),
                StageResult::from_events(&changed, &encode(&events))
                    .unwrap()
                    .commitment()
            );
            assert!(StageResult::from_events(&job, &encode(&events[..1])).is_err());
            let mut repeated = events.clone();
            repeated.push(events[1].clone());
            assert!(StageResult::from_events(&job, &encode(&repeated)).is_err());
            let mut failed = events.clone();
            failed[1].kind = 3;
            assert!(StageResult::from_events(&job, &encode(&failed)).is_err());
            let mut wrong = events.clone();
            wrong[1].input_tokens += 1;
            assert!(StageResult::from_events(&job, &encode(&wrong)).is_err());
            let mut wrong = events.clone();
            wrong[0].receipt = vec![1];
            assert!(StageResult::from_events(&job, &encode(&wrong)).is_err());
            let mut wrong = events.clone();
            wrong[0].job_id = "bad".into();
            assert!(StageResult::from_events(&job, &encode(&wrong)).is_err());
            if stage == 1 {
                let mut wrong = events.clone();
                wrong[0].activation[..4].copy_from_slice(&f32::INFINITY.to_le_bytes());
                assert!(StageResult::from_events(&job, &encode(&wrong)).is_err());
            } else {
                let mut wrong = events.clone();
                wrong[0].token_id = 16;
                assert!(StageResult::from_events(&job, &encode(&wrong)).is_err());
            }
        }
    }

    #[test]
    fn successors_bind_each_activation_prefix_and_result_until_exact_token_cap() {
        let mut current = job(1);
        for token_index in 0..4 {
            assert_eq!(current.stage, 1);
            assert_eq!(current.generated.len(), token_index * 4);
            let mut first_events = events(1);
            first_events[0].activation = vec![0; (2 + token_index) * 128];
            let first = StageResult::from_events(&current, &encode(&first_events)).unwrap();
            let second = first.next_job(&current).unwrap().unwrap();
            assert_eq!(second.stage, 2);
            assert_eq!(second.activation, first.activation());
            assert_eq!(second.previous_result, first.commitment());
            let mut wrong = current.clone();
            wrong.parent.as_mut().unwrap().nonce[0] ^= 1;
            assert!(first.next_job(&wrong).is_err());
            let result = StageResult::from_events(&second, &encode(&events(2))).unwrap();
            let next = result.next_job(&second).unwrap();
            if token_index == 3 {
                assert!(next.is_none());
            } else {
                current = next.unwrap();
                assert_eq!(current.previous_result, result.commitment());
                assert!(current.activation.is_empty());
                assert_eq!(&current.generated[token_index * 4..], &3u32.to_le_bytes());
            }
        }
    }

    #[test]
    fn typed_broker_and_evidence_reject_cross_stage_self_work_and_result_substitution() {
        use crate::runtime::{FundedExecution, Request, StageInput};
        use dainet_settlement::{
            pipeline_work::{pipeline_runtime, pipeline_suite},
            reference_funding::scoped_work_id,
        };
        let job = job(2);
        let parent = job.parent.as_ref().unwrap();
        let intent = vec![20; 32];
        let work = scoped_work_id(&intent, 1, job.provider().unwrap()).unwrap();
        let body = BrokerRequest {
            version: 1,
            job: Some(job.clone()),
            funding: Some(FundedExecution {
                profile_fingerprint: hex::encode(&parent.profile),
                payer: parent.payer.clone(),
                intent: intent.clone(),
                executor: job.provider().unwrap().to_vec(),
                work_id: work.clone(),
                start_nonce: vec![21; 32],
                role: 1,
                runtime: pipeline_runtime(&parent.adapter).unwrap().to_vec(),
                suite: pipeline_suite().to_vec(),
                work_policy: vec![22; 32],
                ..Default::default()
            }),
        };
        let request = Request {
            version: 1,
            purpose: BROKER_PURPOSE,
            model_root: format!("blake3:{}", hex::encode(&parent.model)),
            prompt: parent.prompt.clone(),
            max_tokens: 1,
            mode: "local".into(),
            device: "cpu".into(),
            stage_input: StageInput {
                stage: job.stage,
                generated: job.generated.clone(),
                activation: job.activation.clone(),
                prompt_tokens: job.prompt_tokens,
            }
            .encode_to_vec(),
            certificate: body.encode_to_vec(),
            ..Default::default()
        };
        BrokerRequest::parse(&request, &[5; 32]).unwrap();
        assert!(BrokerRequest::parse(&request, &[4; 32]).is_err());
        for change in 0..5 {
            let mut changed = request.clone();
            match change {
                0 => changed.purpose = 6,
                1 => changed.prompt.push('!'),
                2 => changed.max_tokens = 2,
                3 => changed.stage_input[0] ^= 1,
                _ => changed.certificate.extend([0x78, 1]),
            };
            assert!(BrokerRequest::parse(&changed, &[5; 32]).is_err());
        }
        for executor in [parent.payer.clone(), parent.providers[0].clone()] {
            let mut changed = body.clone();
            let f = changed.funding.as_mut().unwrap();
            f.executor = executor;
            f.role = 2;
            f.work_id = scoped_work_id(&f.intent, 2, &f.executor).unwrap();
            let mut req = request.clone();
            req.certificate = changed.encode_to_vec();
            assert!(BrokerRequest::parse(&req, &[5; 32]).is_err());
        }
        let evidence = Evidence::from_events(Evidence {
            version: 6,
            job: Some(job.clone()),
            intent,
            work_id: work,
            start_nonce: vec![21; 32],
            events: encode(&events(2)),
            result: vec![],
        })
        .unwrap();
        assert_eq!(
            Evidence::parse(&evidence.encode_to_vec()).unwrap(),
            evidence
        );
        assert_eq!(
            crate::settlement::provider_evidence(&evidence.encode_to_vec()).unwrap(),
            crate::settlement::ProviderEvidence::Pipeline(evidence.clone())
        );
        let artifact = crate::settlement::Artifact {
            version: 1,
            kind: 2,
            network_id: "test".into(),
            profile_fingerprint: hex::encode(&parent.profile),
            intent: evidence.intent.clone(),
            payer: parent.payer.clone(),
            payload: evidence.encode_to_vec(),
        };
        crate::settlement::validate_payload(&artifact, job.provider().unwrap()).unwrap();
        assert!(crate::settlement::validate_payload(&artifact, &parent.payer).is_err());
        let dispatch = Dispatch {
            version: 6,
            network: "test".into(),
            fingerprint: hex::encode(&parent.profile),
            intent: evidence.intent.clone(),
            work: Some(Work {
                version: 1,
                job: Some(job.clone()),
            }),
        };
        Dispatch::parse(&dispatch.encode_to_vec(), "test", &dispatch.fingerprint).unwrap();
        assert!(
            Dispatch::parse(&dispatch.encode_to_vec(), "other", &dispatch.fingerprint).is_err()
        );
        let mut wrong = dispatch.clone();
        wrong.version = 5;
        assert!(Dispatch::parse(&wrong.encode_to_vec(), "test", &dispatch.fingerprint).is_err());

        assert_eq!(
            evidence
                .expected_commitment(&evidence.inspect().unwrap())
                .unwrap(),
            evidence.commitment().unwrap()
        );
        let mut different = events(2);
        different[0].token_id = 4;
        let actual = StageResult::from_events(&job, &encode(&different)).unwrap();
        assert_ne!(
            evidence.expected_commitment(&actual).unwrap(),
            evidence.commitment().unwrap()
        );
        let mut changed = evidence.clone();
        changed.result[0] ^= 1;
        assert!(changed.inspect().is_err());
        changed = evidence.clone();
        changed.start_nonce.clear();
        assert!(changed.inspect().is_err());
        changed = evidence;
        changed.job.as_mut().unwrap().previous_result[0] ^= 1;
        assert!(changed.inspect().is_err());
    }
}

/// Reserved local broker purpose. No daemon or broker route is enabled merely
/// by defining this parser; original funded proofs must be checked separately.
pub const BROKER_PURPOSE: u32 = 7;
pub const MAX_EVIDENCE: usize = 40 * 1024;
fn digest(bytes: &[u8]) -> bool {
    bytes.len() == 32 && bytes.iter().any(|b| *b != 0)
}
#[derive(Clone, PartialEq, Message)]
pub struct BrokerRequest {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, optional, tag = "2")]
    pub job: Option<StageJob>,
    #[prost(message, optional, tag = "3")]
    pub funding: Option<crate::runtime::FundedExecution>,
}
impl BrokerRequest {
    pub fn parse(request: &crate::runtime::Request, installed_adapter: &[u8; 32]) -> Result<Self> {
        ensure!(
            request.version == 1
                && request.purpose == BROKER_PURPOSE
                && request.encoded_len() <= 65536
                && request.max_tokens == 1
                && request.mode == "local"
                && request.device == "cpu"
                && request.assistant_prefix.is_empty()
                && request.providers.is_empty()
                && request.max_budget == 0
                && request.budget_parent.is_empty(),
            "pipeline broker request shape"
        );
        let value: Self = crate::public_work::canonical(&request.certificate, 65536)?;
        let job = value.job.as_ref().context("pipeline broker job")?;
        let parent = job.validate()?;
        let funding = value.funding.as_ref().context("pipeline broker funding")?;
        let input = crate::runtime::StageInput {
            stage: job.stage,
            generated: job.generated.clone(),
            activation: job.activation.clone(),
            prompt_tokens: job.prompt_tokens,
        };
        crate::runtime::StageInput::parse(&request.stage_input)?;
        ensure!(
            value.version == 1
                && parent.adapter == installed_adapter
                && request.prompt == parent.prompt
                && request.model_root == format!("blake3:{}", hex::encode(&parent.model))
                && request.stage_input == input.encode_to_vec()
                && funding.profile_fingerprint == hex::encode(&parent.profile)
                && funding.payer == parent.payer
                && funding.runtime
                    == dainet_settlement::pipeline_work::pipeline_runtime(installed_adapter)?
                && funding.suite == dainet_settlement::pipeline_work::pipeline_suite()
                && digest(&funding.work_policy)
                && digest(&funding.intent)
                && digest(&funding.start_nonce)
                && (1..=3).contains(&funding.role)
                && funding.executor.len() == 32
                && funding.executor != parent.payer
                && if funding.role == 1 {
                    funding.executor == job.provider()?
                } else {
                    !parent.providers.contains(&funding.executor)
                },
            "pipeline broker exact scope or executor"
        );
        ensure!(
            funding.work_id
                == dainet_settlement::reference_funding::scoped_work_id(
                    &funding.intent,
                    funding.role,
                    &funding.executor
                )?,
            "pipeline broker work id"
        );
        Ok(value)
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct Evidence {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, optional, tag = "2")]
    pub job: Option<StageJob>,
    #[prost(bytes = "vec", tag = "3")]
    pub intent: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub work_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub start_nonce: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub events: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub result: Vec<u8>,
}
impl Evidence {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let value: Self = crate::public_work::canonical(bytes, MAX_EVIDENCE)?;
        value.inspect()?;
        Ok(value)
    }
    fn collect(&self) -> Result<StageResult> {
        ensure!(
            self.version == 6 && self.encoded_len() <= MAX_EVIDENCE,
            "pipeline evidence version/size"
        );
        let job = self.job.as_ref().context("pipeline evidence job")?;
        let parent = job.validate()?;
        ensure!(
            digest(&self.intent)
                && digest(&self.start_nonce)
                && job.provider()? != parent.payer
                && self.work_id
                    == dainet_settlement::reference_funding::scoped_work_id(
                        &self.intent,
                        1,
                        job.provider()?
                    )?,
            "pipeline evidence scope"
        );
        StageResult::from_events(job, &self.events)
    }
    pub fn inspect(&self) -> Result<StageResult> {
        let result = self.collect()?;
        ensure!(
            self.result == result.commitment(),
            "pipeline result mismatch"
        );
        Ok(result)
    }
    /// Convenience construction from observed bytes, not proof of execution.
    pub fn from_events(mut value: Self) -> Result<Self> {
        value.result = value.collect()?.commitment().to_vec();
        value.inspect()?;
        Ok(value)
    }
    pub fn commitment(&self) -> Result<[u8; 32]> {
        self.inspect()?;
        Ok(blake3::derive_key(
            "dainet/funded-pipeline-evidence/v1",
            &self.encode_to_vec(),
        ))
    }
    pub fn expected_commitment(&self, actual: &StageResult) -> Result<[u8; 32]> {
        if self.inspect()? == *actual {
            return self.commitment();
        }
        let mut bytes = self.commitment()?.to_vec();
        bytes.extend(actual.commitment());
        Ok(blake3::derive_key(
            "dainet/funded-pipeline-recomputation/v1",
            &bytes,
        ))
    }
    /// Callers must independently authenticate the original assignment and hold.
    pub fn verify_funding(
        &self,
        assignment: &dainet_settlement::reference_funding::Assignment,
        reservation: &dainet_settlement::reference_funding::Reservation,
    ) -> Result<()> {
        self.inspect()?;
        let job = self.job.as_ref().context("pipeline evidence job")?;
        job.validate_funding(assignment, reservation)?;
        ensure!(
            reservation
                .funding
                .as_ref()
                .context("pipeline evidence funding")?
                .intent
                == self.intent
                && reservation
                    .starts
                    .iter()
                    .any(|s| s.work_id == self.work_id && s.nonce == self.start_nonce),
            "pipeline evidence requires exact original finalized start"
        );
        Ok(())
    }
}

/// Explicit peer service wrapper. It carries no supplied proof authority.
#[derive(Clone, PartialEq, Message)]
pub struct Work {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, optional, tag = "2")]
    pub job: Option<StageJob>,
}
impl Work {
    pub fn validate(&self) -> Result<&StageJob> {
        ensure!(
            self.version == 1 && self.encoded_len() <= 16400,
            "pipeline work bound"
        );
        let job = self.job.as_ref().context("pipeline work job")?;
        let parent = job.validate()?;
        ensure!(
            !(parent.hybrid && job.stage == 1),
            "local hybrid stage cannot be dispatched"
        );
        Ok(job)
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let value: Self = crate::public_work::canonical(bytes, 16400)?;
        value.validate()?;
        Ok(value)
    }
}
pub const OPERATION: u32 = 72;
pub const KIND: u32 = 26;
pub const MAX_DISPATCH: usize = 24576;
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
        let value: Self = crate::public_work::canonical(bytes, MAX_DISPATCH)?;
        ensure!(
            value.version == 6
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
            "pipeline dispatch scope"
        );
        let job = value
            .work
            .as_ref()
            .context("pipeline dispatch work")?
            .validate()?;
        ensure!(
            hex::encode(&job.validate()?.profile) == fingerprint,
            "pipeline parent profile mismatch"
        );
        Ok(value)
    }
}
