use crate::runtime_client::Engine;
use anyhow::{ensure, Context, Result};
use prost::Message;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
};

/// The authenticated control socket admits the daemon owner and root (including
/// the Polkit helper). The daemon validates its own token; the caller need not
/// own or directly read the service account's private data directory.
pub fn web_ui_url(engine: &Engine) -> Result<Vec<u8>> {
    let gateway = engine
        .config
        .gateway
        .as_ref()
        .context("local web gateway is not configured")?;
    gateway.validate()?;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(engine.config.data_dir.join("api.token"))?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file()
            && meta.uid() == dainet_api::uid()
            && meta.mode() & 0o777 == 0o600
            && meta.nlink() == 1
            && meta.len() == 64,
        "invalid API token file"
    );
    let mut token = String::new();
    file.take(65).read_to_string(&mut token)?;
    ensure!(
        token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid API token"
    );
    Ok(serde_json::to_vec(
        &json!({"version":1,"url":format!("http://{}/#token={token}",gateway.listen)}),
    )?)
}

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
    #[serde(default, skip_serializing)]
    assignment: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PublicFinalitySnapshot {
    #[serde(default)]
    account_totals: Option<dainet_settlement::account_totals::Report>,
    #[serde(default, skip_serializing)]
    catalog: Option<serde_json::Value>,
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
    #[serde(default, skip_serializing)]
    registry: String,
    policy_enabled: bool,
    reservations: Vec<PublicSettlementSnapshot>,
}

