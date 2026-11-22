use crate::models::{call, manifest_bytes, register};
use anyhow::{bail, Context, Result};
use dainet_api::Config;
use dainet_registry::{Body, Bundle};
use dainet_store::manifest::Manifest;
use prost::Message;
fn now() -> Result<u64> {
    Ok(std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs())
}
async fn records(config: &Config, root: &str, peer: &str, policy: &[u8]) -> Result<Vec<Vec<u8>>> {
    let mut result = vec![];
    let mut offset = 0;
    for _ in 0..8 {
        let reply = call(config, 4, root, offset, policy.to_vec(), peer).await?;
        let bundle = Bundle::decode(reply.data.as_slice())?;
        if reply.total > 64
            || reply.next_offset != offset + bundle.records.len() as u64
            || reply.next_offset > reply.total
            || bundle.records.len() > 8
            || bundle.encode_to_vec() != reply.data
        {
            bail!("registry pagination invalid");
        }
        result.extend(bundle.records);
        if reply.next_offset == reply.total {
            return Ok(result);
        }
        if reply.next_offset == offset {
            bail!("registry pagination stalled");
        }
        offset = reply.next_offset;
    }
    bail!("registry page limit")
}
pub async fn run(config: &Config, action: &str, root: &str, peers: &str) -> Result<()> {
    let current = call(config, 23, root, 0, vec![], "").await?;
    let policy: dainet_registry::Policy = serde_json::from_slice(&current.data)?;
    let policy = &policy;
    let policy_id = dainet_registry::governed::GovernedPolicy::from_policy(policy)?.digest()?;
    policy.validate()?;
    if action == "sync" {
        let peers: Vec<_> = peers.split(',').collect();
        if peers.is_empty() || peers.len() > 8 || peers.iter().any(|p| p.is_empty()) {
            bail!("one to eight registry peers required");
        }
        let bytes = manifest_bytes(config, root, &peers).await?;
        register(config, &bytes).await?;
        for peer in peers {
            for bytes in records(config, root, peer, &policy_id).await? {
                call(config, 21, root, 0, bytes, "").await?;
            }
        }
    } else if action != "admission" {
        let model = dainet_store::manifest::verify(&manifest_bytes(config, root, &[""]).await?)?;
        let key = dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?;
        let existing = records(config, root, "", &policy_id).await?;
        let mut maximum = 0;
        for bytes in &existing {
            let body: Body = dainet_registry::verify(bytes, policy, now()?)?;
            if body.issuer == key.public_key() {
                maximum = maximum.max(body.sequence);
            }
        }
        let (kind, evidence) = match action {
            "propose" => {
                if key.public_key().as_slice() != model.proposer
                    || !policy.proposers.contains(&key.node_id())
                {
                    bail!("proposer not eligible or not manifest author");
                }
                if maximum > 0 {
                    bail!("proposal already published");
                }
                (1, "proposal-v1")
            }
            "validate" => {
                if !policy.allow_validation
                    || !policy.validators.contains(&key.node_id())
                    || key.public_key().as_slice() == model.proposer
                {
                    bail!("independent validator role required");
                }
                if !existing.iter().any(|b| {
                    dainet_registry::verify(b, policy, now().unwrap_or(0))
                        .is_ok_and(|b| b.kind == 1)
                }) {
                    bail!("sync the signed proposal before validation");
                }
                match smoke(config, &model).await {
                    Ok(evidence) => (2, evidence),
                    Err(_) => (3, "validation-failed-v1"),
                }
            }
            "revoke" => {
                if maximum == 0 {
                    bail!("no previous validator decision");
                }
                (4, "owner-revoked-v1")
            }
            _ => bail!("unsupported registry command"),
        };
        let bytes = dainet_registry::sign(
            &key,
            policy,
            &model,
            kind,
            maximum.checked_add(1).context("sequence overflow")?,
            now()?,
            evidence,
        )?;
        call(config, 21, root, 0, bytes, "").await?;
    }
    let reply = call(config, 22, root, 0, vec![], "").await?;
    println!("{}", String::from_utf8(reply.data)?);
    Ok(())
}
async fn smoke(config: &Config, model: &Manifest) -> Result<&'static str> {
    if model.runtime == "smollm2-135m-instruct-v1" {
        return smollm2_smoke(config, model).await;
    }
    if model.architecture != "gpt2"
        || !matches!(
            model.runtime.as_str(),
            "gpt2-reference-v1" | "gpt2-pipeline-v1"
        )
        || model.runtime_version != "1"
        || model.validation_suite != "gpt2-reference-v1"
        || model.quantization != "float32"
        || model.minimum_ram < 536870912
        || model.minimum_ram > config.resources.ram_bytes
    {
        bail!("unsupported validation suite or memory claim");
    }
    dainet_store::verify_artifacts(&config.cache_dir, model)?;
    let mut stream = tokio::net::UnixStream::connect(&config.socket_path).await?;
    dainet_api::write_message(
        &mut stream,
        &dainet_api::ControlRequest {
            version: dainet_api::CONTROL_VERSION,
            command: "infer".into(),
            store: None,
            runtime: Some(dainet_protocol::runtime::Request {
                version: 1,
                model_root: model.id()?,
                prompt: "hello world".into(),
                max_tokens: 4,
                memory_bytes: model.minimum_ram,
                device: "cpu".into(),
                purpose: 1,
                ..Default::default()
            }),
        },
    )
    .await?;
    let mut tokens = vec![];
    for _ in 0..5 {
        let event: dainet_protocol::runtime::Event = dainet_api::read_message_timeout(
            &mut stream,
            std::time::Duration::from_secs(config.resources.max_seconds as u64 + 5),
        )
        .await?;
        match event.kind {
            1 => tokens.push(event.token_id),
            2 => {
                if tokens != [3, 3, 3, 3] {
                    bail!("reference token mismatch");
                }
                if model.runtime == "gpt2-pipeline-v1" {
                    stage_smoke(config, model).await?;
                }
                return Ok(dainet_registry::GPT2_VALIDATION_EVIDENCE);
            }
            _ => bail!("reference runtime rejected"),
        }
    }
    bail!("missing validation completion")
}

