use prost::Message;

/// Local broker proof controls only; never forwarded to an inference worker.
pub const MAX_REGISTRY_UPDATE: usize = 2 * 1024 * 1024;
#[derive(Clone, PartialEq, Message)]
pub struct RegistryUpdate {
    /// Explicit rules-8 complete catalog; empty preserves legacy encoding.
    #[prost(bytes = "vec", tag = "9")]
    pub catalog: Vec<u8>,
    #[prost(message, repeated, tag = "10")]
    pub catalog_slots: Vec<RegistrySlotProofs>,
    #[prost(string, tag = "1")]
    pub profile_fingerprint: String,
    #[prost(bytes = "vec", tag = "2")]
    pub checkpoint: Vec<u8>,
    #[prost(bytes = "vec", repeated, tag = "3")]
    pub primary: Vec<Vec<u8>>,
    #[prost(bytes = "vec", repeated, tag = "4")]
    pub witness: Vec<Vec<u8>>,
    #[prost(bytes = "vec", tag = "5")]
    pub assignment: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub policy: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub registry: Vec<u8>,
    #[prost(message, repeated, tag = "8")]
    pub retirements: Vec<WorkRetirementProof>,
}
#[derive(Clone, PartialEq, Message)]
pub struct RegistrySlotProofs {
    #[prost(bytes = "vec", tag = "1")]
    pub assignment: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub policy: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub registry: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct WorkRetirementProof {
    #[prost(bytes = "vec", tag = "1")]
    pub intent: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub reservation: Vec<u8>,
}
/// Local funded broker evidence, directly for purpose 4 or inside the typed
/// purpose-6 validation envelope. Never sent to the model worker. Prompt, model
/// and token cap are independently bound to the appropriate typed job.
#[derive(Clone, PartialEq, Message)]
pub struct FundedExecution {
    /// Explicit rules-8 funded policy; empty preserves legacy wire encoding.
    #[prost(bytes = "vec", tag = "17")]
    pub work_policy: Vec<u8>,
    #[prost(string, tag = "1")]
    pub profile_fingerprint: String,
    #[prost(bytes = "vec", tag = "2")]
    pub checkpoint: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub payer: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub intent: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub executor: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub work_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub start_nonce: Vec<u8>,
    #[prost(uint32, tag = "8")]
    pub role: u32,
    #[prost(bytes = "vec", tag = "9")]
    pub runtime: Vec<u8>,
    #[prost(bytes = "vec", tag = "10")]
    pub suite: Vec<u8>,
    #[prost(bytes = "vec", tag = "11")]
    pub account_proof: Vec<u8>,
    #[prost(bytes = "vec", tag = "12")]
    pub reservation_proof: Vec<u8>,
    #[prost(bytes = "vec", tag = "13")]
    pub assignment_proof: Vec<u8>,
    #[prost(bytes = "vec", tag = "14")]
    pub policy_proof: Vec<u8>,
    #[prost(bytes = "vec", tag = "15")]
    pub registry_proof: Vec<u8>,
    #[prost(bytes = "vec", tag = "16")]
    pub model_certificate: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Request {
    #[prost(string, tag = "17")]
    pub assistant_prefix: String,
    #[prost(string, tag = "16")]
    pub budget_parent: String,
    #[prost(bytes = "vec", tag = "15")]
    pub stage_input: Vec<u8>,
    #[prost(string, tag = "12")]
    pub mode: String,
    #[prost(string, repeated, tag = "13")]
    pub providers: Vec<String>,
    #[prost(uint64, tag = "14")]
    pub max_budget: u64,
    #[prost(uint32, tag = "10")]
    pub purpose: u32,
    #[prost(bytes = "vec", tag = "11")]
    pub certificate: Vec<u8>,
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(string, tag = "2")]
    pub job_id: String,
    #[prost(string, tag = "3")]
    pub model_root: String,
    #[prost(string, tag = "4")]
    pub prompt: String,
    #[prost(uint32, tag = "5")]
    pub max_tokens: u32,
    #[prost(uint64, tag = "6")]
    pub memory_bytes: u64,
    #[prost(uint32, tag = "7")]
    pub cores: u32,
    #[prost(uint32, tag = "8")]
    pub timeout_seconds: u32,
    #[prost(string, tag = "9")]
    pub device: String,
}
#[derive(Clone, PartialEq, Message)]
pub struct Event {
    #[prost(bytes = "vec", tag = "11")]
    pub activation: Vec<u8>,
    #[prost(bytes = "vec", tag = "10")]
    pub receipt: Vec<u8>,
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(string, tag = "2")]
    pub job_id: String,
    #[prost(uint32, tag = "3")]
    pub kind: u32,
    #[prost(uint32, tag = "4")]
    pub token_id: u32,
    #[prost(string, tag = "5")]
    pub text: String,
    #[prost(string, tag = "6")]
    pub error: String,
    #[prost(uint32, tag = "7")]
    pub generated_tokens: u32,
    #[prost(uint64, tag = "8")]
    pub elapsed_ms: u64,
    #[prost(uint32, tag = "9")]
    pub input_tokens: u32,
}

