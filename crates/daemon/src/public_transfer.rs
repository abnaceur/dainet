//! Explicit service quotes. Preview signs advisory requests, never funding.
mod delivery;
use crate::{finality, public_quotes, runtime_client::Engine};
use anyhow::{ensure, Context, Result};
use dainet_protocol::public_work::Specification;
use dainet_settlement::service_work::{
    transfer_runtime, transfer_suite, TransferChunk, TransferJob,
};
pub(crate) use delivery::{
    download, execute, provider_policy, receive, recover_receipts, resource_limits,
    validate_pending, Session,
};
use serde::Deserialize;
use std::{collections::BTreeMap, time::Duration};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QuoteInput {
    root: String,
    #[serde(default)]
    chunks: Vec<String>,
    budget: u64,
    #[serde(default)]
    provider: Option<String>,
}
pub async fn prepare(engine: &Engine, bytes: &[u8]) -> Result<serde_json::Value> {
    ensure!(
        engine.config.mode != "private" && !*engine.paused.borrow() && bytes.len() <= 4096,
        "transfer quote unavailable or oversized"
    );
    let mut input: QuoteInput = serde_json::from_slice(bytes)?;
    dainet_store::manifest::validate_hash(&input.root)?;
    // The bounded quote journal and peer request each retain their 2-KiB frame.
    ensure!(
        input.chunks.len() <= 16 && (1..=1_000_000_000).contains(&input.budget),
        "transfer quote bounds"
    );
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("public profile")?;
    ensure!(
        profile.reference_rules()? >= 7,
        "transfer requires scoped funding rules"
    );
    let network = engine
        .network
        .as_ref()
        .context("transfer peers unavailable")?;
    let state = match finality::settlement_state(&engine.config) {
        Ok(Some(state)) => state,
        _ => {
            tokio::time::timeout(
                Duration::from_secs(6),
                finality::refresh(&engine.config, Some(network), engine.identity.public_key()),
            )
            .await
            .context("transfer finality unavailable; retry after synchronization")??;
            finality::settlement_state(&engine.config)?
                .context("fresh transfer state unavailable")?
        }
    };
    let state = state.select_model(
        &hex::decode(&input.root[7..])?,
        &transfer_runtime(),
        &transfer_suite(),
    )?;
    ensure!(
        state.policy_enabled
            && input.budget <= state.available
            && state.assignment.runtime == transfer_runtime()
            && state.assignment.suite == transfer_suite()
            && input.root == format!("blake3:{}", hex::encode(&state.assignment.model)),
        "transfer assignment or balance unavailable"
    );
    let model = tokio::time::timeout(
        Duration::from_secs(8),
        metadata(engine, &state, &input.root),
    )
    .await
    .context("transfer metadata synchronization timed out")??;
    let content = model.chunks();
    if input.chunks.is_empty() {
        let store = engine
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?;
        for chunk in &content {
            if !store.chunk_present(&chunk.hash)? {
                input.chunks.push(chunk.hash.clone());
                if input.chunks.len() == 16 {
                    break;
                }
            }
        }
        ensure!(
            !input.chunks.is_empty(),
            "no missing content in the selected model"
        );
    }

    let mut chunks = BTreeMap::new();
    for hash in &input.chunks {
        dainet_store::manifest::validate_hash(hash)?;
        let chunk = content
            .iter()
            .find(|c| c.hash == *hash)
            .context("requested transfer chunk not in manifest")?;
        ensure!(
            chunks
                .insert(hex::decode(&hash[7..])?, chunk.size)
                .is_none(),
            "duplicate requested transfer chunk"
        );
    }
    let providers = network
        .snapshot()
        .peers
        .into_iter()
        .filter(|p| {
            p.connected
                && p.signed_record_fresh
                && !p.banned
                && engine.eligible(&p.peer_id)
                && p.model_roots.contains(&input.root)
                && input
                    .provider
                    .as_ref()
                    .is_none_or(|wanted| wanted == &p.node_id)
        })
        .filter_map(|p| {
            p.node_id
                .strip_prefix("ed25519:")
                .and_then(|s| hex::decode(s).ok())
        })
        .filter(|key| {
            key.len() == 32
                && key.as_slice() != engine.identity.public_key()
                && !state.assignment.reviewers.contains(key)
                && !state.assignment.adjudicators.contains(key)
        })
        .take(4)
        .collect::<Vec<_>>();
    let provider = providers
        .first()
        .context("no connected distinct provider for transfer")?
        .clone();
    let job = TransferJob {
        version: 1,
        genesis: state.assignment.genesis.clone(),
        reservation_genesis: hex::decode(&profile.reservation_genesis)?,
        assignment: state.assignment.id()?,
        model: state.assignment.model.clone(),
        payer: engine.identity.public_key().to_vec(),
        provider: provider.clone(),
        recipient: engine.identity.public_key().to_vec(),
        request_nonce: rand::random::<[u8; 32]>().to_vec(),
        chunks: chunks
            .into_iter()
            .map(|(digest, bytes)| TransferChunk { digest, bytes })
            .collect(),
    };
    dainet_store::funded_transfer::validate_manifest(&job, &model)?;
    let span = public_quotes::quote_lifetime(state.assignment.maximum_lifetime_blocks);
    let work = span
        .checked_sub(state.assignment.challenge_blocks)
        .context("transfer lifetime")?
        / 3;
    ensure!(work >= 4, "transfer assignment lifetime too short");
    let mut spec = Specification {
        version: 3,
        network: profile.network_id.clone(),
        fingerprint: engine
            .config
            .trusted_profile_fingerprint
            .clone()
            .context("profile pin")?,
        genesis: job.genesis.clone(),
        reservation_genesis: job.reservation_genesis.clone(),
        assignment: job.assignment.clone(),
        payer: job.payer.clone(),
        provider,
        intent: vec![],
        job: job.commitment()?.to_vec(),
        maximum_output_tokens: 0,
        transfer: Some(job),
        custody: None,
        validation: None,
        pipeline: None,
        maximum_debit: input.budget,
        sequence: state
            .sequence
            .checked_add(1)
            .context("payer sequence exhausted")?,
        provider_deadline: state
            .height
            .checked_add(work)
            .context("transfer deadline overflow")?,
        review_deadline: state
            .height
            .checked_add(work * 2)
            .context("transfer deadline overflow")?,
        final_deadline: state
            .height
            .checked_add(span)
            .context("transfer deadline overflow")?,
    };
    // Model metadata advertisement does not promise that the peer holds every
    // chunk or offers paid service. Try at most four actual signed offers under
    // one aggregate deadline; every alternative has its own bound job/intent.
    tokio::time::timeout(Duration::from_secs(30), async {
        let mut last = None;
        for provider in providers {
            spec.provider = provider.clone();
            let job = spec.transfer.as_mut().context("transfer job")?;
            job.provider = provider;
            spec.job = job.commitment()?.to_vec();
            spec.intent = spec.scoped_intent()?;
            match public_quotes::quote_plan(engine, &state, spec.clone()).await {
                Ok(plan) => return Ok(plan),
                Err(error) => last = Some(error),
            }
        }
        Err(last.context("transfer providers unavailable")?)
    })
    .await
    .context("transfer quote phase timed out")?
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    plan_hex: String,
    intent: String,
    maximum_debit: u64,
    accept: bool,
}
pub async fn submit(engine: &Engine, bytes: &[u8]) -> Result<serde_json::Value> {
    use dainet_protocol::public_work::{self as wire, Plan};
    use prost::Message;
    ensure!(
        bytes.len() <= 55_000 && !*engine.paused.borrow(),
        "transfer approval unavailable"
    );
    let approval: Approval = serde_json::from_slice(bytes)?;
    ensure!(
        approval.accept && approval.plan_hex.len() <= wire::MAX_PLAN * 2,
        "explicit transfer approval required"
    );
    let plan: Plan = wire::canonical(&hex::decode(&approval.plan_hex)?, wire::MAX_PLAN)?;
    let spec = plan
        .specification
        .as_ref()
        .context("transfer specification")?;
    public_quotes::scope(engine, spec)?;
    ensure!(
        spec.version == 3
            && spec.payer == engine.identity.public_key()
            && hex::encode(&spec.intent) == approval.intent
            && spec.maximum_debit == approval.maximum_debit,
        "transfer approval changed"
    );
    let job = spec.transfer.as_ref().context("transfer job")?;
    let old = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .public_request(&spec.intent)
        .ok();
    if let Some(old) = old {
        ensure!(
            old.plan == plan.encode_to_vec() && old.execution == job.encode_to_vec(),
            "transfer confirmation changed"
        );
        return crate::public_requester::status(engine, &spec.intent);
    }
    let state = finality::settlement_state(&engine.config)?
        .context("fresh transfer finality unavailable")?
        .select_current(&spec.assignment)?;
    let funding = wire::funding(
        &plan,
        &state.assignment,
        state.height,
        dainet_scheduler::now()?,
    )?;
    finality::preview_funding(&engine.config, &engine.identity, funding.clone())?;
    let manifest = engine
        .store
        .lock()
        .map_err(|_| anyhow::anyhow!("store lock"))?
        .manifest(&format!("blake3:{}", hex::encode(&job.model)))?;
    dainet_store::funded_transfer::validate_manifest(
        job,
        &dainet_store::manifest::verify(&manifest)?,
    )?;
    let mut jobs = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?;
    jobs.enable_scoped_retention(&funding.genesis.as_slice().try_into()?, &engine.identity)?;
    jobs.approve_public_request(
        &spec.intent,
        &plan.encode_to_vec(),
        &job.encode_to_vec(),
        &funding.encode_to_vec(),
    )?;
    Ok(
        serde_json::json!({"version":1,"status":"APPROVED","work_class":"transfer",
        "intent":hex::encode(&spec.intent),"maximum_debit":spec.maximum_debit,"finality":false}),
    )
}

