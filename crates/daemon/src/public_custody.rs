mod peer;
mod review;
pub(crate) use peer::{execute, receive, validate_pending, Session};
pub(crate) use review::{decision, dispatch};
// Explicit sampled-storage quotes. Preview supplies no spending or execution authority.
use crate::{finality, public_quotes, runtime_client::Engine};
use anyhow::{ensure, Context, Result};
use dainet_protocol::public_work::Specification;
use dainet_settlement::{
    custody_work::{custody_runtime, custody_suite, CustodyJob},
    service_work::TransferChunk,
};
use serde::Deserialize;
use std::{collections::BTreeMap, time::Duration};

pub(crate) fn owner_policy(engine: &Engine, job: &CustodyJob, provider: bool) -> Result<()> {
    job.units()?;
    ensure!(
        engine.config.mode != "private"
            && engine.config.sharing
            && engine.config.resources.enabled
            && engine.config.public_custody_pricing.is_some()
            && !*engine.paused.borrow(),
        "sampled storage sharing disabled or paused"
    );
    ensure!(
        job.lease_seconds + job.response_seconds * 3 + 30
            <= u64::from(engine.config.resources.max_seconds),
        "storage lease exceeds owner execution time limit"
    );
    if provider {
        ensure!(
            engine
                .config
                .network
                .as_ref()
                .is_some_and(|n| n.serve_storage)
                && job.bytes()? <= engine.config.storage_quota,
            "storage serving or quota unavailable"
        );
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QuoteInput {
    root: String,
    #[serde(default)]
    chunks: Vec<String>,
    budget: u64,
    lease_seconds: u64,
    response_seconds: u64,
    #[serde(default)]
    provider: Option<String>,
}
pub async fn prepare(engine: &Engine, bytes: &[u8]) -> Result<serde_json::Value> {
    prepare_for_providers(engine, bytes, None).await
}
pub(crate) async fn prepare_for_providers(
    engine: &Engine,
    bytes: &[u8],
    providers: Option<&[String]>,
) -> Result<serde_json::Value> {
    ensure!(
        engine.config.mode != "private" && !*engine.paused.borrow() && bytes.len() <= 4096,
        "custody quote unavailable or oversized"
    );
    let mut input: QuoteInput = serde_json::from_slice(bytes)?;
    dainet_store::manifest::validate_hash(&input.root)?;
    // The bounded quote journal and peer request each retain their 2-KiB frame.
    ensure!(
        input.chunks.len() <= 16 && (1..=1_000_000_000).contains(&input.budget),
        "custody quote bounds"
    );
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("public profile")?;
    ensure!(
        profile.reference_rules()? >= 7,
        "custody requires scoped funding rules"
    );
    let network = engine
        .network
        .as_ref()
        .context("custody peers unavailable")?;
    let state = match finality::settlement_state(&engine.config) {
        Ok(Some(state)) => state,
        _ => {
            tokio::time::timeout(
                Duration::from_secs(6),
                finality::refresh(&engine.config, Some(network), engine.identity.public_key()),
            )
            .await
            .context("custody finality unavailable; retry after synchronization")??;
            finality::settlement_state(&engine.config)?
                .context("fresh custody state unavailable")?
        }
    };
    let state = state.select_model(
        &hex::decode(&input.root[7..])?,
        &custody_runtime(),
        &custody_suite(),
    )?;
    ensure!(
        state.policy_enabled
            && input.budget <= state.available
            && state.assignment.runtime == custody_runtime()
            && state.assignment.suite == custody_suite()
            && input.root == format!("blake3:{}", hex::encode(&state.assignment.model)),
        "custody assignment or balance unavailable"
    );
    let model = tokio::time::timeout(
        Duration::from_secs(8),
        crate::public_transfer::metadata(engine, &state, &input.root),
    )
    .await
    .context("custody metadata synchronization timed out")??;
    let content = model.chunks();
    if input.chunks.is_empty() {
        for chunk in &content {
            input.chunks.push(chunk.hash.clone());
            if input.chunks.len() == 16 {
                break;
            }
        }
        ensure!(!input.chunks.is_empty(), "selected model has no chunks");
    }

    let mut chunks = BTreeMap::new();
    for hash in &input.chunks {
        dainet_store::manifest::validate_hash(hash)?;
        let chunk = content
            .iter()
            .find(|c| c.hash == *hash)
            .context("requested custody chunk not in manifest")?;
        ensure!(
            chunks
                .insert(hex::decode(&hash[7..])?, chunk.size)
                .is_none(),
            "duplicate requested custody chunk"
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
                && providers.is_none_or(|keys| {
                    p.node_id
                        .strip_prefix("ed25519:")
                        .is_some_and(|key| keys.iter().any(|k| k == key))
                })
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
        .context("no connected distinct provider for custody")?
        .clone();
    let job = CustodyJob {
        version: 1,
        genesis: state.assignment.genesis.clone(),
        reservation_genesis: hex::decode(&profile.reservation_genesis)?,
        assignment: state.assignment.id()?,
        model: state.assignment.model.clone(),
        payer: engine.identity.public_key().to_vec(),
        provider: provider.clone(),
        lease_seconds: input.lease_seconds,
        response_seconds: input.response_seconds,
        request_nonce: rand::random::<[u8; 32]>().to_vec(),
        chunks: chunks
            .into_iter()
            .map(|(digest, bytes)| TransferChunk { digest, bytes })
            .collect(),
    };
    dainet_store::funded_transfer::validate_manifest(&job.content(), &model)?;
    job.units()?;
    let span = public_quotes::quote_lifetime(state.assignment.maximum_lifetime_blocks);
    let work = span
        .checked_sub(state.assignment.challenge_blocks)
        .context("custody lifetime")?
        / 3;
    ensure!(work >= 4, "custody assignment lifetime too short");
    let mut spec = Specification {
        version: 4,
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
        custody: Some(job),
        validation: None,
        pipeline: None,
        transfer: None,
        maximum_debit: input.budget,
        sequence: state
            .sequence
            .checked_add(1)
            .context("payer sequence exhausted")?,
        provider_deadline: state
            .height
            .checked_add(work)
            .context("custody deadline overflow")?,
        review_deadline: state
            .height
            .checked_add(work * 2)
            .context("custody deadline overflow")?,
        final_deadline: state
            .height
            .checked_add(span)
            .context("custody deadline overflow")?,
    };
    // Model metadata advertisement does not promise that the peer holds every
    // chunk or offers paid service. Try at most four actual signed offers under
    // one aggregate deadline; every alternative has its own bound job/intent.
    tokio::time::timeout(Duration::from_secs(30), async {
        let mut last = None;
        for provider in providers {
            spec.provider = provider.clone();
            let job = spec.custody.as_mut().context("custody job")?;
            job.provider = provider;
            spec.job = job.commitment()?.to_vec();
            spec.intent = spec.scoped_intent()?;
            match public_quotes::quote_plan(engine, &state, spec.clone()).await {
                Ok(plan) => return Ok(plan),
                Err(error) => last = Some(error),
            }
        }
        Err(last.context("custody providers unavailable")?)
    })
    .await
    .context("custody quote phase timed out")?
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
        "custody approval unavailable"
    );
    let approval: Approval = serde_json::from_slice(bytes)?;
    ensure!(
        approval.accept && approval.plan_hex.len() <= wire::MAX_PLAN * 2,
        "explicit custody approval required"
    );
    let plan: Plan = wire::canonical(&hex::decode(&approval.plan_hex)?, wire::MAX_PLAN)?;
    let spec = plan
        .specification
        .as_ref()
        .context("custody specification")?;
    public_quotes::scope(engine, spec)?;
    ensure!(
        spec.version == 4
            && spec.payer == engine.identity.public_key()
            && hex::encode(&spec.intent) == approval.intent
            && spec.maximum_debit == approval.maximum_debit,
        "custody approval changed"
    );
    let job = spec.custody.as_ref().context("custody job")?;
    let old = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .public_request(&spec.intent)
        .ok();
    if let Some(old) = old {
        ensure!(
            old.plan == plan.encode_to_vec() && old.execution == job.encode_to_vec(),
            "custody confirmation changed"
        );
        return crate::public_requester::status(engine, &spec.intent);
    }
    let state = finality::settlement_state(&engine.config)?
        .context("fresh custody finality unavailable")?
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
        &job.content(),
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
        serde_json::json!({"version":1,"status":"APPROVED","work_class":"custody",
        "intent":hex::encode(&spec.intent),"maximum_debit":spec.maximum_debit,"finality":false}),
    )
}