impl PublicFinalitySnapshot {
    fn validate_authority(
        &self,
        profile: &dainet_api::public_profile::NetworkProfile,
    ) -> Result<()> {
        use dainet_settlement::reference_funding::{Assignment, Reservation};
        let rules = profile.reference_rules()?;
        let assignment = |encoded: &str, expected_policy: &str| -> Result<Assignment> {
            ensure!(
                !encoded.is_empty() && encoded.len() <= 4096,
                "snapshot assignment size"
            );
            let bytes = hex::decode(encoded)?;
            let value = Assignment::decode(bytes.as_slice())?;
            ensure!(
                value.encode_to_vec() == bytes,
                "snapshot assignment encoding"
            );
            value.validate_for_rules(rules)?;
            ensure!(
                hex::encode(&value.genesis) == profile.genesis_hash
                    && hex::encode(&value.policy) == expected_policy
                    && (rules == 8 || expected_policy == profile.work_policy),
                "snapshot assignment scope"
            );
            Ok(value)
        };
        let current = assignment(&self.assignment, &profile.work_policy)?;
        if !self.registry.is_empty() {
            ensure!(
                rules >= 5 && self.registry.len() <= 4096,
                "snapshot registry size/rules"
            );
            let registry =
                dainet_registry::governed::GovernedPolicy::parse(&hex::decode(&self.registry)?)?;
            ensure!(
                registry.digest()? == current.registry_policy
                    && registry.network == profile.network_id,
                "snapshot registry scope"
            );
        } else {
            ensure!(
                rules < 5 || !self.policy_enabled,
                "enabled snapshot registry unavailable"
            );
        }
        for view in &self.reservations {
            let historical = if view.assignment.is_empty() {
                ensure!(rules == 3, "snapshot historical assignment unavailable");
                current.clone()
            } else {
                assignment(&view.assignment, &view.policy)?
            };
            let bytes = hex::decode(&view.reservation)?;
            let reservation = Reservation::decode(bytes.as_slice())?;
            ensure!(
                reservation.encode_to_vec() == bytes,
                "snapshot reservation encoding"
            );
            let funding = reservation
                .funding
                .as_ref()
                .context("snapshot funded terms unavailable")?;
            ensure!(
                funding.assignment == historical.id()?
                    && funding.genesis == historical.genesis
                    && hex::encode(&funding.payer) == view.payer
                    && hex::encode(&funding.intent) == view.intent
                    && hex::encode(&historical.policy) == view.policy
                    && hex::encode(&funding.reservation_genesis) == profile.reservation_genesis,
                "snapshot historical funded scope"
            );
        }
        Ok(())
    }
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
        "production" => "production-profile-candidate",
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
    if profile.schema_version == 9 {
        snapshot
            .account_totals
            .as_ref()
            .context("committed lifetime account totals missing")?
            .validate(snapshot.available)?;
    } else {
        ensure!(
            snapshot.account_totals.is_none(),
            "legacy profile has no lifetime account totals"
        );
    }
    snapshot.validate_authority(profile)?;
    if profile.reference_rules()? == 8 {
        crate::finality::catalog::read_projection(
            &engine.config,
            snapshot
                .catalog
                .as_ref()
                .context("catalog projection missing")?,
            snapshot.proof_header_height,
            &snapshot.proof_header_hash,
        )?;
    } else {
        ensure!(snapshot.catalog.is_none(), "legacy catalog projection");
    }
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

/// Discovery is advisory. Only the independently verified current assignment
/// supplies the model identity; advertised model roots cannot expand the catalog.
pub fn public_model_catalog(engine: &Engine) -> Result<Vec<u8>> {
    ensure!(
        engine.config.mode != "private",
        "public catalog requires a public profile"
    );
    let state = crate::finality::settlement_state(&engine.config)?
        .context("fresh finalized model assignment unavailable")?;
    let network = engine
        .network
        .as_ref()
        .context("peer network unavailable")?;
    let snapshot = network.snapshot();
    let mut models = Vec::new();
    for slot in state.current.iter().filter(|s| s.policy_enabled) {
        let assignment = &slot.assignment;
        let root = format!("blake3:{}", hex::encode(&assignment.model));
        let mut providers = snapshot
            .peers
            .iter()
            .filter(|peer| {
                peer.connected
                    && peer.signed_record_fresh
                    && !peer.banned
                    && peer.model_roots.contains(&root)
            })
            .map(|p| p.peer_id.clone())
            .collect::<Vec<_>>();
        providers.sort();
        providers.dedup();
        providers.truncate(8);
        let service = if assignment.runtime == dainet_settlement::service_work::transfer_runtime()
            && assignment.suite == dainet_settlement::service_work::transfer_suite()
        {
            "transfer"
        } else if assignment.runtime == dainet_settlement::custody_work::custody_runtime()
            && assignment.suite == dainet_settlement::custody_work::custody_suite()
        {
            "custody"
        } else if assignment.runtime
            == dainet_settlement::validation_work::validation_runtime(
                &dainet_reference_execution::runtime_root(),
            )?
            && assignment.suite == dainet_settlement::validation_work::validation_suite()
        {
            "validation"
        } else if assignment.runtime
            == dainet_settlement::pipeline_work::pipeline_runtime(
                &dainet_reference_execution::runtime_root(),
            )?
            && assignment.suite == dainet_settlement::pipeline_work::pipeline_suite()
        {
            "pipeline"
        } else if assignment.runtime == dainet_reference_execution::runtime_root()
            && assignment.suite == dainet_reference_execution::suite_root()
        {
            "inference"
        } else {
            "unsupported"
        };
        models.push(json!({"version":1,"root":root,"providers":providers,"service":service,
            "assignment":hex::encode(assignment.id()?), "profile_fingerprint":engine.config.trusted_profile_fingerprint,
            "runtime_commitment":hex::encode(&assignment.runtime),"suite_commitment":hex::encode(&assignment.suite),
            "registry_policy":slot.registry.as_ref().map(|p|p.policy().and_then(|p|p.id())).transpose()?,
            "finalized_height":state.height}));
    }
    if engine
        .config
        .network_profile
        .as_ref()
        .context("catalog profile")?
        .reference_rules()?
        == 8
    {
        Ok(serde_json::to_vec(&json!({"version":2,"models":models}))?)
    } else {
        Ok(serde_json::to_vec(
            models
                .first()
                .context("governed model policy is disabled")?,
        )?)
    }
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
        "cache_repair":serde_json::from_slice::<Value>(&engine.replication_health()?)?,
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