#[derive(Clone, PartialEq, Message)]
pub struct StageInput {
    #[prost(uint32, tag = "1")]
    pub stage: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub activation: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub generated: Vec<u8>,
    #[prost(uint32, tag = "4")]
    pub prompt_tokens: u32,
}
impl StageInput {
    pub fn parse(bytes: &[u8]) -> anyhow::Result<Self> {
        let s = Self::decode(bytes)?;
        if s.encode_to_vec() != bytes
            || !matches!(s.stage, 1 | 2)
            || s.generated.len() > 12
            || s.generated.len() % 4 != 0
            || s.prompt_tokens > 64
            || s.activation.len() > 8192
            || s.activation.len() % 128 != 0
            || (s.stage == 1 && (!s.activation.is_empty() || s.prompt_tokens != 0))
            || (s.stage == 2
                && (s.prompt_tokens == 0
                    || s.activation.len()
                        != (s.prompt_tokens as usize + s.generated.len() / 4) * 128))
            || s.activation
                .chunks_exact(4)
                .any(|b| !f32::from_le_bytes(b.try_into().unwrap()).is_finite())
        {
            anyhow::bail!("invalid fixed stage input");
        }
        Ok(s)
    }
}
pub fn input_commitment(request: &Request) -> Vec<u8> {
    if request.stage_input.is_empty() && request.assistant_prefix.is_empty() {
        blake3::derive_key("dainet/work-commitment/v1", request.prompt.as_bytes()).to_vec()
    } else {
        let bytes = Request {
            prompt: request.prompt.clone(),
            assistant_prefix: request.assistant_prefix.clone(),
            stage_input: request.stage_input.clone(),
            ..Default::default()
        }
        .encode_to_vec();
        blake3::derive_key(
            if request.assistant_prefix.is_empty() {
                "dainet/work-commitment/v1"
            } else {
                "dainet/work-continuation-commitment/v1"
            },
            &bytes,
        )
        .to_vec()
    }
}
pub fn strategy(request: &Request) -> anyhow::Result<String> {
    if request.stage_input.is_empty() {
        return Ok("whole".into());
    }
    if request.max_tokens != 1 {
        anyhow::bail!("one stage unit required");
    }
    Ok(format!(
        "stage{}",
        StageInput::parse(&request.stage_input)?.stage
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stage_shape_finite_and_commitment_bounds() {
        let mut stage = StageInput {
            stage: 2,
            prompt_tokens: 2,
            activation: vec![0; 256],
            ..Default::default()
        };
        assert!(StageInput::parse(&stage.encode_to_vec()).is_ok());
        stage.activation[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(StageInput::parse(&stage.encode_to_vec()).is_err());
        stage.activation = vec![0; 128];
        assert!(StageInput::parse(&stage.encode_to_vec()).is_err());
        stage.stage = 1;
        stage.activation.clear();
        stage.prompt_tokens = 0;
        assert!(StageInput::parse(&stage.encode_to_vec()).is_ok());
        let mut r = Request {
            prompt: "hello".into(),
            stage_input: stage.encode_to_vec(),
            max_tokens: 1,
            ..Default::default()
        };
        let first = input_commitment(&r);
        r.prompt.push('!');
        assert_ne!(first, input_commitment(&r));
        r.max_tokens = 2;
        assert!(strategy(&r).is_err());
        r.stage_input.clear();
        r.assistant_prefix = "partial".into();
        assert_ne!(
            input_commitment(&r),
            blake3::derive_key("dainet/work-commitment/v1", r.prompt.as_bytes())
        );
    }
}
/// Control-only messages. Approval and discard require a root Unix peer at the
/// broker; transporting headers never constitutes checkpoint approval.
#[derive(Clone, PartialEq, prost::Message)]
pub struct RecoveryControl {
    #[prost(string, tag = "1")]
    pub profile_fingerprint: String,
    /// 0 status, 1 approve target, 2 supply target, 3 append, 4 finish, 5 discard.
    #[prost(uint32, tag = "2")]
    pub action: u32,
    #[prost(uint64, tag = "3")]
    pub origin_height: u64,
    #[prost(bytes = "vec", tag = "4")]
    pub origin_hash: Vec<u8>,
    #[prost(uint64, tag = "5")]
    pub target_height: u64,
    #[prost(bytes = "vec", tag = "6")]
    pub target_hash: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub id: Vec<u8>,
    #[prost(bytes = "vec", repeated, tag = "8")]
    pub primary: Vec<Vec<u8>>,
    #[prost(bytes = "vec", repeated, tag = "9")]
    pub witness: Vec<Vec<u8>>,
}
