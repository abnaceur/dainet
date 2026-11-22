//! Direct dispatch of a reference job whose maximum debit is already finalized.
use crate::{finality, runtime_client::Engine, settlement_worker};
use anyhow::{ensure, Context, Result};
use dainet_finality_verifier::work::{ReferenceJob, WorkPolicy};
use dainet_protocol::settlement::{ProviderDispatch, ProviderExecution};
use dainet_store::rpc::{Request, Response};
use prost::Message;
use std::time::Duration;

pub const OPERATION: u32 = 67;
const KIND: u32 = 20;

fn context(engine: &Engine) -> Result<(&str, &str)> {
    ensure!(
        engine.config.mode != "private",
        "public dispatch unavailable"
    );
    Ok((
        &engine
            .config
            .network_profile
            .as_ref()
            .context("network profile")?
            .network_id,
        engine
            .config
            .trusted_profile_fingerprint
            .as_deref()
            .context("profile fingerprint")?,
    ))
}

fn funded_provider(engine: &Engine, request: &ProviderExecution) -> Result<Vec<u8>> {
    let state = finality::settlement_state(&engine.config)?
        .context("fresh finalized hold unavailable; retry after synchronization")?;
    let reservation = state
        .reservations
        .iter()
        .find(|r| {
            r.funding
                .as_ref()
                .is_some_and(|f| f.payer == request.payer && f.intent == request.intent)
        })
        .context("finalized hold unavailable; retry after synchronization")?;
    let funding = reservation.funding.as_ref().context("funding")?;
    if funding.provider == engine.identity.public_key() {
        crate::public_quotes::require_offer(engine, funding, 1)?;
    }
    validate_funded_request(
        state.height,
        state.assignment_for(funding)?,
        reservation,
        request,
        engine
            .config
            .network_profile
            .as_ref()
            .context("profile")?
            .maximum_header_age_seconds,
    )
}

pub(crate) fn validate_funded_request(
    height: u64,
    assignment: &dainet_settlement::reference_funding::Assignment,
    reservation: &dainet_settlement::reference_funding::Reservation,
    request: &ProviderExecution,
    maximum_header_age_seconds: u64,
) -> Result<Vec<u8>> {
    let funding = reservation.funding.as_ref().context("funding")?;
    ensure!(
        funding.assignment == assignment.id()?
            && funding.genesis == assignment.genesis
            && funding.payer == request.payer
            && funding.intent == request.intent
            && !reservation.cancelled
            && reservation.remaining > 0
            && height < funding.provider_deadline
            && reservation.result.is_empty()
            && reservation.result_conflict.is_empty(),
        "funded job is not pending"
    );
    let policy = WorkPolicy {
        application_genesis: assignment.genesis.clone(),
        provider: funding.provider.clone(),
        policy: assignment.policy.clone(),
        suite: assignment.suite.clone(),
        model: assignment.model.clone(),
        runtime: assignment.runtime.clone(),
        maximum_header_age_seconds,
        minimum_claim_lead_blocks: 2,
    };
    let job = ReferenceJob::new(
        &policy,
        request.prompt.clone(),
        request.maximum_output_tokens,
    )?;
    ensure!(
        funding.job == job.commitment(),
        "dispatch prompt does not match funded job"
    );
    Ok(funding.provider.clone())
}

pub async fn receive(engine: &Engine, peer: &str, rpc: &Request) -> Result<Response> {
    let (network, fingerprint) = context(engine)?;
    ensure!(
        engine.config.sharing
            && !*engine.paused.borrow()
            && rpc.operation == OPERATION
            && rpc.offset == 0
            && rpc.path.is_empty()
            && rpc.peer.is_empty(),
        "dispatch disabled or invalid"
    );
    let at = dainet_scheduler::now()?;
    let signed = dainet_protocol::verify(&rpc.data, KIND, at)?;
    let body = signed.body();
    ensure!(
        body.issued_at <= at.saturating_add(5)
            && body.expires_at - body.issued_at <= 60
            && dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&body.issuer)))?
                .to_string()
                == peer,
        "dispatch peer or expiry mismatch"
    );
    let dispatch =
        dainet_protocol::settlement::validate_dispatch(&body.payload, network, fingerprint)?;
    let request = dispatch.execution.as_ref().context("execution")?;
    ensure!(
        request.payer == body.issuer
            && rpc.id == hex::encode(&request.intent)
            && body.issuer != engine.identity.public_key(),
        "dispatch payer or intent mismatch"
    );
    if funded_provider(engine, request).is_err() {
        finality::admit_reservation(
            &engine.config,
            engine.network.as_ref(),
            engine.identity.public_key(),
            finality::ReservationAdmission::Dispatch {
                execution: request.clone(),
                expires_at: body.expires_at,
            },
        )
        .await?;
    }
    dainet_protocol::verify(&rpc.data, KIND, dainet_scheduler::now()?)?;
    ensure!(
        engine.config.sharing && !*engine.paused.borrow(),
        "dispatch disabled or paused"
    );
    ensure!(
        funded_provider(engine, request)? == engine.identity.public_key(),
        "not the funded provider"
    );
    finality::watch_reservation(
        &engine.config,
        &engine.identity.public_key(),
        &request.payer,
        &request.intent,
    )?;
    let state = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job journal lock"))?
        .enqueue_dispatch(&request.payer, &request.intent, &body.payload, at)?;
    Ok(Response {
        data: serde_json::to_vec(&serde_json::json!({
            "version":1,"intent":hex::encode(&request.intent),"state":state,"finality":false
        }))?,
        ..Default::default()
    })
}