async fn smollm2_smoke(config: &Config, model: &Manifest) -> Result<&'static str> {
    const EXPECTED: &[u32] = &[504, 3575, 282, 4649, 314, 7042, 30, 2];
    if model.architecture != "llama"
        || model.runtime_version != "1"
        || model.validation_suite != "smollm2-pinned-greedy-v1"
        || model.quantization != "bfloat16"
        || model.minimum_ram != 2 * 1024 * 1024 * 1024
        || model.minimum_ram > config.resources.ram_bytes
    {
        bail!("unsupported trained validation suite or memory claim");
    }
    // This also enforces the fixed architecture, artifact list, sizes and
    // whole-model-only declaration before the isolated adapter performs its
    // independent publisher SHA-256 checks.
    dainet_store::manifest::execution_artifacts(model, 0)?;
    dainet_store::verify_artifacts(&config.cache_dir, model)?;
    let mut stream = tokio::net::UnixStream::connect(&config.socket_path).await?;
    dainet_api::write_message(
        &mut stream,
        &dainet_api::ControlRequest {
            version: dainet_api::CONTROL_VERSION,
            command: "infer".into(),
            store: None,
            runtime: Some(dainet_protocol::runtime::Request {
                version: 1,
                model_root: model.id()?,
                prompt: "What is the capital of France?".into(),
                max_tokens: 32,
                memory_bytes: model.minimum_ram,
                device: "cpu".into(),
                purpose: 1,
                ..Default::default()
            }),
        },
    )
    .await?;
    let mut tokens = vec![];
    for _ in 0..=EXPECTED.len() {
        let event: dainet_protocol::runtime::Event = dainet_api::read_message_timeout(
            &mut stream,
            std::time::Duration::from_secs(config.resources.max_seconds as u64 + 5),
        )
        .await?;
        match event.kind {
            1 => {
                tokens.push(event.token_id);
                if !EXPECTED.starts_with(&tokens) {
                    bail!("trained reference token mismatch");
                }
            }
            2 => {
                if tokens != EXPECTED {
                    bail!("trained reference completion mismatch");
                }
                return Ok(dainet_registry::SMOLLM2_VALIDATION_EVIDENCE);
            }
            _ => bail!("trained reference runtime rejected"),
        }
    }
    bail!("missing trained validation completion")
}

async fn stage_smoke(config: &Config, model: &Manifest) -> Result<()> {
    use dainet_protocol::runtime::{Event, Request, StageInput};
    let mut input = StageInput {
        stage: 1,
        ..Default::default()
    };
    for stage in 1..=2 {
        input.stage = stage;
        let mut stream = tokio::net::UnixStream::connect(&config.socket_path).await?;
        dainet_api::write_message(
            &mut stream,
            &dainet_api::ControlRequest {
                version: dainet_api::CONTROL_VERSION,
                command: "infer".into(),
                store: None,
                runtime: Some(Request {
                    version: 1,
                    model_root: model.id()?,
                    prompt: "hello world".into(),
                    max_tokens: 1,
                    device: "cpu".into(),
                    purpose: 1,
                    stage_input: input.encode_to_vec(),
                    ..Default::default()
                }),
            },
        )
        .await?;
        let event: Event = dainet_api::read_message_timeout(
            &mut stream,
            std::time::Duration::from_secs(config.resources.max_seconds as u64 + 5),
        )
        .await?;
        let done: Event =
            dainet_api::read_message_timeout(&mut stream, std::time::Duration::from_secs(5))
                .await?;
        if event.kind != 1
            || done.kind != 2
            || event.input_tokens != 2
            || (stage == 1 && event.activation.len() != 256)
            || (stage == 2 && event.token_id != 3)
        {
            bail!("stage reference mismatch");
        }
        input.activation = event.activation;
        input.prompt_tokens = event.input_tokens;
    }
    Ok(())
}
