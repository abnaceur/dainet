//! Explicit checkpoint approval; peers only transport bounded historical headers.
use crate::runtime_client::Engine;
use anyhow::{ensure, Context, Result};
use dainet_api::{management::RecoveryEdit, Config};
use dainet_finality_verifier::{
    decode_light_block_json,
    journal::{DurableVerifier, RecoveryJournal, RecoveryProgress},
    Checkpoint, FinalityVerifier, TrustPolicy,
};
use dainet_protocol::runtime::{Event, RecoveryControl, Request};
use prost::Message;
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;
use tendermint::{Hash, Time};
static ERRORS: std::sync::Mutex<(Option<String>, Option<String>)> =
    std::sync::Mutex::new((None, None));
fn errors() -> Value {
    let saved = ERRORS.lock().unwrap_or_else(|e| e.into_inner());
    json!({"node":saved.0,"broker":saved.1})
}
fn now() -> Result<Time> {
    Ok(Time::now())
}
fn pin(config: &Config) -> Result<(Checkpoint, TrustPolicy)> {
    let p = config
        .network_profile
        .as_ref()
        .context("public profile required")?;
    p.verify_pin(
        config
            .trusted_profile_fingerprint
            .as_deref()
            .context("profile pin required")?,
    )?;
    Ok((
        Checkpoint {
            chain_id: p.chain_id.parse()?,
            height: p.checkpoint_height,
            block_hash: Hash::Sha256(hex::decode(&p.trusted_checkpoint)?.as_slice().try_into()?),
        },
        TrustPolicy {
            trusting_period: Duration::from_secs(p.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
    ))
}
fn open(engine: &Engine, time: Time) -> Result<RecoveryJournal> {
    let (pin, policy) = pin(&engine.config)?;
    RecoveryJournal::open(
        &engine.config.data_dir.join("public-finality.sqlite3"),
        &pin,
        policy,
        time,
        engine.identity.clone(),
    )
}
pub(crate) fn progress_json(p: &RecoveryProgress) -> Value {
    json!({"id":hex::encode(p.id),"origin_height":p.origin.height,"origin_hash":hex::encode(p.origin.block_hash.as_bytes()),"target_height":p.target.height,"target_hash":hex::encode(p.target.block_hash.as_bytes()),"cursor_height":p.cursor_height,"verified_headers":p.verified_headers,"complete":p.complete,"required_ancestor_height":p.required_ancestor.as_ref().map(|v|v.height)})
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HeaderBundle {
    pub(crate) schema_version: u32,
    pub(crate) light_blocks: Vec<Value>,
}
async fn fetch(engine: &Engine, height: u64, count: u32) -> Result<(Vec<Vec<u8>>, Vec<Vec<u8>>)> {
    ensure!(
        height > 0 && (1..=4).contains(&count),
        "recovery fetch bounds"
    );
    let network = engine
        .network
        .as_ref()
        .context("recovery peer transport unavailable")?;
    let p = engine.config.network_profile.as_ref().context("profile")?;
    let own = engine.identity.node_id();
    let peers = p
        .finality_peers
        .iter()
        .filter(|v| **v != own)
        .collect::<std::collections::BTreeSet<_>>();
    ensure!(
        peers.len() >= 2,
        "two distinct remote finality peers required"
    );
    let query = dainet_p2p::finality::Query {
        account: engine.identity.public_key().to_vec(),
        policy: hex::decode(&p.work_policy)?,
        height,
        maximum_headers: count,
        watches: vec![],
        headers_only: true,
        catalog_genesis: vec![],
        catalog_policies: vec![],
    };
    let mut results = Vec::new();
    for peer in peers {
        let result = network
            .finality(dainet_p2p::node_peer(peer)?, query.clone())
            .await;
        let Ok(reply) = result else { continue };
        if !reply.error.is_empty() {
            continue;
        }
        ensure!(
            reply.bundle.len() <= dainet_p2p::finality::MAX_BUNDLE,
            "recovery bundle size"
        );
        let bundle: HeaderBundle = serde_json::from_slice(&reply.bundle)?;
        ensure!(
            bundle.schema_version == 4 && bundle.light_blocks.len() == count as usize,
            "recovery bundle interval"
        );
        let mut bytes = Vec::new();
        for (index, value) in bundle.light_blocks.iter().enumerate() {
            let encoded = serde_json::to_vec(value)?;
            ensure!(
                decode_light_block_json(&encoded)?.height().value() == height + index as u64,
                "recovery bundle height"
            );
            bytes.push(encoded);
        }
        bytes.reverse();
        results.push(bytes);
        if results.len() == 2 {
            return Ok((results.remove(0), results.remove(0)));
        }
    }
    anyhow::bail!("two recovery header sources unavailable")
}
async fn target(
    engine: &Engine,
    edit: &RecoveryEdit,
    time: Time,
) -> Result<(Checkpoint, Vec<u8>, Vec<u8>)> {
    let (old, policy) = pin(&engine.config)?;
    let target = Checkpoint {
        chain_id: old.chain_id,
        height: edit.target_height,
        block_hash: Hash::Sha256(hex::decode(&edit.target_hash)?.as_slice().try_into()?),
    };
    let (mut a, mut b) = fetch(engine, target.height, 1).await?;
    let a = a.remove(0);
    let b = b.remove(0);
    FinalityVerifier::from_checkpoint(&target, decode_light_block_json(&a)?, policy, time)?;
    FinalityVerifier::from_checkpoint(&target, decode_light_block_json(&b)?, policy, time)?;
    Ok((target, a, b))
}
pub(crate) async fn operation(engine: &Engine, action: &str, bytes: &[u8]) -> Result<Value> {
    ensure!(bytes.len() <= 4096, "recovery management request bound");
    let _guard = crate::finality::SYNCHRONIZE_LOCK.lock().await;
    let time = now()?;
    if action == "public_recovery_status" {
        ensure!(bytes.is_empty() || bytes == b"{}", "recovery status fields");
        let (pin, policy) = pin(&engine.config)?;
        let path = engine.config.data_dir.join("public-finality.sqlite3");
        ensure!(path.is_file(), "existing finality journal required");
        if let Ok(fresh) = DurableVerifier::open_with_identity(
            &path,
            &pin,
            &[],
            policy,
            time,
            engine.identity.clone(),
        ) {
            return Ok(
                json!({"state":"current","height":fresh.checkpoint().height,"hash":hex::encode(fresh.checkpoint().block_hash.as_bytes())}),
            );
        }
        let recovery = open(engine, time)?;
        return Ok(
            json!({"state":"expired","height":recovery.origin().height,"hash":hex::encode(recovery.origin().block_hash.as_bytes()),"progress":recovery.progress(time)?.map(|p|progress_json(&p)),"last_courier_errors":errors()}),
        );
    }
    if action == "public_recovery_discard" {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Discard {
            id: String,
            accept: bool,
        }
        let edit: Discard = serde_json::from_slice(bytes)?;
        ensure!(edit.accept, "discard confirmation required");
        open(engine, time)?.discard(&hex::decode(edit.id)?.as_slice().try_into()?, time)?;
        return Ok(json!({"discarded":true}));
    }
    ensure!(
        matches!(
            action,
            "public_recovery_preview" | "public_recovery_approve"
        ),
        "unknown recovery operation"
    );
    let edit: RecoveryEdit = serde_json::from_slice(bytes)?;
    let apply = action == "public_recovery_approve";
    edit.validate(&engine.config, apply)?;
    let (configured_pin, policy) = pin(&engine.config)?;
    let path = engine.config.data_dir.join("public-finality.sqlite3");
    ensure!(path.is_file(), "existing finality journal required");
    if let Ok(fresh) = DurableVerifier::open_with_identity(
        &path,
        &configured_pin,
        &[],
        policy,
        time,
        engine.identity.clone(),
    ) {
        let head = fresh.checkpoint();
        if apply {
            return Ok(
                json!({"node_recovery_required":false,"state":"current","height":head.height}),
            );
        }
        let (target, a, _) = target(engine, &edit, time).await?;
        return Ok(
            json!({"version":1,"revision":edit.expected_revision,"node_recovery_required":false,"origin_height":head.height,"origin_hash":hex::encode(head.block_hash.as_bytes()),"target_height":target.height,"target_hash":edit.target_hash,"target_time":decode_light_block_json(&a)?.time().to_string(),"trust_period_seconds":engine.config.network_profile.as_ref().context("profile")?.trust_period_seconds,"external_checkpoint_confirmation_required":true}),
        );
    }
    let mut recovery = open(engine, time)?;
    let origin = recovery.origin();
    ensure!(
        edit.target_height > origin.height && edit.target_height - origin.height <= 10_000_000,
        "recovery target distance"
    );
    if apply {
        ensure!(
            edit.origin_height == origin.height
                && edit.origin_hash == hex::encode(origin.block_hash.as_bytes()),
            "recovery preview changed"
        );
        if let Some(progress) = recovery.progress(time)? {
            ensure!(
                progress.target.height == edit.target_height
                    && hex::encode(progress.target.block_hash.as_bytes()) == edit.target_hash,
                "different recovery pending; explicit discard required"
            );
            return Ok(json!({"approved":true,"progress":progress_json(&progress)}));
        }
    }
    let (target, a, b) = target(engine, &edit, time).await?;
    let block = decode_light_block_json(&a)?;
    if apply {
        let progress = recovery.approve(&origin, &target, &a, &b, now()?)?;
        Ok(json!({"approved":true,"progress":progress_json(&progress)}))
    } else {
        Ok(
            json!({"version":1,"node_recovery_required":true,"revision":edit.expected_revision,"origin_height":origin.height,"origin_hash":hex::encode(origin.block_hash.as_bytes()),"target_height":target.height,"target_hash":edit.target_hash,"target_time":block.time().to_string(),"trust_period_seconds":engine.config.network_profile.as_ref().context("profile")?.trust_period_seconds,"external_checkpoint_confirmation_required":true}),
        )
    }
}
async fn node_step(engine: &Engine) -> Result<()> {
    let _guard = crate::finality::SYNCHRONIZE_LOCK.lock().await;
    let mut recovery = open(engine, now()?)?;
    let Some(progress) = recovery.progress(now()?)? else {
        return Ok(());
    };
    if progress.complete {
        recovery.finish(&progress.id, now()?)?;
        return Ok(());
    }
    let count = (progress.cursor_height - progress.origin.height).min(3) as u32;
    let (a, b) = fetch(engine, progress.cursor_height - u64::from(count), count).await?;
    recovery.append(&progress.id, &a, &b, now()?)?;
    Ok(())
}
pub(crate) async fn broker_exchange(request: &RecoveryControl) -> Result<Value> {
    tokio::time::timeout(Duration::from_secs(10), async {
        let mut stream = tokio::net::UnixStream::connect(crate::runtime_broker::SOCKET).await?;
        crate::runtime_broker::write_registry_control(
            &mut stream,
            &Request {
                version: 1,
                purpose: 5,
                certificate: request.encode_to_vec(),
                ..Default::default()
            },
        )
        .await?;
        let reply: Event = crate::runtime_broker::read(&mut stream).await?;
        ensure!(
            reply
                == Event {
                    version: 1,
                    kind: 4,
                    text: reply.text.clone(),
                    ..Default::default()
                },
            "broker recovery rejected: {}",
            reply.error
        );
        let value: Value = serde_json::from_str(&reply.text)?;
        ensure!(
            value["profile_fingerprint"] == request.profile_fingerprint,
            "broker recovery response scope"
        );
        Ok(value)
    })
    .await
    .context("broker recovery timeout")?
}
async fn broker_step(engine: &Engine) -> Result<()> {
    let _guard = crate::runtime_registry_client::BROKER_UPDATE_LOCK
        .lock()
        .await;
    let mut request = RecoveryControl {
        profile_fingerprint: engine
            .config
            .trusted_profile_fingerprint
            .clone()
            .context("profile")?,
        ..Default::default()
    };
    let status = broker_exchange(&request).await?;
    if status["state"] != "expired" || status["approval"].is_null() {
        return Ok(());
    }
    let approval = &status["approval"];
    request.id = hex::decode(approval["id"].as_str().context("broker approval id")?)?;
    let progress = &status["progress"];
    if progress.is_null()
        || (progress["verified_headers"] == 1
            && !approval["floor"].is_null()
            && progress["required_ancestor_height"].is_null())
    {
        request.action = 2;
        let (a, b) = fetch(
            engine,
            approval["target_height"]
                .as_u64()
                .context("broker target")?,
            1,
        )
        .await?;
        request.primary = a;
        request.witness = b;
    } else if progress["complete"] == true {
        request.action = 4;
    } else {
        let origin = status["height"].as_u64().context("broker origin")?;
        let end = progress["required_ancestor_height"]
            .as_u64()
            .map(|h| h.min(origin))
            .unwrap_or(origin);
        let cursor = progress["cursor_height"]
            .as_u64()
            .context("broker cursor")?;
        ensure!(cursor > end, "broker recovery interval");
        let count = (cursor - end).min(3) as u32;
        let (a, b) = fetch(engine, cursor - u64::from(count), count).await?;
        request.action = 3;
        request.primary = a;
        request.witness = b;
    }
    broker_exchange(&request).await?;
    Ok(())
}
pub(crate) fn start(engine: Engine) -> Option<tokio::task::JoinHandle<()>> {
    (engine.config.mode != "private" && engine.config.network_profile.is_some()).then(|| {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                // Both domains remain halted on any error. Explicit status gives the
                // owner the failure without flooding the ordinary fresh-node logs.
                let node = tokio::time::timeout(Duration::from_secs(45), node_step(&engine))
                    .await
                    .context("node recovery timeout")
                    .and_then(|r| r);
                let broker = tokio::time::timeout(Duration::from_secs(45), broker_step(&engine))
                    .await
                    .context("broker recovery timeout")
                    .and_then(|r| r);
                let brief = |r: Result<()>| {
                    r.err()
                        .map(|e| e.to_string().chars().take(512).collect::<String>())
                };
                *ERRORS.lock().unwrap_or_else(|e| e.into_inner()) = (brief(node), brief(broker));
            }
        })
    })
}
