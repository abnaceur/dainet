//! Actual isolated purpose-7 execution. A copied transcript cannot construct
//! this private completed-run value or obtain a local decision signature.
use super::*;
use dainet_protocol::{pipeline::StageResult, runtime as runtime_wire};
use dainet_settlement::pipeline_work::{pipeline_runtime, pipeline_suite};

pub(super) struct Completed {
    pub result: StageResult,
    pub events: Vec<u8>,
}

pub(super) async fn run(
    engine: &Engine,
    work: &wire::Work,
    intent: &[u8],
    role: u32,
    nonce: &[u8],
    permit: tokio::sync::OwnedSemaphorePermit,
) -> Result<Completed> {
    let job = work.validate()?;
    owner_policy(engine)?;
    ensure!((1..=3).contains(&role), "pipeline runtime role");
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("pipeline profile")?;
    ensure!(profile.reference_rules()? == 8, "pipeline requires rules 8");
    let job_id = hex::encode(rand::random::<[u8; 16]>());
    let local = engine.identity.public_key();
    let envelope = wire::BrokerRequest {
        version: 1,
        job: Some(job.clone()),
        funding: Some(runtime_wire::FundedExecution {
            profile_fingerprint: engine
                .config
                .trusted_profile_fingerprint
                .clone()
                .context("pipeline profile pin")?,
            work_policy: current_funding_policy(engine, intent)?.to_vec(),
            payer: job.validate()?.payer.clone(),
            intent: intent.to_vec(),
            executor: local.to_vec(),
            work_id: scoped_work_id(intent, role, &local)?,
            start_nonce: nonce.to_vec(),
            role,
            runtime: pipeline_runtime(&dainet_reference_execution::runtime_root())?.to_vec(),
            suite: pipeline_suite().to_vec(),
            ..Default::default()
        }),
    };
    let request = runtime_wire::Request {
        version: 1,
        purpose: wire::BROKER_PURPOSE,
        job_id: job_id.clone(),
        model_root: format!("blake3:{}", hex::encode(&job.validate()?.model)),
        prompt: job.validate()?.prompt.clone(),
        max_tokens: 1,
        stage_input: runtime_wire::StageInput {
            stage: job.stage,
            generated: job.generated.clone(),
            activation: job.activation.clone(),
            prompt_tokens: job.prompt_tokens,
        }
        .encode_to_vec(),
        mode: "local".into(),
        device: "cpu".into(),
        certificate: envelope.encode_to_vec(),
        ..Default::default()
    };
    // The daemon and broker independently reject caller proof bytes, wrong
    // scope, stale/cancelled starts, missing owner consent and repeated runs.
    wire::BrokerRequest::parse(&request, &dainet_reference_execution::runtime_root())?;
    let bound =
        Duration::from_secs(u64::from(engine.config.resources.max_seconds).saturating_add(50));
    tokio::time::timeout(bound, async {
        let mut events = engine.local_with_capacity(request, permit).await?;
        let mut bytes = Vec::new();
        while let Some(event) = events.recv().await {
            owner_policy(engine)?;
            ensure!(
                bytes
                    .len()
                    .saturating_add(event.encoded_len())
                    .saturating_add(10)
                    <= wire::MAX_TRANSCRIPT,
                "pipeline runtime evidence limit"
            );
            ensure!(event.job_id == job_id, "pipeline runtime job mismatch");
            event.encode_length_delimited(&mut bytes)?;
        }
        owner_policy(engine)?;
        Ok(Completed {
            result: StageResult::from_events(job, &bytes)?,
            events: bytes,
        })
    })
    .await
    .context("pipeline execution timeout")?
}
