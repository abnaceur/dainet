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
    payer: String,
    account: String,
    intent: String,
    policy: String,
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
    #[serde(skip_serializing)]
    reservation: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PublicFinalitySnapshot {
    schema_version: u32,
    status: String,
    profile_fingerprint: Option<String>,
    application_genesis: String,
    observed_at_unix: u64,
    maximum_header_age_seconds: u64,
    finalized_state_height: u64,
    proof_header_height: u64,
    proof_header_hash: String,
    account: String,
    available: u64,
    sequence: u64,
    reservation_genesis: String,
    work_policy: String,
    assignment: String,
    policy_enabled: bool,
    reservations: Vec<PublicSettlementSnapshot>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PublicFinalityStatus {
    schema_version: u32,
    status: String,
    observed_at_unix: u64,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PublicSubmission {
    schema_version: u32,
    status: String,
    transaction_hash: String,
    intent: String,
    height: Option<u64>,
    observed_at_unix: u64,
    finality: bool,
    error: Option<String>,
}

fn read_private_file(path: &std::path::Path, maximum: usize) -> Result<Option<Vec<u8>>> {
    let mut file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let meta = file.metadata()?;
    let uid = rustix::process::getuid().as_raw();
    ensure!(
        meta.is_file() && meta.uid() == uid && meta.mode() & 0o077 == 0 && meta.len() > 0,
        "unsafe public finality state file"
    );
    let mut bytes = Vec::new();
    file.by_ref()
        .take(u64::try_from(maximum)?.saturating_add(1))
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= maximum,
        "public finality state file too large"
    );
    Ok(Some(bytes))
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

fn public_submission(engine: &Engine) -> Result<Value> {
    if engine.config.mode == "private" {
        return Ok(Value::Null);
    }
    let Some(bytes) =
        read_private_file(&engine.config.data_dir.join("public-submission.json"), 4096)?
    else {
        return Ok(Value::Null);
    };
    let submission: PublicSubmission = serde_json::from_slice(&bytes)?;
    ensure!(
        submission.schema_version == 1
            && matches!(
                submission.status.as_str(),
                "submitted" | "included" | "pending" | "finalized"
            )
            && hex32(&submission.transaction_hash)
            && hex32(&submission.intent)
            && submission.finality == (submission.status == "finalized"),
        "invalid public submission state"
    );
    Ok(serde_json::to_value(submission)?)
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
    if let Some(bytes) = read_private_file(
        &engine.config.data_dir.join("public-finality-status.json"),
        4096,
    )? {
        let state: PublicFinalityStatus = serde_json::from_slice(&bytes)?;
        ensure!(
            state.schema_version == 1,
            "unsupported public finality status"
        );
        if matches!(state.status.as_str(), "unavailable" | "conflict") {
            return Ok(json!({
                "status":state.status,
                "spendable":false,
                "observed_at_unix":state.observed_at_unix,
                "reason":state.error
            }));
        }
        ensure!(
            state.status == "finalized",
            "invalid public finality status"
        );
    }
    let path = engine.config.data_dir.join("public-finality.json");
    let bytes = match read_private_file(&path, 1_048_576)? {
        Some(bytes) => bytes,
        None => {
            return Ok(json!({
                "status":"unavailable",
                "spendable":false,
                "reason":"no_finalized_snapshot"
            }));
        }
    };
    let snapshot: PublicFinalitySnapshot = serde_json::from_slice(&bytes)?;
    ensure!(
        snapshot.schema_version == 1
            && snapshot.status == "finalized"
            && snapshot.profile_fingerprint.as_deref() == Some(expected_fingerprint)
            && snapshot.application_genesis == profile.genesis_hash
            && snapshot.account == hex::encode(engine.identity.public_key())
            && hex32(&snapshot.application_genesis)
            && hex32(&snapshot.account)
            && hex32(&snapshot.proof_header_hash)
            && snapshot.reservation_genesis == profile.reservation_genesis
            && snapshot.work_policy == profile.work_policy
            && hex32(&snapshot.reservation_genesis)
            && hex32(&snapshot.work_policy)
            && !snapshot.assignment.is_empty()
            && snapshot.assignment.len() <= 48_000
            && snapshot.policy_enabled
            && (1..=30).contains(&snapshot.maximum_header_age_seconds)
            && snapshot.proof_header_height == snapshot.finalized_state_height.saturating_add(1)
            && snapshot.reservations.len() <= 64
            && snapshot.reservations.iter().all(|reservation| {
                reservation.account == snapshot.account
                    && hex32(&reservation.payer)
                    && hex32(&reservation.account)
                    && hex32(&reservation.intent)
                    && hex32(&reservation.policy)
                    && optional_hex32(&reservation.provider_result)
                    && optional_hex32(&reservation.result_conflict)
                    && optional_hex32(&reservation.challenge)
                    && optional_hex32(&reservation.adjudication_conflict)
                    && !reservation.reservation.is_empty()
                    && reservation.reservation.len() <= 131_072
                    && reservation.reservation.len() % 2 == 0
                    && reservation
                        .reservation
                        .bytes()
                        .all(|byte| byte.is_ascii_hexdigit())
            }),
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
        "public_submission":public_submission(engine)?,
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
    let (jobs, settlement_inbox, settlement_vote_attempts, settlement_votes) = {
        let mut journal = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("job journal unavailable"))?;
        let jobs = journal.list()?;
        let settlement_inbox = journal.settlement_inbox(dainet_scheduler::now()?)?.len();
        let (settlement_vote_attempts, settlement_votes) = journal.settlement_vote_counts()?;
        (
            jobs,
            settlement_inbox,
            settlement_vote_attempts,
            settlement_votes,
        )
    };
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
        "public_submission":public_submission(engine)?,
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
        "settlement_inbox":settlement_inbox,
        "settlement_vote_attempts":settlement_vote_attempts,
        "settlement_votes":settlement_votes,
        "balance":balance,
        "network":engine.network.as_ref().map(|n| {
            let network=n.snapshot();
            json!({"listeners":network.listeners,"reachability":network.reachability,"external_addresses":network.external_addresses,"relay_addresses":network.relay_addresses,"upnp":network.upnp,"relay":network.relay,"peers":network.peers.into_iter().map(|p|
                json!({"peer_id":p.peer_id,"node_id":p.node_id,"connected":p.connected,"path":p.path,"fresh":p.signed_record_fresh,"latency_ms":p.latency_ms,"banned":p.banned,"compute":p.compute})
            ).collect::<Vec<_>>()})
        }),
    });
    Ok(serde_json::to_vec(&value)?)
}
