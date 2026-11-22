//! Requester-owned finite schedule. No automatic retries or route replacement.
use super::*;
use dainet_protocol::{
    pipeline::StageResult,
    public_work::{Plan, Specification},
};
use dainet_settlement::pipeline_work::{pipeline_runtime, pipeline_suite, Parent};
use serde::Deserialize;
use serde_json::{json, Value};

fn scope(engine: &Engine, parent: &Parent) -> Result<()> {
    context(engine)?;
    parent.validate()?;
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("pipeline profile")?;
    ensure!(
        parent.payer == engine.identity.public_key()
            && hex::encode(&parent.genesis) == profile.genesis_hash
            && hex::encode(&parent.reservation_genesis) == profile.reservation_genesis
            && Some(hex::encode(&parent.profile).as_str())
                == engine.config.trusted_profile_fingerprint.as_deref()
            && parent.adapter == dainet_reference_execution::runtime_root(),
        "pipeline owner/network/adapter scope"
    );
    Ok(())
}
fn model(engine: &Engine, job: &StageJob) -> Result<()> {
    let parent = job.validate()?;
    let root = format!("blake3:{}", hex::encode(&parent.model));
    let manifest = dainet_store::manifest::verify(
        &engine
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?
            .manifest(&root)?,
    )?;
    crate::runtime_registry::FundedRequest::validate_pipeline_model(job, &manifest)?;
    ensure!(
        engine
            .registry
            .as_ref()
            .context("pipeline registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?
            .status(&manifest, dainet_scheduler::now()?)?
            .state
            == "admitted",
        "pipeline model not currently admitted"
    );
    if parent.hybrid {
        dainet_store::verify_execution(&engine.config.cache_dir, &manifest, 1)?;
    }
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    root: String,
    prompt: String,
    max_tokens: u32,
    maximum_debit: u64,
    stage_debit: u64,
    #[serde(default)]
    hybrid: bool,
    #[serde(default)]
    providers: Vec<String>,
}
async fn preview(engine: &Engine, bytes: &[u8]) -> Result<Value> {
    ensure!(!*engine.paused.borrow(), "pipeline paused");
    context(engine)?;
    let input: Input = serde_json::from_slice(bytes)?;
    dainet_store::manifest::validate_hash(&input.root)?;
    ensure!(input.providers.len() <= 2, "pipeline route bound");
    let state = finality::settlement_state(&engine.config)?
        .context("fresh pipeline finality unavailable")?
        .select_model(
            &hex::decode(&input.root[7..])?,
            &pipeline_runtime(&dainet_reference_execution::runtime_root())?,
            &pipeline_suite(),
        )?;
    ensure!(
        state.policy_enabled && input.maximum_debit <= state.available,
        "pipeline policy/balance unavailable"
    );
    let key = engine.identity.public_key().to_vec();
    let count = if input.hybrid { 1 } else { 2 };
    let mut peers = engine
        .network
        .as_ref()
        .context("pipeline peers")?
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
        .collect::<Vec<_>>();
    peers.sort_by_key(|p| (p.latency_ms, p.peer_id.clone()));
    let mut eligible = Vec::new();
    for peer in peers {
        let Some(id) = peer.node_id.strip_prefix("ed25519:") else {
            continue;
        };
        let Ok(k) = hex::decode(id) else { continue };
        if k.len() == 32
            && k != key
            && !state.assignment.reviewers.contains(&k)
            && !state.assignment.adjudicators.contains(&k)
            && !eligible.contains(&k)
        {
            eligible.push(k);
        }
    }
    let mut providers = if input.providers.is_empty() {
        eligible.into_iter().take(count).collect::<Vec<_>>()
    } else {
        let route = input
            .providers
            .iter()
            .map(|s| {
                hex::decode(
                    s.strip_prefix("ed25519:")
                        .context("pipeline provider identity")?,
                )
                .map_err(anyhow::Error::from)
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            route.len() == count && route.iter().all(|k| eligible.contains(k)),
            "pipeline route unavailable"
        );
        route
    };
    ensure!(
        providers.len() == count,
        "distinct pipeline providers unavailable"
    );
    if input.hybrid {
        providers.insert(0, key.clone());
    }
    let parent = Parent {
        version: 1,
        genesis: state.assignment.genesis.clone(),
        reservation_genesis: hex::decode(
            &engine
                .config
                .network_profile
                .as_ref()
                .context("pipeline profile")?
                .reservation_genesis,
        )?,
        assignment: state.assignment.id()?,
        model: state.assignment.model.clone(),
        adapter: dainet_reference_execution::runtime_root().to_vec(),
        payer: key,
        providers,
        nonce: rand::random::<[u8; 32]>().to_vec(),
        prompt: input.prompt,
        max_tokens: input.max_tokens,
        hybrid: input.hybrid,
        stage_ceilings: vec![
            if input.hybrid { 0 } else { input.stage_debit },
            input.stage_debit,
        ],
        maximum_debit: input.maximum_debit,
        expires_at: dainet_scheduler::now()?
            .checked_add(3600)
            .context("pipeline expiry")?,
        profile: hex::decode(
            engine
                .config
                .trusted_profile_fingerprint
                .as_ref()
                .context("pipeline pin")?,
        )?,
    };
    scope(engine, &parent)?;
    parent.validate_assignment(&state.assignment)?;
    model(
        engine,
        &StageJob {
            version: 1,
            parent: Some(parent.clone()),
            stage: 1,
            ..Default::default()
        },
    )?;
    Ok(
        json!({"version":1,"id":hex::encode(parent.commitment()?),"parent_hex":hex::encode(parent.encode_to_vec()),"root":input.root,"prompt":parent.prompt,"max_tokens":parent.max_tokens,"hybrid":parent.hybrid,"providers":parent.providers.iter().map(|p|format!("ed25519:{}",hex::encode(p))).collect::<Vec<_>>(),"maximum_debit":parent.maximum_debit,"stage_ceilings":parent.stage_ceilings,"expires_at":parent.expires_at,"reserved":0,"verification":"Each paid stage requires independent CPU recomputation and finalized quorum acceptance before the next stage. Fixed GPT2 stage shape only; this is not SmolLM splitting.","pricing":"Approval permits future signed stage quotes only within these ceilings. Completed accepted stages can be charged even if a later stage fails. Refunds never replenish approval; no automatic retry or route change.","privacy":"Providers, reviewers and adjudicators receive the prompt, generated prefix, and relevant activations. This is not confidential inference."}),
    )
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    id: String,
    parent_hex: String,
    maximum_debit: u64,
    accept: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    id: String,
    #[serde(default)]
    accept: bool,
}
fn id(value: &str) -> Result<Vec<u8>> {
    ensure!(
        value.len() == 64
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "pipeline identity"
    );
    Ok(hex::decode(value)?)
}
pub(crate) async fn manage(engine: &Engine, action: &str, bytes: &[u8]) -> Result<Value> {
    ensure!(bytes.len() <= 16384, "pipeline management request bounds");
    context(engine)?;
    match action {
        "preview" => preview(engine, bytes).await,
        "approve" => {
            ensure!(!*engine.paused.borrow(), "pipeline paused");
            let approval: Approval = serde_json::from_slice(bytes)?;
            ensure!(
                approval.accept && approval.parent_hex.len() <= 12288,
                "exact pipeline approval required"
            );
            let parent = Parent::decode_canonical(&hex::decode(&approval.parent_hex)?)?;
            scope(engine, &parent)?;
            ensure!(
                parent.commitment()?.as_slice() == id(&approval.id)?
                    && parent.maximum_debit == approval.maximum_debit,
                "pipeline approval changed"
            );
            let state = finality::settlement_state(&engine.config)?
                .context("fresh pipeline finality unavailable")?
                .select_current(&parent.assignment)?;
            ensure!(
                state.policy_enabled && parent.maximum_debit <= state.available,
                "pipeline policy/balance unavailable"
            );
            parent.validate_assignment(&state.assignment)?;
            model(
                engine,
                &StageJob {
                    version: 1,
                    parent: Some(parent.clone()),
                    stage: 1,
                    ..Default::default()
                },
            )?;
            let at = dainet_scheduler::now()?;
            let mut jobs = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job lock"))?;
            jobs.retire_pipeline_history(&engine.identity, at)?;
            jobs.approve_pipeline(&parent, at)?;
            status(engine, &id(&approval.id)?)
        }
        "list" => {
            ensure!(
                serde_json::from_slice::<Value>(bytes)? == json!({}),
                "pipeline list fields"
            );
            let ids = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job lock"))?
                .pipeline_ids()?;
            let values = ids.into_iter().map(|id| {
                let value = status(engine, &id)?;
                Ok(json!({"id":value["id"],"status":value["status"],"charged":value["charged"],"maximum_debit":value["maximum_debit"]}))
            }).collect::<Result<Vec<_>>>()?;
            Ok(json!({"version":1,"pipelines":values}))
        }
        "status" | "stop" => {
            let selection: Selection = serde_json::from_slice(bytes)?;
            let id = id(&selection.id)?;
            if action == "stop" {
                ensure!(selection.accept, "explicit pipeline stop required");
                engine
                    .jobs
                    .lock()
                    .map_err(|_| anyhow::anyhow!("job lock"))?
                    .stop_pipeline(&id)?;
            }
            status(engine, &id)
        }
        _ => anyhow::bail!("unknown pipeline operation"),
    }
}
fn status(engine: &Engine, id: &[u8]) -> Result<Value> {
    let jobs = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?;
    let record = jobs.pipeline(id)?;
    scope(engine, &record.parent)?;
    let mut text = String::new();
    let mut charged = 0u64;
    let mut refunded = 0u64;
    let mut complete = 0usize;
    let mut stages = vec![];
    for stage in &record.stages {
        if !stage.events.is_empty() && (stage.intent.is_empty() || !stage.outcome.is_empty()) {
            complete += 1;
            if stage.job.stage == 2 {
                text.push_str(StageResult::from_events(&stage.job, &stage.events)?.text());
            }
        }
        let outcome = if stage.outcome.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice::<Value>(&stage.outcome)?
        };
        charged = charged
            .checked_add(outcome["charged"].as_u64().unwrap_or(0))
            .context("pipeline charged overflow")?;
        refunded = refunded
            .checked_add(outcome["refunded"].as_u64().unwrap_or(0))
            .context("pipeline refund overflow")?;
        stages.push(json!({"stage":stage.job.stage,"token_index":stage.job.generated.len()/4,"intent":hex::encode(&stage.intent),"completed":!stage.events.is_empty(),"outcome":outcome}));
    }
    let at = dainet_scheduler::now()?;
    Ok(
        json!({"version":1,"id":hex::encode(id),"root":format!("blake3:{}",hex::encode(&record.parent.model)),"maximum_debit":record.parent.maximum_debit,"allocated_ceiling":record.allocated,"charged":charged,"refunded":refunded,"text":text,"stages":stages,"hybrid":record.parent.hybrid,"status":if complete==record.parent.max_tokens as usize*2 {"COMPLETED"} else if record.stopped {"STOPPED"} else if at>=record.parent.expires_at {"EXPIRED"} else {"RUNNING"},"finality":complete==record.parent.max_tokens as usize*2}),
    )
}
async fn allocate(engine: &Engine, id: &[u8], job: &StageJob) -> Result<()> {
    let parent = job.validate()?;
    scope(engine, parent)?;
    let state = finality::settlement_state(&engine.config)?
        .context("pipeline finality unavailable")?
        .select_current(&parent.assignment)?;
    ensure!(
        state.policy_enabled && !*engine.paused.borrow(),
        "pipeline paused or policy retired"
    );
    parent.validate_assignment(&state.assignment)?;
    model(engine, job)?;
    let span = public_quotes::quote_lifetime(state.assignment.maximum_lifetime_blocks);
    let blocks = span
        .checked_sub(state.assignment.challenge_blocks)
        .context("pipeline lifetime")?
        / 3;
    ensure!(blocks >= 4, "pipeline lifetime too short");
    let (network, fingerprint) = context(engine)?;
    let mut spec = Specification {
        version: 6,
        network: network.into(),
        fingerprint: fingerprint.into(),
        genesis: parent.genesis.clone(),
        reservation_genesis: parent.reservation_genesis.clone(),
        assignment: parent.assignment.clone(),
        payer: parent.payer.clone(),
        provider: job.provider()?.to_vec(),
        job: job.commitment()?.to_vec(),
        maximum_debit: parent.stage_ceilings[job.stage as usize - 1],
        sequence: state
            .sequence
            .checked_add(1)
            .context("pipeline payer sequence")?,
        provider_deadline: state
            .height
            .checked_add(blocks)
            .context("pipeline deadline")?,
        review_deadline: state
            .height
            .checked_add(blocks * 2)
            .context("pipeline deadline")?,
        final_deadline: state
            .height
            .checked_add(span)
            .context("pipeline deadline")?,
        pipeline: Some(job.clone()),
        ..Default::default()
    };
    spec.intent = spec.scoped_intent()?;
    let preview = public_quotes::quote_plan(engine, &state, spec).await?;
    let plan: Plan = dainet_protocol::public_work::canonical(
        &hex::decode(
            preview["plan_hex"]
                .as_str()
                .context("pipeline signed plan")?,
        )?,
        24576,
    )?;
    let current = finality::settlement_state(&engine.config)?
        .context("pipeline finality unavailable")?
        .select_current(&parent.assignment)?;
    let funding = dainet_protocol::public_work::funding(
        &plan,
        &current.assignment,
        current.height,
        dainet_scheduler::now()?,
    )?;
    finality::preview_funding(&engine.config, &engine.identity, funding.clone())?;
    ensure!(!*engine.paused.borrow(), "pipeline paused");
    let mut jobs = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?;
    jobs.enable_scoped_retention(&funding.genesis.as_slice().try_into()?, &engine.identity)?;
    jobs.approve_pipeline_stage(id, &plan, &funding, dainet_scheduler::now()?)
}
async fn local(engine: &Engine, id: &[u8], job: &StageJob) -> Result<()> {
    let parent = job.validate()?;
    let permit = engine.wait_content_capacity().await?;
    model(engine, job)?;
    ensure!(!*engine.paused.borrow(), "pipeline paused");
    engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?
        .begin_pipeline_local(id, job, dainet_scheduler::now()?)?;
    let job_id = hex::encode(rand::random::<[u8; 16]>());
    let request = dainet_protocol::runtime::Request {
        version: 1,
        job_id: job_id.clone(),
        model_root: format!("blake3:{}", hex::encode(&parent.model)),
        prompt: parent.prompt.clone(),
        max_tokens: 1,
        mode: "local".into(),
        device: "cpu".into(),
        stage_input: dainet_protocol::runtime::StageInput {
            stage: 1,
            generated: job.generated.clone(),
            ..Default::default()
        }
        .encode_to_vec(),
        ..Default::default()
    };
    let execution = async {
        let mut stream = engine.local_with_capacity(request, permit).await?;
        let mut bytes = vec![];
        loop {
            ensure!(
                !*engine.paused.borrow()
                    && dainet_scheduler::now()? < parent.expires_at
                    && !engine
                        .jobs
                        .lock()
                        .map_err(|_| anyhow::anyhow!("job lock"))?
                        .pipeline(id)?
                        .stopped,
                "pipeline stopped/paused/expired"
            );
            tokio::select! {
                event=stream.recv()=>{
                    let Some(event)=event else {break};
                    ensure!(event.job_id==job_id && bytes.len()+event.encoded_len()+10<=wire::MAX_TRANSCRIPT,"local pipeline transcript bound");
                    event.encode_length_delimited(&mut bytes)?;
                },
                _=tokio::time::sleep(Duration::from_secs(1))=>{}
            }
        }
        StageResult::from_events(job, &bytes)?;
        engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("job lock"))?
            .finish_pipeline_local(id, job, &bytes)
    };
    let result = tokio::time::timeout(
        Duration::from_secs(u64::from(engine.config.resources.max_seconds) + 50),
        execution,
    )
    .await
    .context("local pipeline timeout")?;
    if result.is_err() {
        engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("job lock"))?
            .stop_pipeline(id)?;
    }
    result
}
async fn advance(engine: &Engine, id: &[u8]) -> Result<()> {
    let record = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?
        .pipeline(id)?;
    scope(engine, &record.parent)?;
    if record.stopped {
        return Ok(());
    }
    if dainet_scheduler::now()? >= record.parent.expires_at {
        engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("job lock"))?
            .stop_pipeline(id)?;
        return Ok(());
    }
    if *engine.paused.borrow() {
        return Ok(());
    }
    if let Some(stage) = record.stages.last().filter(|s| s.events.is_empty()) {
        // An empty local completion after restart is never a new execution grant.
        if stage.intent.is_empty() || !stage.outcome.is_empty() {
            engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job lock"))?
                .stop_pipeline(id)?;
        }
        return Ok(());
    }
    let Some(job) = record.next_job(dainet_scheduler::now()?)? else {
        return Ok(());
    };
    if record.parent.hybrid && job.stage == 1 {
        local(engine, id, &job).await
    } else {
        allocate(engine, id, &job).await
    }
}
pub(crate) fn start(engine: Engine) -> Option<tokio::task::JoinHandle<()>> {
    if engine.config.mode == "private" {
        return None;
    }
    Some(tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        let mut cursor = 0usize;
        loop {
            tick.tick().await;
            let ids = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job lock"))
                .and_then(|j| j.pipeline_ids());
            let Ok(ids) = ids else { continue };
            if ids.is_empty() {
                continue;
            }
            cursor %= ids.len();
            let id = &ids[cursor];
            cursor = cursor.wrapping_add(1);
            if advance(&engine, id).await.is_err() {
                eprintln!(
                    "{}",
                    json!({"event":"pipeline_waiting_for_verified_progress","parent":hex::encode(id)})
                );
            }
        }
    }))
}
