use super::*;
use dainet_protocol::public_work::{Plan, Specification};
use dainet_settlement::validation_work::{validation_runtime, validation_suite};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    root: String,
    budget: u64,
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    proposal_hex: Option<String>,
}
pub(crate) async fn prepare(engine: &Engine, bytes: &[u8]) -> Result<serde_json::Value> {
    ensure!(
        bytes.len() <= 8192 && !*engine.paused.borrow(),
        "validation quote unavailable or oversized"
    );
    context(engine)?;
    let input: Input = serde_json::from_slice(bytes)?;
    dainet_store::manifest::validate_hash(&input.root)?;
    ensure!(
        (1..=1_000_000_000).contains(&input.budget),
        "validation budget bounds"
    );
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("validation profile")?;
    let state = match finality::settlement_state(&engine.config)? {
        Some(state) => state,
        None => {
            tokio::time::timeout(
                Duration::from_secs(6),
                finality::refresh(
                    &engine.config,
                    engine.network.as_ref(),
                    engine.identity.public_key(),
                ),
            )
            .await
            .context("validation finality unavailable; retry after synchronization")??;
            finality::settlement_state(&engine.config)?
                .context("validation finality unavailable")?
        }
    }
    .select_model(
        &hex::decode(&input.root[7..])?,
        &validation_runtime(&dainet_reference_execution::runtime_root())?,
        &validation_suite(),
    )?;
    ensure!(
        state.policy_enabled && input.budget <= state.available,
        "validation policy or balance unavailable"
    );
    let model = dainet_store::manifest::verify(
        &engine
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?
            .manifest(&input.root)?,
    )?;
    let registry = state.registry.as_ref().context("validation registry")?;
    let proposal = if let Some(bytes) = input.proposal_hex {
        ensure!(
            bytes.len() <= wire::MAX_PROPOSAL * 2,
            "validation proposal bound"
        );
        hex::decode(bytes)?
    } else {
        let records = engine
            .registry
            .as_ref()
            .context("validation registry unavailable")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?
            .records_for_governed(&input.root, registry)?;
        let policy = registry.policy()?;
        let now = dainet_scheduler::now()?;
        records
            .into_iter()
            .find(|r| {
                dainet_registry::verify(r, &policy, now).is_ok_and(|body| {
                    body.kind == 1 && body.root == input.root && body.proposer == model.proposer
                })
            })
            .context("eligible signed proposal is not available locally")?
    };
    let network = engine
        .network
        .as_ref()
        .context("validation peers unavailable")?;
    // Proposed models need not be advertised as admitted execution inventory.
    // Actual signed offers independently check the exact cached artifacts.
    let providers = network
        .snapshot()
        .peers
        .into_iter()
        .filter(|p| {
            p.connected
                && p.signed_record_fresh
                && !p.banned
                && engine.eligible(&p.peer_id)
                && input.provider.as_ref().is_none_or(|id| id == &p.node_id)
        })
        .filter_map(|p| {
            p.node_id
                .strip_prefix("ed25519:")
                .and_then(|s| hex::decode(s).ok())
        })
        .filter(|key| {
            key.len() == 32
                && key.as_slice() != engine.identity.public_key()
                && *key != model.proposer
                && !state.assignment.reviewers.contains(key)
                && !state.assignment.adjudicators.contains(key)
        })
        .take(4)
        .collect::<Vec<_>>();
    ensure!(
        !providers.is_empty(),
        "no connected distinct validation provider"
    );
    let span = public_quotes::quote_lifetime(state.assignment.maximum_lifetime_blocks);
    let blocks = span
        .checked_sub(state.assignment.challenge_blocks)
        .context("validation lifetime")?
        / 3;
    ensure!(blocks >= 4, "validation assignment lifetime too short");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(35);
    for provider in providers {
        let job = ValidationJob {
            version: 1,
            genesis: state.assignment.genesis.clone(),
            reservation_genesis: hex::decode(&profile.reservation_genesis)?,
            assignment: state.assignment.id()?,
            model: state.assignment.model.clone(),
            payer: engine.identity.public_key().to_vec(),
            provider: provider.clone(),
            request_nonce: rand::random::<[u8; 32]>().to_vec(),
            proposal: wire::proposal_commitment(&proposal)?.to_vec(),
            proposer: model.proposer.clone(),
            adapter: dainet_reference_execution::runtime_root().to_vec(),
        };
        crate::runtime_registry::FundedRequest::validate_validation_model(
            &job,
            &proposal,
            &registry.policy()?,
            &model,
            dainet_scheduler::now()?,
        )?;
        let work = wire::Work {
            version: 1,
            job: Some(job.clone()),
            proposal: proposal.clone(),
        };
        let mut spec = Specification {
            version: 5,
            network: profile.network_id.clone(),
            fingerprint: engine
                .config
                .trusted_profile_fingerprint
                .clone()
                .context("validation pin")?,
            genesis: job.genesis.clone(),
            reservation_genesis: job.reservation_genesis.clone(),
            assignment: job.assignment.clone(),
            payer: job.payer.clone(),
            provider,
            intent: vec![],
            job: job.commitment()?.to_vec(),
            maximum_output_tokens: 0,
            maximum_debit: input.budget,
            sequence: state
                .sequence
                .checked_add(1)
                .context("payer sequence exhausted")?,
            provider_deadline: state
                .height
                .checked_add(blocks)
                .context("validation deadline overflow")?,
            review_deadline: state
                .height
                .checked_add(blocks * 2)
                .context("validation deadline overflow")?,
            final_deadline: state
                .height
                .checked_add(span)
                .context("validation deadline overflow")?,
            transfer: None,
            custody: None,
            validation: Some(work),
            pipeline: None,
        };
        spec.intent = spec.scoped_intent()?;
        match tokio::time::timeout_at(deadline, public_quotes::quote_plan(engine, &state, spec))
            .await
        {
            Ok(Ok(preview)) => return Ok(preview),
            Ok(Err(_)) if tokio::time::Instant::now() < deadline => continue,
            _ => break,
        }
    }
    anyhow::bail!("funded validation role quote unavailable after bounded attempts")
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    plan_hex: String,
    intent: String,
    maximum_debit: u64,
    accept: bool,
}
pub(crate) async fn submit(engine: &Engine, bytes: &[u8]) -> Result<serde_json::Value> {
    use dainet_protocol::public_work;
    ensure!(
        bytes.len() <= 55_000 && !*engine.paused.borrow(),
        "validation approval unavailable"
    );
    let approval: Approval = serde_json::from_slice(bytes)?;
    ensure!(
        approval.accept && approval.plan_hex.len() <= public_work::MAX_PLAN * 2,
        "explicit validation approval required"
    );
    let plan: Plan =
        public_work::canonical(&hex::decode(&approval.plan_hex)?, public_work::MAX_PLAN)?;
    let spec = plan
        .specification
        .as_ref()
        .context("validation specification")?;
    public_quotes::scope(engine, spec)?;
    ensure!(
        spec.version == 5
            && spec.payer == engine.identity.public_key()
            && hex::encode(&spec.intent) == approval.intent
            && spec.maximum_debit == approval.maximum_debit,
        "validation approval changed"
    );
    let work = spec.validation.as_ref().context("validation work")?;
    let job = work.validate()?;
    let old = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?
        .public_request(&spec.intent)
        .ok();
    if let Some(old) = old {
        ensure!(
            old.plan == plan.encode_to_vec() && old.execution == work.encode_to_vec(),
            "validation confirmation changed"
        );
        return crate::public_requester::status(engine, &spec.intent);
    }
    let state = finality::settlement_state(&engine.config)?
        .context("fresh validation finality unavailable")?
        .select_current(&spec.assignment)?;
    let model = dainet_store::manifest::verify(
        &engine
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?
            .manifest(&format!("blake3:{}", hex::encode(&job.model)))?,
    )?;
    crate::runtime_registry::FundedRequest::validate_validation_model(
        job,
        &work.proposal,
        &state
            .registry
            .as_ref()
            .context("validation registry")?
            .policy()?,
        &model,
        dainet_scheduler::now()?,
    )?;
    let funding = public_work::funding(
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
    jobs.approve_public_request(
        &spec.intent,
        &plan.encode_to_vec(),
        &work.encode_to_vec(),
        &funding.encode_to_vec(),
    )?;
    Ok(
        serde_json::json!({"version":1,"status":"APPROVED","work_class":"validation","intent":hex::encode(&spec.intent),"maximum_debit":spec.maximum_debit,"finality":false}),
    )
}