/// A quote may cache signed metadata and admission records, never content bytes,
/// a spending authorization or a model-execution permission.
pub(crate) async fn metadata(
    engine: &Engine,
    state: &finality::SettlementState,
    root: &str,
) -> Result<dainet_store::manifest::Manifest> {
    let existing = engine
        .store
        .lock()
        .map_err(|_| anyhow::anyhow!("store lock"))?
        .manifest(root)
        .ok();
    let bytes = if let Some(bytes) = existing {
        bytes
    } else {
        let network = engine.network.as_ref().context("transfer metadata peers")?;
        let peers = network
            .snapshot()
            .peers
            .into_iter()
            .filter(|p| {
                p.connected
                    && p.signed_record_fresh
                    && !p.banned
                    && p.model_roots.iter().any(|v| v == root)
            })
            .take(4)
            .collect::<Vec<_>>();
        let mut selected = None;
        for peer in peers {
            let mut bytes = Vec::new();
            let result: Result<()> = async {
                loop {
                    let reply = network
                        .transfer(dainet_store::rpc::Request {
                            operation: 1,
                            id: root.into(),
                            offset: bytes.len() as u64,
                            peer: peer.peer_id.clone(),
                            ..Default::default()
                        })
                        .await?;
                    ensure!(
                        reply.error.is_empty()
                            && !reply.data.is_empty()
                            && reply.data.len() <= dainet_store::RANGE
                            && reply.total <= (dainet_store::manifest::MAX_MANIFEST + 128) as u64
                            && bytes.len() as u64 + reply.data.len() as u64 <= reply.total,
                        "transfer manifest frame"
                    );
                    bytes.extend(reply.data);
                    if bytes.len() as u64 == reply.total {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                ensure!(
                    dainet_store::manifest::verify(&bytes)?.id()? == root,
                    "transfer manifest changed"
                );
                Ok(())
            }
            .await;
            if result.is_ok() {
                selected = Some(bytes);
                break;
            }
        }
        selected.context("governed transfer manifest unavailable")?
    };
    let model = dainet_store::manifest::verify(&bytes)?;
    ensure!(model.id()? == root, "transfer metadata identity");
    // This description comes from the current freshly authenticated assignment.
    // The courier verifies and merges complete original signed history.
    let registry = state
        .registry
        .as_ref()
        .context("transfer registry authority")?;
    crate::funded_registry::recover(engine, &model, registry).await?;
    engine
        .store
        .lock()
        .map_err(|_| anyhow::anyhow!("store lock"))?
        .add_manifest(&bytes)?;
    Ok(model)
}
