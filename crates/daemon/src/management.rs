use crate::runtime_client::Engine;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PublicSettlementSnapshot {
    schema_version: u32,
    profile_fingerprint: Option<String>,
    application_genesis: String,
    payer: String,
    account: String,
    intent: String,
    policy: String,
    observed_at_unix: u64,
    maximum_header_age_seconds: u64,
    finalized_state_height: u64,
    proof_header_height: u64,
    proof_header_hash: String,
    available: u64,
    sequence: u64,
    reservation_remaining: u64,
    cancelled: bool,
    provider_result: String,
    result_conflict: String,
    review_committed: bool,
    conflicting_review: bool,
    challenge: String,
    adjudication_committed: bool,
    adjudication_conflict: String,
    settle_at: u64,
    policy_enabled: bool,
}

fn hex32(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn optional_hex32(value: &str) -> bool {
    value.is_empty() || hex32(value)
}

fn release_stage(engine: &Engine) -> &'static str {
    match engine.config.mode.as_str() {
        "public-testnet" => "invited-public-testnet-candidate",
        "permissionless-testnet" => "permissionless-public-testnet-candidate",
        "production" => "production-capability-disabled-by-release-gates",
        _ => "private-poc",
    }
}

fn public_account(engine: &Engine) -> Result<Value> {
    if engine.config.mode == "private" {
        // Preserve the existing Desktop19/private management contract exactly.
        return Ok(Value::Null);
    }
    let expected_fingerprint = engine
        .config
        .trusted_profile_fingerprint
        .as_deref()
        .context("public profile fingerprint missing")?;
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("public network profile missing")?;
    let path = engine.config.data_dir.join("public-settlement.json");
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(&path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(json!({
                "status":"unavailable",
                "spendable":false,
                "reason":"no_finalized_snapshot"
            }));
        }
        Err(error) => return Err(error.into()),
    };
    let meta = file.metadata()?;
    let uid = rustix::process::getuid().as_raw();
    ensure!(
        meta.is_file()
            && meta.uid() == uid
            && meta.mode() & 0o077 == 0
            && (1..=16_384).contains(&meta.len()),
        "unsafe finalized public settlement snapshot"
    );
    let mut bytes = Vec::new();
    file.take(16_385).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 16_384,
        "finalized public settlement snapshot too large"
    );
    let snapshot: PublicSettlementSnapshot = serde_json::from_slice(&bytes)?;
    ensure!(
        snapshot.schema_version == 1
            && snapshot.profile_fingerprint.as_deref() == Some(expected_fingerprint)
            && snapshot.application_genesis == profile.genesis_hash
            && snapshot.account == hex::encode(engine.identity.public_key())
            && hex32(&snapshot.application_genesis)
            && hex32(&snapshot.payer)
            && hex32(&snapshot.account)
            && hex32(&snapshot.intent)
            && hex32(&snapshot.policy)
            && hex32(&snapshot.proof_header_hash)
            && optional_hex32(&snapshot.provider_result)
            && optional_hex32(&snapshot.result_conflict)
            && optional_hex32(&snapshot.challenge)
            && optional_hex32(&snapshot.adjudication_conflict)
            && (1..=30).contains(&snapshot.maximum_header_age_seconds)
            && snapshot.proof_header_height == snapshot.finalized_state_height.saturating_add(1),
        "finalized public settlement snapshot scope mismatch"
    );
    let now = dainet_scheduler::now()?;
    ensure!(
        snapshot.observed_at_unix <= now.saturating_add(5),
        "finalized public settlement snapshot is from the future"
    );
    let age = now.saturating_sub(snapshot.observed_at_unix);
    let status = if age <= snapshot.maximum_header_age_seconds {
        "finalized"
    } else {
        "stale"
    };
    let mut value = serde_json::to_value(snapshot)?;
    value["status"] = json!(status);
    value["age_seconds"] = json!(age);
    // This file is display/operations evidence only. Spending remains gated by
    // fresh finality at the transaction-authorizing boundary.
    value["spendable"] = json!(false);
    Ok(value)
}

pub fn credits(engine: &Engine) -> Result<Vec<u8>> {
    engine.refresh_credits()?;
    let report = engine
        .ledger
        .as_ref()
        .map(|ledger| {
            ledger
                .lock()
                .map_err(|_| anyhow::anyhow!("credit journal unavailable"))?
                .account_report(&engine.identity.node_id())
        })
        .transpose()?;
    Ok(serde_json::to_vec(&json!({
        "version":dainet_api::management::VERSION,
        "release_stage":release_stage(engine),
        "observed_at":dainet_scheduler::now()?,
        "public_account":public_account(engine)?,
        "sponsored_allowance":null,
        "report":report,
        "note":"Public balances are displayed only from a profile-bound independently witnessed finalized snapshot; cached display state never authorizes spending."
    }))?)
}

pub fn snapshot(engine: &Engine, uptime: u64) -> Result<Vec<u8>> {
    let store = engine
        .store
        .lock()
        .map_err(|_| anyhow::anyhow!("store unavailable"))?;
    let usage = store.usage()?;
    let models = store.list()?;
    drop(store);
    let jobs = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job journal unavailable"))?
        .list()?;
    let balance = if engine.ledger.is_some() {
        Some(
            serde_json::from_slice::<serde_json::Value>(
                &engine
                    .credit_rpc(&dainet_store::rpc::Request {
                        operation: 40,
                        ..Default::default()
                    })?
                    .data,
            )
            .context("balance encoding")?,
        )
    } else {
        None
    };
    let value = json!({
        "version":dainet_api::management::VERSION,
        "software_version":env!("CARGO_PKG_VERSION"),
        "release_stage":release_stage(engine),
        "public_network_ready":false,
        "public_account":public_account(engine)?,
        "local_onboarding_available":engine.config.registry.is_none() && !engine.config.sharing,
        "uptime_seconds":uptime,
        "paused":*engine.paused.borrow(),
        "sharing":engine.config.sharing,
        "node_id":engine.identity.node_id(),
        "peer_id":engine.identity.peer_id()?,
        "running_revision":dainet_api::management::revision(&engine.config)?,
        "resources":engine.config.resources,
        "storage_quota":engine.config.storage_quota,
        "storage_used":usage,
        "models":models,
        "jobs":jobs.into_iter().take(32).collect::<Vec<_>>(),
        "balance":balance,
        "network":engine.network.as_ref().map(|n| {
            let network=n.snapshot();
            json!({"listeners":network.listeners,"peers":network.peers.into_iter().map(|p|
                json!({"peer_id":p.peer_id,"node_id":p.node_id,"connected":p.connected,"fresh":p.signed_record_fresh,"latency_ms":p.latency_ms,"banned":p.banned,"compute":p.compute})
            ).collect::<Vec<_>>()})
        }),
    });
    Ok(serde_json::to_vec(&value)?)
}
