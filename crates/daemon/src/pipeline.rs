//! Fixed requester-owned route. No KV cache, permanent coordinator, or hidden retries.
use crate::runtime_client::Engine;
use anyhow::{bail, Context, Result};
use dainet_protocol::runtime::{Event, Request, StageInput};
use dainet_scheduler::{self as work, Spec};
use prost::Message;
use std::time::Duration;
use tokio::sync::mpsc;
pub async fn submit(engine: Engine, request: Request) -> Result<mpsc::Receiver<Event>> {
    if engine.config.mode != "private" {
        bail!(
            "public pipeline execution requires finalized parent funding and stage authorization"
        );
    }
    if *engine.paused.borrow()
        || request.purpose != 0
        || !request.stage_input.is_empty()
        || !request.assistant_prefix.is_empty()
        || !(1..=4).contains(&request.max_tokens)
        || request.prompt.len() > 4096
        || !matches!(request.device.as_str(), "" | "cpu")
    {
        bail!("pipeline supports CPU, one to four tokens, and fixed admitted stages");
    }
    let hybrid = request.mode == "hybrid";
    let count = if hybrid { 1 } else { 2 };
    if request.max_budget < u64::from(request.max_tokens) * count as u64 {
        bail!("pipeline budget below stage-unit ceiling");
    }
    {
        let store = engine
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?;
        let model = dainet_store::manifest::verify(&store.manifest(&request.model_root)?)?;
        dainet_store::manifest::execution_artifacts(&model, 1)?;
        if engine
            .registry
            .as_ref()
            .context("registry required")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?
            .status(&model, work::now()?)?
            .state
            != "admitted"
        {
            bail!("pipeline model not admitted");
        }
        if hybrid {
            dainet_store::verify_execution(&engine.config.cache_dir, &model, 1)?;
        }
    }
    let mut peers: Vec<_> = engine
        .network
        .as_ref()
        .context("network disabled")?
        .snapshot()
        .peers
        .into_iter()
        .filter(|p| {
            p.connected
                && p.compute
                && p.signed_record_fresh
                && !p.banned
                && engine.eligible(&p.peer_id)
        })
        .collect();
    peers.sort_by_key(|p| (p.latency_ms, p.peer_id.clone()));
    let route = if request.providers.is_empty() {
        peers
            .into_iter()
            .take(count)
            .map(|p| p.peer_id)
            .collect::<Vec<_>>()
    } else {
        if request
            .providers
            .iter()
            .any(|id| !peers.iter().any(|p| &p.peer_id == id))
        {
            bail!("pipeline route unavailable");
        }
        request.providers.clone()
    };
    if route.len() != count || (count == 2 && route[0] == route[1]) {
        bail!("pipeline needs two distinct peers; hybrid needs one");
    }
    let spec = Spec {
        policy: engine
            .config
            .registry
            .as_ref()
            .map(|p| p.id())
            .transpose()?
            .unwrap_or_default(),
        job: request.job_id.clone(),
        model: request.model_root.clone(),
        input: work::hash(request.prompt.as_bytes()),
        tokens: request.max_tokens,
        budget: request.max_budget,
        deadline: work::now()? + engine.config.resources.max_seconds as u64,
        verification: 1,
        strategy: "whole".into(),
    };
    let budget =
        engine.reserve_credits(&spec.job, "", u64::from(request.max_tokens) * count as u64)?;
    {
        let mut jobs = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?;
        jobs.create(&spec, if hybrid { "hybrid" } else { "pipeline" })?;
        for state in ["ADVERTISED", "OFFERED", "RESERVED", "RUNNING"] {
            jobs.set(&spec.job, state)?;
        }
    }
    let mut cancelled = engine.token(&spec.job)?;
    let mut paused = engine.paused.subscribe();
    let (sender, receiver) = mpsc::channel(4);
    tokio::spawn(async move {
        let _budget = budget;
        let action = execute(&engine, &request, &route, hybrid, &sender);
        let result = tokio::select! {_=sender.closed()=>Err(anyhow::anyhow!("disconnected")),_=cancelled.wait_for(|v|*v)=>Err(anyhow::anyhow!("cancelled")),_=paused.wait_for(|v|*v)=>Err(anyhow::anyhow!("paused")),v=tokio::time::timeout(Duration::from_secs(engine.config.resources.max_seconds as u64),action)=>v.unwrap_or_else(|_|Err(anyhow::anyhow!("pipeline deadline")))};
        match result {
            Ok(input_tokens) => {
                let settled = engine
                    .jobs
                    .lock()
                    .map_err(|_| anyhow::anyhow!("journal lock"))
                    .and_then(|mut j| {
                        j.set(&spec.job, "VERIFYING")?;
                        j.set(&spec.job, "SETTLED")
                    });
                let event = if settled.is_ok() {
                    Event {
                        version: 1,
                        job_id: spec.job.clone(),
                        kind: 2,
                        generated_tokens: spec.tokens,
                        input_tokens,
                        ..Default::default()
                    }
                } else {
                    Event {
                        version: 1,
                        job_id: spec.job.clone(),
                        kind: 3,
                        error: "pipeline_cancelled_before_completion".into(),
                        ..Default::default()
                    }
                };
                let _ = tokio::time::timeout(Duration::from_secs(3), sender.send(event)).await;
            }
            Err(error) => {
                let _ = engine.jobs.lock().map(|mut j| j.set(&spec.job, "FAILED"));
                let _ = sender.try_send(Event {
                    version: 1,
                    job_id: spec.job.clone(),
                    kind: 3,
                    error: if error.to_string() == "pipeline deadline" {
                        "pipeline_deadline_completed_stages_remain_receipted"
                    } else {
                        "pipeline_failed_completed_stages_remain_receipted"
                    }
                    .into(),
                    ..Default::default()
                });
            }
        }
        engine.forget(&spec.job);
    });
    Ok(receiver)
}
async fn stage(
    engine: &Engine,
    request: &Request,
    input: StageInput,
    peer: Option<&String>,
) -> Result<Event> {
    let mut link = request.job_id.as_bytes().to_vec();
    link.extend((input.generated.len() as u32 / 4).to_le_bytes());
    link.extend(input.stage.to_le_bytes());
    let child = Request {
        version: 1,
        job_id: hex::encode(&work::hash(&link)[..16]),
        model_root: request.model_root.clone(),
        prompt: request.prompt.clone(),
        max_tokens: 1,
        device: "cpu".into(),
        stage_input: input.encode_to_vec(),
        budget_parent: request.job_id.clone(),
        mode: if peer.is_some() { "community" } else { "local" }.into(),
        providers: peer.into_iter().cloned().collect(),
        max_budget: 1,
        ..Default::default()
    };
    let mut stream = if peer.is_some() {
        crate::market_client::submit(engine.clone(), child).await?
    } else {
        engine.local(child).await?
    };
    let mut output = None;
    while let Some(event) = stream.recv().await {
        match event.kind {
            1 => {
                if output.replace(event).is_some() {
                    bail!("duplicate stage output");
                }
            }
            2 => return output.context("missing stage output"),
            _ => bail!("stage failed"),
        }
    }
    bail!("stage disconnected")
}
async fn execute(
    engine: &Engine,
    request: &Request,
    route: &[String],
    hybrid: bool,
    sender: &mpsc::Sender<Event>,
) -> Result<u32> {
    let mut generated = vec![];
    let mut prompt_tokens = 0;
    for index in 0..request.max_tokens {
        let first = stage(
            engine,
            request,
            StageInput {
                stage: 1,
                generated: generated.clone(),
                ..Default::default()
            },
            if hybrid { None } else { Some(&route[0]) },
        )
        .await?;
        if first.activation.len() != (first.input_tokens as usize + index as usize) * 128
            || !(1..=64).contains(&first.input_tokens)
            || index > 0 && first.input_tokens != prompt_tokens
        {
            bail!("activation context mismatch");
        }
        prompt_tokens = first.input_tokens;
        let second = stage(
            engine,
            request,
            StageInput {
                stage: 2,
                generated: generated.clone(),
                prompt_tokens,
                activation: first.activation,
            },
            Some(&route[route.len() - 1]),
        )
        .await?;
        if second.token_id >= 16
            || second.input_tokens != prompt_tokens
            || !second.activation.is_empty()
        {
            bail!("invalid stage token");
        }
        generated.extend(second.token_id.to_le_bytes());
        sender
            .send(Event {
                version: 1,
                job_id: request.job_id.clone(),
                kind: 1,
                token_id: second.token_id,
                text: second.text,
                generated_tokens: index + 1,
                input_tokens: prompt_tokens,
                ..Default::default()
            })
            .await
            .map_err(|_| anyhow::anyhow!("client disconnected"))?;
    }
    Ok(prompt_tokens)
}
