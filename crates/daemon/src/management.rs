use crate::runtime_client::Engine;
use anyhow::{Context, Result};
use serde_json::json;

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
        "release_stage":"private-poc",
        "observed_at":dainet_scheduler::now()?,
        "public_account":null,
        "sponsored_allowance":null,
        "report":report,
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
        "release_stage":"private-poc",
        "public_network_ready":false,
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