pub async fn send(engine: &Engine, bytes: &[u8]) -> Result<Response> {
    let (network, fingerprint) = context(engine)?;
    ensure!(
        bytes.len() <= 8192 && !*engine.paused.borrow(),
        "dispatch disabled or oversized"
    );
    let request = ProviderExecution::decode(bytes)?;
    let dispatch = ProviderDispatch {
        version: 1,
        network_id: network.into(),
        profile_fingerprint: fingerprint.into(),
        execution: Some(request.clone()),
    };
    let payload = dispatch.encode_to_vec();
    dainet_protocol::settlement::validate_dispatch(&payload, network, fingerprint)?;
    ensure!(
        request.encode_to_vec() == bytes && request.payer == engine.identity.public_key(),
        "dispatch requires the local payer"
    );
    let handle = engine.network.as_ref().context("peer network disabled")?;
    finality::watch_reservation(
        &engine.config,
        &engine.identity.public_key(),
        &request.payer,
        &request.intent,
    )?;
    finality::refresh(&engine.config, Some(handle), engine.identity.public_key()).await?;
    let provider = funded_provider(engine, &request)?;
    ensure!(
        provider != engine.identity.public_key(),
        "self dispatch is not a remote contribution"
    );
    let peer = dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(provider)))?.to_string();
    let expires = dainet_scheduler::now()?
        .checked_add(60)
        .context("dispatch expiry")?;
    let signed = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job journal lock"))?
        .sign(&engine.identity, KIND, expires, &dispatch)?;
    let response = handle
        .transfer(Request {
            operation: OPERATION,
            id: hex::encode(request.intent),
            data: signed,
            peer,
            ..Default::default()
        })
        .await?;
    ensure!(
        response.error.is_empty(),
        "provider rejected dispatch; retry after synchronization"
    );
    Ok(response)
}

pub fn start(engine: Engine) -> Option<tokio::task::JoinHandle<()>> {
    if engine.config.mode == "private" {
        return None;
    }
    Some(tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        loop {
            tick.tick().await;
            if !engine.config.sharing || *engine.paused.borrow() {
                continue;
            }
            let next = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job journal lock"))
                .and_then(|mut jobs| jobs.claim_dispatch());
            let (intent, bytes) = match next {
                Ok(Some(next)) => next,
                Ok(None) => continue,
                Err(error) => {
                    eprintln!(
                        "{}",
                        serde_json::json!({"event":"dispatch_journal_error","error":error.to_string()})
                    );
                    continue;
                }
            };
            let result = async {
                let (network, fingerprint) = context(&engine)?;
                if dainet_protocol::pipeline::Dispatch::parse(&bytes, network, fingerprint).is_ok()
                {
                    return crate::public_pipeline::execute(&engine, &bytes).await;
                }
                if dainet_protocol::validation::Dispatch::parse(&bytes, network, fingerprint)
                    .is_ok()
                {
                    return crate::public_validation::execute(&engine, &bytes).await;
                }
                if dainet_protocol::custody::validate(&bytes, network, fingerprint).is_ok() {
                    return crate::public_custody::execute(&engine, &bytes).await;
                }
                if dainet_protocol::transfer::is_transfer_dispatch(&bytes)? {
                    return crate::public_transfer::execute(&engine, &bytes)
                        .await
                        .map(|_| ());
                }
                let dispatch =
                    dainet_protocol::settlement::validate_dispatch(&bytes, network, fingerprint)?;
                let request = dispatch.execution.context("execution")?;
                ensure!(
                    funded_provider(&engine, &request)? == engine.identity.public_key(),
                    "provider changed"
                );
                settlement_worker::execute_provider(&engine, &request.encode_to_vec())
                    .await
                    .map(|_| ())
            };
            let submitted = match tokio::time::timeout(
                Duration::from_secs(
                    u64::from(engine.config.resources.max_seconds)
                        .saturating_add(90)
                        .min(900),
                ),
                result,
            )
            .await
            {
                Ok(Ok(_)) => true,
                outcome => {
                    eprintln!(
                        "{}",
                        serde_json::json!({"event":"dispatch_failed","intent":hex::encode(&intent),"reason":match outcome {Ok(Err(error))=>error.to_string(),_=>"dispatch deadline".into()}})
                    );
                    false
                }
            };
            if let Err(error) = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job journal lock"))
                .and_then(|mut jobs| jobs.finish_dispatch(&intent, submitted))
            {
                eprintln!(
                    "{}",
                    serde_json::json!({"event":"dispatch_journal_error","error":error.to_string()})
                );
            }
        }
    }))
}
