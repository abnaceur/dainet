//! Finite, explicitly approved custody rounds over owner-consenting caches.
use crate::{finality, public_custody, public_quotes, runtime_client::Engine};
use anyhow::{ensure, Context, Result};
use dainet_protocol::public_work::{self as wire, Plan};
use dainet_scheduler::public_replicas::{Policy, Record};
use dainet_settlement::custody_work::{custody_runtime, custody_suite};
use prost::Message;
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    root: String,
    #[serde(default)]
    chunks: Vec<String>,
    #[serde(default)]
    providers: Vec<String>,
    slots: u32,
    maximum_attempts: u32,
    maximum_debit: u64,
    attempt_debit: u64,
    lease_seconds: u64,
    response_seconds: u64,
    duration_seconds: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    id: String,
    policy: Policy,
    accept: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stop {
    id: String,
    accept: bool,
}
fn current(engine: &Engine, policy: &Policy) -> Result<finality::SettlementState> {
    policy.validate()?;
    ensure!(
        engine.config.mode != "private" && !*engine.paused.borrow(),
        "replica coordination paused or unavailable"
    );
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("public profile")?;
    ensure!(
        profile.reference_rules()? >= 8
            && profile.network_id == policy.network
            && profile.genesis_hash == policy.genesis
            && profile.reservation_genesis == policy.reservation_genesis
            && engine.config.trusted_profile_fingerprint.as_deref()
                == Some(policy.fingerprint.as_str())
            && hex::encode(engine.identity.public_key()) == policy.payer,
        "replica network, owner or pin changed"
    );
    let state = finality::settlement_state(&engine.config)?
        .context("fresh replica authority unavailable")?
        .select_current(&hex::decode(&policy.assignment)?)?;
    ensure!(
        state.assignment.model == hex::decode(&policy.root[7..])?
            && state.assignment.runtime == custody_runtime()
            && state.assignment.suite == custody_suite(),
        "replica assignment changed"
    );
    Ok(state)
}
async fn preview(engine: &Engine, bytes: &[u8]) -> Result<Value> {
    let mut input: Input = serde_json::from_slice(bytes)?;
    ensure!(
        engine.config.mode != "private" && !*engine.paused.borrow(),
        "replica preview unavailable"
    );
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("public profile")?;
    ensure!(
        profile.reference_rules()? >= 8 && (60..=604800).contains(&input.duration_seconds),
        "replica profile or duration"
    );
    let state = finality::settlement_state(&engine.config)?
        .context("fresh replica state unavailable")?
        .select_model(
            &hex::decode(input.root.strip_prefix("blake3:").context("model root")?)?,
            &custody_runtime(),
            &custody_suite(),
        )?;
    let peer_keys = engine
        .network
        .as_ref()
        .context("replica network")?
        .snapshot()
        .peers
        .into_iter()
        .filter(|p| {
            p.connected
                && p.signed_record_fresh
                && !p.banned
                && engine.eligible(&p.peer_id)
                && p.model_roots.contains(&input.root)
        })
        .filter_map(|p| p.node_id.strip_prefix("ed25519:").map(str::to_owned))
        .filter(|key| {
            hex::decode(key).is_ok_and(|key| {
                key.len() == 32
                    && key != engine.identity.public_key()
                    && !state.assignment.reviewers.contains(&key)
                    && !state.assignment.adjudicators.contains(&key)
            })
        })
        .collect::<std::collections::BTreeSet<_>>();
    if input.providers.is_empty() {
        input.providers = peer_keys.into_iter().take(8).collect();
    }
    input.providers.sort();
    ensure!(
        !input.providers.is_empty() && input.providers.len() <= 8,
        "no eligible storage peers or too many providers"
    );
    // Obtain actual signed prices and exact manifest membership for the review.
    let quote = public_custody::prepare_for_providers(engine, &serde_json::to_vec(&json!({"root":input.root,"chunks":input.chunks,"budget":input.attempt_debit,"lease_seconds":input.lease_seconds,"response_seconds":input.response_seconds}))?, Some(&input.providers)).await?;
    let plan: Plan = wire::canonical(
        &hex::decode(quote["plan_hex"].as_str().context("custody plan")?)?,
        wire::MAX_PLAN,
    )?;
    let spec = plan.specification.context("custody specification")?;
    let job = spec.custody.context("custody job")?;
    let at = dainet_scheduler::now()?;
    let policy = Policy {
        version: 1,
        nonce: hex::encode(rand::random::<[u8; 32]>()),
        network: spec.network,
        fingerprint: spec.fingerprint,
        genesis: hex::encode(spec.genesis),
        reservation_genesis: hex::encode(spec.reservation_genesis),
        assignment: hex::encode(spec.assignment),
        payer: hex::encode(spec.payer),
        root: input.root,
        chunks: job
            .chunks
            .iter()
            .map(|c| format!("blake3:{}", hex::encode(&c.digest)))
            .collect(),
        providers: input.providers,
        slots: input.slots,
        maximum_attempts: input.maximum_attempts,
        maximum_debit: input.maximum_debit,
        attempt_debit: input.attempt_debit,
        lease_seconds: input.lease_seconds,
        response_seconds: input.response_seconds,
        created: at,
        expires: at
            .checked_add(input.duration_seconds)
            .context("replica expiry")?,
    };
    let state = current(engine, &policy)?;
    ensure!(
        policy.maximum_debit <= state.available,
        "replica ceiling exceeds currently available credits"
    );
    Ok(
        json!({"version":1,"id":policy.id()?,"policy":policy,"initial_reserved":quote["reserved"],
        "scope":"Finite sampled custody rounds; consenting caches acquire content independently. No paid placement bandwidth, continuous coverage or independent-operator claim.",
        "consent":"Approval allows new quoted leases within these exact terms until stopped, expired or exhausted. Each attempt consumes its full ceiling even if refunded. Already-started work can be charged after Stop."}),
    )
}
fn summary(record: Record) -> Value {
    let attempts = record.attempts.iter().map(|a| json!({"slot":a.slot,"intent":a.intent,"provider":a.provider,"created":a.created,
        "historical":a.outcome.is_some(),"status":a.outcome.as_ref().map(|v|&v["status"]),"finality":a.outcome.as_ref().map(|v|&v["finality"]),
        "charged":a.outcome.as_ref().map(|v|&v["charged"]),"refunded":a.outcome.as_ref().map(|v|&v["refunded"])})).collect::<Vec<_>>();
    json!({"id":record.id,"policy":record.policy,"stopped":record.stopped,"allocated_ceiling":record.allocated_ceiling,"clock_floor":record.clock_floor,"status":record.status,"attempts":attempts,
        "scope":"Historical custody rounds; current live replicas and independent operators are not established."})
}
pub async fn operation(engine: &Engine, command: &str, bytes: &[u8]) -> Result<Value> {
    ensure!(
        bytes.len() <= 8192 && engine.config.mode != "private",
        "replica request unavailable or oversized"
    );
    match command {
        "public_replica_preview" => preview(engine, bytes).await,
        "public_replica_approve" => {
            let approval: Approval = serde_json::from_slice(bytes)?;
            ensure!(
                approval.accept && approval.policy.id()? == approval.id,
                "explicit exact replica approval required"
            );
            let state = current(engine, &approval.policy)?;
            ensure!(
                approval.policy.maximum_debit <= state.available,
                "replica balance unavailable"
            );
            let mut jobs = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job lock"))?;
            let id = jobs.approve_replica_policy(&approval.policy, dainet_scheduler::now()?)?;
            let record = jobs
                .replica_policies()?
                .into_iter()
                .find(|r| r.id == id)
                .context("saved replica policy")?;
            Ok(
                json!({"version":1,"id":id,"status":record.status,"stopped":record.stopped,"funding_finality":false}),
            )
        }
        "public_replica_stop" => {
            let stop: Stop = serde_json::from_slice(bytes)?;
            ensure!(stop.accept, "confirmed replica stop required");
            engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job lock"))?
                .stop_replica_policy(&stop.id)?;
            Ok(
                json!({"version":1,"id":stop.id,"status":"STOPPED","pending_cancellation":"Already-started work can be charged; final settlement remains authoritative."}),
            )
        }
        "public_replica_list" => {
            ensure!(
                bytes.is_empty() || bytes == b"{}",
                "replica list has no arguments"
            );
            let mut jobs = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job lock"))?;
            jobs.reconcile_replica_outcomes()?;
            let rows = jobs.replica_policies()?.into_iter().map(|r|json!({"id":r.id,"root":r.policy.root,"stopped":r.stopped,"status":r.status,"expires":r.policy.expires,"maximum_debit":r.policy.maximum_debit,"allocated_ceiling":r.allocated_ceiling,"attempts":r.attempts.len(),"terminal":r.attempts.iter().filter(|a|a.outcome.is_some()).count()})).collect::<Vec<_>>();
            Ok(json!({"version":1,"policies":rows}))
        }
        "public_replica_status" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Query {
                id: String,
            }
            let query: Query = serde_json::from_slice(bytes)?;
            let mut jobs = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job lock"))?;
            jobs.reconcile_replica_outcomes()?;
            Ok(summary(
                jobs.replica_policies()?
                    .into_iter()
                    .find(|r| r.id == query.id)
                    .context("unknown replica policy")?,
            ))
        }
        _ => anyhow::bail!("unknown replica operation"),
    }
}
async fn advance(engine: &Engine, record: &Record) -> Result<()> {
    let at = dainet_scheduler::now()?;
    ensure!(
        !record.stopped && at >= record.clock_floor && at < record.policy.expires,
        "replica stopped, expired or clock rollback"
    );
    ensure!(
        record.attempts.len() < record.policy.maximum_attempts as usize
            && record.allocated_ceiling + record.policy.attempt_debit
                <= record.policy.maximum_debit,
        "replica approval exhausted"
    );
    let state = current(engine, &record.policy)?;
    ensure!(
        state.available >= record.policy.attempt_debit,
        "replica balance unavailable"
    );
    // Wait for all earlier local approvals to acquire their sequence in finalized
    // state. The ordinary signer still arbitrates concurrent manual approvals.
    {
        let jobs = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("job lock"))?;
        for request in jobs.public_requests(true)? {
            let funding =
                dainet_settlement::reference_funding::Funding::decode(request.funding.as_slice())?;
            ensure!(
                funding.sequence <= state.sequence,
                "earlier payer sequence not finalized"
            );
        }
    }
    let slot = (0..record.policy.slots)
        .filter(|slot| {
            !record
                .attempts
                .iter()
                .any(|a| a.slot == *slot && a.outcome.is_none())
        })
        .min_by_key(|slot| record.attempts.iter().filter(|a| a.slot == *slot).count())
        .context("all replica slots pending")?;
    // Rotate among explicitly approved keys, including replacements. Successful
    // historical custody is not a promise that a new quote will be available.
    let cursor = ((at / 30) as usize + record.attempts.len()) % record.policy.providers.len();
    let provider = (0..record.policy.providers.len())
        .map(|n| &record.policy.providers[(cursor + n) % record.policy.providers.len()])
        .find(|p| {
            !record
                .attempts
                .iter()
                .any(|a| a.provider == **p && a.outcome.is_none())
        })
        .context("all approved replica providers busy")?;
    let quote = public_custody::prepare(engine,&serde_json::to_vec(&json!({"root":record.policy.root,"chunks":record.policy.chunks,"provider":format!("ed25519:{provider}"),"budget":record.policy.attempt_debit,"lease_seconds":record.policy.lease_seconds,"response_seconds":record.policy.response_seconds}))?).await?;
    let plan: Plan = wire::canonical(
        &hex::decode(quote["plan_hex"].as_str().context("custody plan")?)?,
        wire::MAX_PLAN,
    )?;
    let spec = plan
        .specification
        .as_ref()
        .context("replica specification")?;
    record.policy.permits(spec)?;
    public_quotes::scope(engine, spec)?;
    let state = current(engine, &record.policy)?;
    let funding = wire::funding(
        &plan,
        &state.assignment,
        state.height,
        dainet_scheduler::now()?,
    )?;
    finality::preview_funding(&engine.config, &engine.identity, funding.clone())?;
    let mut jobs = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?;
    jobs.enable_scoped_retention(&funding.genesis.as_slice().try_into()?, &engine.identity)?;
    jobs.approve_replica_attempt(&record.id, slot, &plan, &funding, dainet_scheduler::now()?)?;
    Ok(())
}
pub fn start(engine: Engine) -> Option<tokio::task::JoinHandle<()>> {
    if engine.config.mode == "private" {
        return None;
    }
    Some(tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(5));
        let mut cursor = 0usize;
        let mut retirement_at = tokio::time::Instant::now();
        loop {
            tick.tick().await;
            if *engine.paused.borrow() {
                continue;
            }
            if tokio::time::Instant::now() >= retirement_at {
                if let (Ok(mut jobs), Ok(at)) = (engine.jobs.lock(), dainet_scheduler::now()) {
                    let _ = jobs.retire_replica_history(&engine.identity, at);
                }
                retirement_at = tokio::time::Instant::now() + Duration::from_secs(60);
            }
            let records = (|| -> Result<_> {
                let mut jobs = engine
                    .jobs
                    .lock()
                    .map_err(|_| anyhow::anyhow!("job lock"))?;
                jobs.reconcile_replica_outcomes()?;
                Ok(jobs
                    .replica_policies()?
                    .into_iter()
                    .filter(|r| !r.stopped)
                    .collect::<Vec<_>>())
            })();
            let Ok(records) = records else {
                continue;
            };
            if records.is_empty() {
                continue;
            }
            cursor %= records.len();
            let record = &records[cursor];
            cursor += 1;
            let at = dainet_scheduler::now().unwrap_or(u64::MAX);
            // Advance the clock floor before asynchronous peer work, including
            // failed rounds, so restart/rollback cannot revive expired consent.
            if engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job lock"))
                .and_then(|mut j| j.replica_status(&record.id, at, "CHECKING"))
                .is_err()
            {
                continue;
            }
            let result =
                tokio::time::timeout(Duration::from_secs(40), advance(&engine, record)).await;
            let status = if at >= record.policy.expires {
                "EXPIRED"
            } else if record.attempts.len() >= record.policy.maximum_attempts as usize
                || record.allocated_ceiling + record.policy.attempt_debit
                    > record.policy.maximum_debit
            {
                "EXHAUSTED"
            } else if matches!(result, Ok(Ok(()))) {
                "RUNNING"
            } else {
                "WAITING_FOR_VERIFIED_STORAGE_OR_SETTLEMENT"
            };
            if let Ok(mut jobs) = engine.jobs.lock() {
                let _ = jobs.replica_status(
                    &record.id,
                    dainet_scheduler::now().unwrap_or(u64::MAX),
                    status,
                );
            }
        }
    }))
}
