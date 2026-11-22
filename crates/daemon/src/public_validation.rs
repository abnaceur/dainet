//! Typed paid validation of an eligible proposal. Model admission is separate.
mod quotes;
mod runtime;
use crate::{finality, public_quotes, runtime_client::Engine};
use anyhow::{ensure, Context, Result};
use dainet_protocol::{
    settlement::{Artifact, ProviderCompletion},
    validation as wire,
};
use dainet_settlement::{
    reference_funding::{
        decision_vote_signing_bytes, scoped_work_id, validate_decision_fragment_for_rules,
        Assignment, Decision, DecisionCertificate, DecisionVote, Reservation,
    },
    validation_work::ValidationJob,
};
use dainet_store::rpc::{Request, Response};
use prost::Message;
pub(crate) use quotes::{prepare, submit};
use std::time::Duration;

pub(crate) fn owner_policy(engine: &Engine) -> Result<()> {
    ensure!(
        engine.config.mode != "private"
            && engine.config.sharing
            && engine.config.resources.enabled
            && !*engine.paused.borrow()
            && engine
                .config
                .registry
                .as_ref()
                .is_some_and(|p| p.allow_validation)
            && engine.config.public_validation_pricing.is_some()
            && engine.config.resources.ram_bytes >= 2 * 1024 * 1024 * 1024,
        "paid validation is not enabled by owner or lacks resources"
    );
    Ok(())
}
fn context(engine: &Engine) -> Result<(&str, &str)> {
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("validation profile")?;
    ensure!(
        engine.config.mode != "private" && profile.reference_rules()? == 8,
        "validation requires public rules 8"
    );
    Ok((
        &profile.network_id,
        engine
            .config
            .trusted_profile_fingerprint
            .as_deref()
            .context("validation profile pin")?,
    ))
}
pub(crate) fn validate_pending(
    height: u64,
    assignment: &Assignment,
    reservation: &Reservation,
    intent: &[u8],
    job: &ValidationJob,
) -> Result<()> {
    job.validate_funding(assignment, reservation)?;
    let funding = reservation.funding.as_ref().context("validation funding")?;
    ensure!(
        funding.intent == intent
            && height < funding.provider_deadline
            && reservation.remaining > 0
            && !reservation.cancelled
            && reservation.result.is_empty()
            && reservation.result_conflict.is_empty(),
        "validation provider work is not pending"
    );
    Ok(())
}
fn pending(
    engine: &Engine,
    intent: &[u8],
    job: &ValidationJob,
) -> Result<finality::SettlementState> {
    let state = finality::settlement_state(&engine.config)?
        .context("fresh validation finality unavailable")?;
    let reservation = state
        .reservations
        .iter()
        .find(|r| r.funding.as_ref().is_some_and(|f| f.intent == intent))
        .context("validation reservation unavailable")?;
    let funding = reservation.funding.as_ref().context("validation funding")?;
    validate_pending(
        state.height,
        state.assignment_for(funding)?,
        reservation,
        intent,
        job,
    )?;
    Ok(state)
}
fn current_funding_policy(engine: &Engine, intent: &[u8]) -> Result<Vec<u8>> {
    let state = finality::settlement_state(&engine.config)?.context("validation state")?;
    let funding = state
        .reservations
        .iter()
        .filter_map(|r| r.funding.as_ref())
        .find(|f| f.intent == intent)
        .context("validation funding")?;
    Ok(state.assignment_for(funding)?.policy.clone())
}
pub(crate) async fn receive(engine: &Engine, peer: &str, rpc: &Request) -> Result<Response> {
    owner_policy(engine)?;
    let (network, fingerprint) = context(engine)?;
    ensure!(
        rpc.operation == wire::OPERATION
            && rpc.offset == 0
            && rpc.path.is_empty()
            && rpc.peer.is_empty(),
        "validation dispatch shape"
    );
    let at = dainet_scheduler::now()?;
    let signed = dainet_protocol::verify(&rpc.data, wire::KIND, at)?;
    let body = signed.body();
    ensure!(
        body.issued_at <= at.saturating_add(5)
            && body.expires_at - body.issued_at <= 60
            && dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&body.issuer)))?
                .to_string()
                == peer,
        "validation dispatch peer or expiry"
    );
    let dispatch = wire::Dispatch::parse(&body.payload, network, fingerprint)?;
    let work = dispatch.work.as_ref().context("validation dispatch work")?;
    let job = work.validate()?;
    ensure!(
        job.payer == body.issuer
            && job.provider == engine.identity.public_key()
            && rpc.id == hex::encode(&dispatch.intent),
        "validation dispatch participants"
    );
    if pending(engine, &dispatch.intent, job).is_err() {
        finality::admit_reservation(
            &engine.config,
            engine.network.as_ref(),
            engine.identity.public_key(),
            finality::ReservationAdmission::Validation {
                job: job.clone(),
                intent: dispatch.intent.clone(),
                expires_at: body.expires_at,
            },
        )
        .await?;
    }
    dainet_protocol::verify(&rpc.data, wire::KIND, dainet_scheduler::now()?)?;
    owner_policy(engine)?;
    let state = pending(engine, &dispatch.intent, job)?;
    let funding = state
        .reservations
        .iter()
        .filter_map(|r| r.funding.as_ref())
        .find(|f| f.intent == dispatch.intent)
        .context("validation funding")?;
    public_quotes::require_offer(engine, funding, 1)?;
    finality::watch_reservation(
        &engine.config,
        &engine.identity.public_key(),
        &job.payer,
        &dispatch.intent,
    )?;
    let state = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .enqueue_dispatch(&job.payer, &dispatch.intent, &body.payload, at)?;
    Ok(Response {
        data: state.into_bytes(),
        ..Default::default()
    })
}
pub(crate) async fn dispatch(engine: &Engine, intent: &[u8], work: &wire::Work) -> Result<()> {
    let (network, fingerprint) = context(engine)?;
    let job = work.validate()?;
    ensure!(
        !*engine.paused.borrow() && job.payer == engine.identity.public_key(),
        "validation dispatch requires local unpaused payer"
    );
    finality::watch_reservation(
        &engine.config,
        &engine.identity.public_key(),
        &job.payer,
        intent,
    )?;
    finality::refresh(
        &engine.config,
        engine.network.as_ref(),
        engine.identity.public_key(),
    )
    .await?;
    pending(engine, intent, job)?;
    let value = wire::Dispatch {
        version: 5,
        network: network.into(),
        fingerprint: fingerprint.into(),
        intent: intent.to_vec(),
        work: Some(work.clone()),
    };
    wire::Dispatch::parse(&value.encode_to_vec(), network, fingerprint)?;
    let signed = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .sign(
            &engine.identity,
            wire::KIND,
            dainet_scheduler::now()?
                .checked_add(60)
                .context("dispatch expiry")?,
            &value,
        )?;
    let response = engine
        .network
        .as_ref()
        .context("validation network")?
        .transfer(Request {
            operation: wire::OPERATION,
            id: hex::encode(intent),
            data: signed,
            peer: dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&job.provider)))?
                .to_string(),
            ..Default::default()
        })
        .await?;
    ensure!(
        response.error.is_empty(),
        "validation dispatch unavailable; retry after synchronization"
    );
    Ok(())
}
fn artifact(engine: &Engine, evidence: &wire::Evidence) -> Result<Artifact> {
    let (network, fingerprint) = context(engine)?;
    let value = Artifact {
        version: 1,
        kind: 2,
        network_id: network.into(),
        profile_fingerprint: fingerprint.into(),
        intent: evidence.intent.clone(),
        payer: evidence
            .job
            .as_ref()
            .context("validation evidence job")?
            .payer
            .clone(),
        payload: evidence.encode_to_vec(),
    };
    ensure!(value.encoded_len() <= 49152, "validation artifact limit");
    Ok(value)
}
pub(crate) async fn execute(engine: &Engine, bytes: &[u8]) -> Result<()> {
    owner_policy(engine)?;
    let (network, fingerprint) = context(engine)?;
    let dispatch = wire::Dispatch::parse(bytes, network, fingerprint)?;
    let work = dispatch.work.context("validation work")?;
    let job = work.validate()?;
    ensure!(
        job.provider == engine.identity.public_key(),
        "validation provider mismatch"
    );
    // One permit remains held through preparation and isolated execution.
    let permit = engine.wait_content_capacity().await?;
    owner_policy(engine)?;
    let state = pending(engine, &dispatch.intent, job)?;
    let funding = state
        .reservations
        .iter()
        .filter_map(|r| r.funding.as_ref())
        .find(|f| f.intent == dispatch.intent)
        .context("validation funding")?;
    public_quotes::require_offer(engine, funding, 1)?;
    let start = finality::validation::Prepared::wait(engine, &dispatch.intent, &work)
        .await?
        .start(engine)?;
    let _ = finality::transfer::retry_start(engine, &dispatch.intent, &start).await;
    let work_id = scoped_work_id(&dispatch.intent, 1, &job.provider)?;
    let mut nonce = None;
    for attempt in 0..30 {
        owner_policy(engine)?;
        if attempt == 10 || attempt == 20 {
            let _ = finality::transfer::retry_start(engine, &dispatch.intent, &start).await;
        }
        if finality::refresh(
            &engine.config,
            engine.network.as_ref(),
            engine.identity.public_key(),
        )
        .await
        .is_ok()
        {
            let state = pending(engine, &dispatch.intent, job)?;
            nonce = state
                .reservations
                .iter()
                .find(|r| {
                    r.funding
                        .as_ref()
                        .is_some_and(|f| f.intent == dispatch.intent)
                })
                .and_then(|r| r.starts.iter().find(|s| s.work_id == work_id))
                .map(|s| s.nonce.clone());
            if nonce.is_some() {
                break;
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let nonce = nonce.context("validation start not finalized")?;
    finality::validation::Prepared::wait(engine, &dispatch.intent, &work)
        .await?
        .admit(engine, 1, nonce.as_slice().try_into()?)?;
    let completed = runtime::run(engine, &work, &dispatch.intent, 1, &nonce, permit).await?;
    let evidence = wire::Evidence::from_events(wire::Evidence {
        version: 5,
        job: Some(job.clone()),
        intent: dispatch.intent,
        work_id,
        start_nonce: nonce,
        proposal: work.proposal.clone(),
        events: completed.events,
        result: vec![],
        passed: false,
    })?;
    ensure!(
        evidence.result == completed.result.commitment(),
        "validation captured result mismatch"
    );
    let artifact = artifact(engine, &evidence)?;
    // Preserve the completed stream before further proof/network operations.
    engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .save_provider_evidence(
            &evidence.intent,
            &artifact.encode_to_vec(),
            dainet_scheduler::now()?,
        )?;
    complete(engine, &artifact, &evidence).await
}
async fn complete(engine: &Engine, artifact: &Artifact, evidence: &wire::Evidence) -> Result<()> {
    let work = wire::Work {
        version: 1,
        job: evidence.job.clone(),
        proposal: evidence.proposal.clone(),
    };
    let transaction = finality::validation::Prepared::completion(engine, &evidence.intent, &work)
        .await?
        .result(engine, evidence)?;
    crate::settlement_worker::complete_provider(
        engine,
        &ProviderCompletion {
            result_transaction: transaction,
            evidence_artifact: artifact.encode_to_vec(),
        }
        .encode_to_vec(),
    )
    .await?;
    Ok(())
}
/// Drain only an immutable completed transcript and an existing exact admission.
/// No runtime call or dispatch reset exists on this recovery path.
pub(crate) async fn recover(engine: &Engine, artifact: &Artifact) -> Result<()> {
    let evidence = wire::Evidence::parse(&artifact.payload)?;
    ensure!(
        artifact.kind == 2
            && artifact.intent == evidence.intent
            && artifact.payer
                == evidence
                    .job
                    .as_ref()
                    .context("validation evidence job")?
                    .payer
            && evidence
                .job
                .as_ref()
                .is_some_and(|j| j.provider == engine.identity.public_key()),
        "validation recovery scope"
    );
    complete(engine, artifact, &evidence).await
}

pub(crate) async fn decision(
    engine: &Engine,
    assignment: &Assignment,
    reservation: &Reservation,
    evidence: &wire::Evidence,
    role: u32,
    nonce: [u8; 32],
) -> Result<DecisionCertificate> {
    owner_policy(engine)?;
    ensure!(matches!(role, 2 | 3), "validation decision role");
    evidence.verify_funding(assignment, reservation)?;
    let funding = reservation.funding.as_ref().context("validation funding")?;
    ensure!(
        reservation.result == evidence.commitment()? && reservation.result_conflict.is_empty(),
        "validation evidence not finalized"
    );
    let work = wire::Work {
        version: 1,
        job: evidence.job.clone(),
        proposal: evidence.proposal.clone(),
    };
    let permit = engine.wait_content_capacity().await?;
    finality::validation::Prepared::wait(engine, &funding.intent, &work)
        .await?
        .admit(engine, role, nonce)?;
    let actual = runtime::run(engine, &work, &funding.intent, role, &nonce, permit).await?;
    let accepted = actual.result.matches(&evidence.inspect()?);
    let key = engine.identity.public_key();
    let work_id = scoped_work_id(&funding.intent, role, &key)?;
    let decision = Decision {
        version: 1,
        phase: role - 1,
        genesis: funding.reservation_genesis.clone(),
        intent: funding.intent.clone(),
        assignment: assignment.id()?,
        assignment_epoch: assignment.epoch,
        job: funding.job.clone(),
        suite: assignment.suite.clone(),
        provider_work_id: evidence.work_id.clone(),
        provider_start_nonce: evidence.start_nonce.clone(),
        provider_result: evidence.commitment()?.to_vec(),
        expected_result: evidence.expected_commitment(&actual.result)?.to_vec(),
        accepted,
        provider_units: u64::from(accepted),
        challenge: if role == 3 {
            reservation.challenge.clone()
        } else {
            vec![]
        },
    };
    let vote = DecisionVote {
        key: key.to_vec(),
        work_id: work_id.clone(),
        start_nonce: nonce.to_vec(),
        signature: engine
            .identity
            .sign(&decision_vote_signing_bytes(&decision, &work_id, &nonce))
            .to_vec(),
    };
    let certificate = DecisionCertificate {
        decision: Some(decision),
        votes: vec![vote],
    };
    let state =
        finality::settlement_state(&engine.config)?.context("fresh validation decision state")?;
    let current = state
        .reservations
        .iter()
        .find(|r| {
            r.funding
                .as_ref()
                .is_some_and(|f| f.intent == funding.intent)
        })
        .context("validation decision reservation")?;
    validate_decision_fragment_for_rules(
        8,
        state.assignment_for(funding)?,
        current,
        role - 1,
        state.height,
        &certificate,
    )?;
    Ok(certificate)
}
