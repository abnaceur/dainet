use crate::{finality, runtime_client::Engine};
use anyhow::{ensure, Context, Result};
use dainet_finality_verifier::work::WorkPolicy;
#[cfg(test)]
use dainet_protocol::settlement::EvidenceReference;
use dainet_protocol::settlement::{
    provider_evidence, Artifact, ProviderCompletion, ProviderEvidence,
};
use dainet_settlement::reference_funding::{
    aggregate_decision_fragments_for_rules, operation, validate_decision_fragment_for_rules,
    DecisionCertificate, Funding, Operation, Reservation,
};
use prost::Message;
use rand::RngCore;
use std::collections::{BTreeMap, HashMap, HashSet};

fn sender_authorized(
    kind: u32,
    local: &[u8],
    funding: &dainet_settlement::reference_funding::Funding,
    assignment: &dainet_settlement::reference_funding::Assignment,
) -> bool {
    match kind {
        1 | 2 => funding.provider == local,
        3 | 4 => assignment.reviewers.iter().any(|key| key == local),
        5 => {
            funding.payer == local
                || funding.provider == local
                || assignment.reviewers.iter().any(|key| key == local)
        }
        6 | 7 => assignment.adjudicators.iter().any(|key| key == local),
        _ => false,
    }
}

fn recipient_authorized(
    kind: u32,
    peer: &str,
    funding: &dainet_settlement::reference_funding::Funding,
    assignment: &dainet_settlement::reference_funding::Assignment,
    reservation: &Reservation,
) -> bool {
    let matches = |key: &[u8]| {
        dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(key)))
            .is_ok_and(|candidate| candidate.to_string() == peer)
    };
    if kind == 2 {
        return matches(&funding.payer)
            || matches(&funding.provider)
            || (assignment.reviewers.iter().any(|key| matches(key))
                && !reservation.result.is_empty()
                && reservation.review.is_none()
                && reservation.challenge.is_empty())
            || (assignment.adjudicators.iter().any(|key| matches(key))
                && !reservation.challenge.is_empty()
                && reservation.adjudication.is_none()
                && reservation.adjudication_conflict.is_empty());
    }
    [&funding.payer, &funding.provider]
        .into_iter()
        .chain(assignment.reviewers.iter())
        .chain(assignment.adjudicators.iter())
        .any(|key| matches(key))
}

pub fn authorize_inbound(engine: &Engine, artifact: &Artifact, issuer: &[u8]) -> Result<()> {
    let state = finality::settlement_state(&engine.config)?
        .context("fresh settlement state unavailable")?;
    // A late result may arrive after its watch was retired. Historical state
    // permits only delivery to its payer, never another funded role or action.
    let closed = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .closed_public_reservation(&artifact.intent)?;
    if let Some((_, bytes)) = closed {
        let reservation: Reservation = canonical(&bytes)?;
        let funding = reservation.funding.as_ref().context("closed funding")?;
        let assignment = finality::historical_assignment(&engine.config, &state, funding)?;
        ensure!(
            artifact.kind == 2
                && artifact.payer == engine.identity.public_key()
                && funding.payer == artifact.payer
                && funding.intent == artifact.intent
                && funding.provider == issuer
                && funding.assignment == assignment.id()?,
            "closed reservation permits only its payer's exact result"
        );
        let request = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .public_request(&artifact.intent)?;
        let expected: Funding = canonical(&request.funding)?;
        ensure!(&expected == funding, "closed funding differs from approval");
        match provider_evidence(&artifact.payload)? {
            ProviderEvidence::Pipeline(evidence) => {
                let job = dainet_settlement::pipeline_work::StageJob::decode_canonical(
                    &request.execution,
                )?;
                ensure!(
                    evidence.job.as_ref() == Some(&job),
                    "closed pipeline differs from approval"
                );
                evidence.verify_funding(&assignment, &reservation)?;
                ensure!(
                    reservation.result == evidence.commitment()?,
                    "closed pipeline result mismatch"
                );
            }
            ProviderEvidence::Validation(evidence) => {
                let work = dainet_protocol::validation::Work::parse(&request.execution)?;
                ensure!(
                    evidence.job == work.job && evidence.proposal == work.proposal,
                    "closed validation differs from approval"
                );
                evidence.verify_funding(&assignment, &reservation)?;
                ensure!(
                    reservation.result == evidence.commitment()?,
                    "closed validation result mismatch"
                );
            }
            ProviderEvidence::Inference(evidence) => {
                let execution = canonical(&request.execution)?;
                crate::public_requester::result_text(
                    &work_policy(engine, &assignment, funding)?,
                    &reservation,
                    &execution,
                    &evidence,
                )?;
            }
            ProviderEvidence::Custody(evidence) => {
                let job = dainet_settlement::custody_work::CustodyJob::decode_canonical(
                    &request.execution,
                )?;
                ensure!(
                    evidence.job.as_ref() == Some(&job),
                    "closed custody differs from approval"
                );
                evidence.verify_funding(&assignment, &reservation)?;
            }
            ProviderEvidence::Transfer(evidence) => {
                let job = dainet_settlement::service_work::TransferJob::decode_canonical(
                    &request.execution,
                )?;
                ensure!(
                    evidence.job.as_ref() == Some(&job),
                    "closed transfer differs from approval"
                );
                evidence.verify(&assignment, &reservation)?;
            }
        }
        return Ok(());
    }
    let reservation = state
        .reservations
        .iter()
        .find(|r| {
            r.funding
                .as_ref()
                .is_some_and(|f| f.payer == artifact.payer && f.intent == artifact.intent)
        })
        .context("artifact finalized hold unavailable")?;
    validate_inbound_state(
        reservation,
        state.assignment_for(reservation.funding.as_ref().context("artifact funding")?)?,
        &engine.identity.peer_id()?,
        artifact,
        issuer,
    )
}

pub(crate) fn validate_inbound_state(
    reservation: &Reservation,
    assignment: &dainet_settlement::reference_funding::Assignment,
    local_peer: &str,
    artifact: &Artifact,
    issuer: &[u8],
) -> Result<()> {
    let funding = reservation.funding.as_ref().context("artifact funding")?;
    ensure!(
        funding.assignment == assignment.id()?
            && funding.genesis == assignment.genesis
            && funding.payer == artifact.payer
            && funding.intent == artifact.intent
            && sender_authorized(artifact.kind, issuer, funding, assignment)
            && recipient_authorized(artifact.kind, local_peer, funding, assignment, reservation),
        "artifact sender or recipient is not an authorized funded participant"
    );
    Ok(())
}

pub async fn send_artifact(
    engine: &Engine,
    operation: u32,
    peer: &str,
    bytes: &[u8],
) -> Result<dainet_store::rpc::Response> {
    ensure!(
        engine.config.mode != "private",
        "public settlement unavailable"
    );
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("public network profile required"))?;
    let fingerprint = engine
        .config
        .trusted_profile_fingerprint
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("trusted profile fingerprint required"))?;
    let envelope_kind = dainet_protocol::settlement::envelope_kind(operation)?;
    let expected_kind = envelope_kind - dainet_protocol::settlement::FIRST_ENVELOPE_KIND + 1;
    let artifact = dainet_protocol::settlement::validate(
        bytes,
        expected_kind,
        &profile.network_id,
        fingerprint,
    )?;
    let local = engine.identity.public_key();
    dainet_protocol::settlement::validate_payload(&artifact, &local)?;

    // Restrict delivery to participants in the fresh finalized parent. This
    // avoids turning the daemon into a generic signing oracle and prevents
    // disclosure of future evidence payloads to unrelated peers.
    let state = finality::settlement_state(&engine.config)?
        .ok_or_else(|| anyhow::anyhow!("fresh settlement state unavailable"))?;
    let reservation = state
        .reservations
        .iter()
        .find(|reservation| {
            reservation.funding.as_ref().is_some_and(|funding| {
                funding.payer == artifact.payer && funding.intent == artifact.intent
            })
        })
        .ok_or_else(|| anyhow::anyhow!("artifact reservation unavailable"))?;
    let funding = reservation
        .funding
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("artifact funding unavailable"))?;
    ensure!(
        sender_authorized(
            artifact.kind,
            &local,
            funding,
            state.assignment_for(funding)?
        ),
        "local identity is not authorized for artifact kind"
    );
    ensure!(
        recipient_authorized(
            artifact.kind,
            peer,
            funding,
            state.assignment_for(funding)?,
            reservation
        ),
        "settlement recipient is not a funded participant"
    );

    let at = dainet_scheduler::now()?;
    let envelope = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .sign_settlement(&engine.identity, operation, at, &artifact)?;
    let expected = dainet_protocol::verify(&envelope, envelope_kind, at)?.id();
    let response = engine
        .network
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("network disabled"))?
        .transfer(dainet_store::rpc::Request {
            operation,
            id: hex::encode(&artifact.intent),
            data: envelope,
            peer: peer.to_owned(),
            ..Default::default()
        })
        .await?;
    ensure!(response.error.is_empty(), "settlement delivery rejected");
    ensure!(
        response.data == expected,
        "settlement delivery acknowledgment mismatch"
    );
    Ok(response)
}

fn canonical<M: Message + Default>(bytes: &[u8]) -> Result<M> {
    let value = M::decode(bytes)?;
    ensure!(
        value.encode_to_vec() == bytes,
        "noncanonical settlement inbox item"
    );
    Ok(value)
}

/// Validate and durably stage the exact provider evidence before submitting its
/// matching signed result. Publication itself is performed by the worker only
/// after fresh finalized state contains that result commitment.
pub async fn complete_provider(
    engine: &Engine,
    bytes: &[u8],
) -> Result<dainet_api::consensus::CommitReceipt> {
    ensure!(
        engine.config.mode != "private" && bytes.len() <= 60_000,
        "public provider completion unavailable"
    );
    let completion: ProviderCompletion = canonical(bytes)?;
    ensure!(
        !completion.result_transaction.is_empty()
            && completion.result_transaction.len() <= 4096
            && !completion.evidence_artifact.is_empty()
            && completion.evidence_artifact.len() <= 49_152,
        "provider completion bounds"
    );
    let transaction: dainet_public_application::Transaction =
        canonical(&completion.result_transaction)?;
    ensure!(
        transaction.kind == 2,
        "provider completion transaction kind"
    );
    let operation: Operation = canonical(&transaction.payload)?;
    let signed = match operation.action.as_ref() {
        Some(operation::Action::Control(signed)) => signed,
        _ => anyhow::bail!("provider completion requires a signed result control"),
    };
    let command = signed.command.as_ref().context("missing provider result")?;
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("public network profile required")?;
    let fingerprint = engine
        .config
        .trusted_profile_fingerprint
        .as_deref()
        .context("trusted profile fingerprint required")?;
    let evidence_artifact = dainet_protocol::settlement::validate(
        &completion.evidence_artifact,
        2,
        &profile.network_id,
        fingerprint,
    )?;
    let local = engine.identity.public_key();
    dainet_protocol::settlement::validate_payload(&evidence_artifact, &local)?;
    let result_artifact = Artifact {
        version: 1,
        kind: 1,
        network_id: profile.network_id.clone(),
        profile_fingerprint: fingerprint.to_owned(),
        intent: evidence_artifact.intent.clone(),
        payload: signed.encode_to_vec(),
        payer: evidence_artifact.payer.clone(),
    };
    dainet_protocol::settlement::validate_payload(&result_artifact, &local)?;

    let state = finality::settlement_state(&engine.config)?
        .context("fresh settlement state unavailable")?;
    let reservation = state
        .reservations
        .iter()
        .find(|reservation| {
            reservation.funding.as_ref().is_some_and(|funding| {
                funding.payer == evidence_artifact.payer
                    && funding.intent == evidence_artifact.intent
            })
        })
        .context("provider completion reservation unavailable")?;
    let funding = reservation.funding.as_ref().context("missing funding")?;
    ensure!(
        funding.provider == local
            && command.genesis == funding.reservation_genesis
            && command.issuer == local
            && command.intent == funding.intent
            && command.action == 3
            && reservation.result.is_empty()
            && reservation.result_conflict.is_empty(),
        "provider completion scope or state mismatch"
    );
    let terms = funding
        .lines
        .iter()
        .find(|line| line.role == 1)
        .and_then(|line| line.terms.as_ref())
        .context("missing funded provider line")?;
    let start = reservation
        .starts
        .iter()
        .find(|start| start.work_id == terms.work_id)
        .context("provider result lacks finalized start")?;
    let result = verified_result(
        engine,
        state.assignment_for(funding)?,
        reservation,
        &provider_evidence(&evidence_artifact.payload)?,
    )?;
    ensure!(
        command.work_id == terms.work_id
            && command.nonce == start.nonce
            && command.result == result,
        "provider completion result/evidence mismatch"
    );
    engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .stage_provider_completion(&funding.intent, &completion, dainet_scheduler::now()?)?;
    finality::submit_operation(
        &engine.config,
        engine.network.as_ref(),
        &funding.intent,
        operation,
    )
    .await
}

pub async fn execute_provider(
    engine: &Engine,
    bytes: &[u8],
) -> Result<dainet_api::consensus::CommitReceipt> {
    ensure!(
        engine.config.sharing && !*engine.paused.borrow() && bytes.len() <= 8192,
        "provider execution is disabled or paused"
    );
    let request: dainet_protocol::settlement::ProviderExecution = canonical(bytes)?;
    let completion = finality::execute_provider(
        &engine.config,
        engine.network.as_ref(),
        &engine.identity,
        request,
    )
    .await?;
    complete_provider(engine, &completion.encode_to_vec()).await
}

fn verified_result(
    engine: &Engine,
    assignment: &dainet_settlement::reference_funding::Assignment,
    reservation: &Reservation,
    evidence: &ProviderEvidence,
) -> Result<[u8; 32]> {
    let funding = reservation.funding.as_ref().context("missing funding")?;
    match evidence {
        ProviderEvidence::Pipeline(evidence) => {
            evidence.verify_funding(assignment, reservation)?;
            evidence.commitment()
        }
        ProviderEvidence::Validation(evidence) => {
            evidence.verify_funding(assignment, reservation)?;
            evidence.commitment()
        }
        ProviderEvidence::Inference(evidence) => {
            let policy = work_policy(engine, assignment, funding)?;
            let verified = dainet_reference_execution::verify_provider_evidence(&policy, evidence)?;
            ensure!(
                funding.job == verified.job().commitment(),
                "provider evidence job mismatch"
            );
            Ok(verified.result().commitment())
        }
        ProviderEvidence::Custody(evidence) => evidence.verify_funding(assignment, reservation),
        ProviderEvidence::Transfer(evidence) => {
            evidence.validate()?;
            dainet_settlement::service_work::verify_transfer_receipt(
                &evidence.receipt,
                evidence.job.as_ref().context("transfer job")?,
                assignment,
                reservation,
            )
        }
    }
}

fn received_provider_evidence(
    inbox: &[dainet_scheduler::SettlementInboxItem],
    funding: &Funding,
) -> Result<Option<ProviderEvidence>> {
    let mut selected: Option<Vec<u8>> = None;
    for item in inbox.iter().filter(|item| {
        item.operation == 61 && item.intent == funding.intent && item.issuer == funding.provider
    }) {
        let artifact: Artifact = canonical(&item.artifact)?;
        ensure!(
            artifact.kind == 2
                && artifact.payer == funding.payer
                && artifact.intent == funding.intent,
            "provider evidence reservation context"
        );
        if let Some(existing) = &selected {
            ensure!(
                existing == &artifact.payload,
                "conflicting authenticated provider evidence"
            );
        } else {
            selected = Some(artifact.payload);
        }
    }
    selected.map(|bytes| provider_evidence(&bytes)).transpose()
}

fn staged_provider_evidence(engine: &Engine, funding: &Funding) -> Result<Option<Artifact>> {
    let Some(bytes) = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .provider_evidence(&funding.intent)?
    else {
        return Ok(None);
    };
    let artifact: Artifact = canonical(&bytes)?;
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("public network profile required")?;
    let fingerprint = engine
        .config
        .trusted_profile_fingerprint
        .as_deref()
        .context("trusted profile fingerprint required")?;
    dainet_protocol::settlement::validate(&bytes, 2, &profile.network_id, fingerprint)?;
    ensure!(
        artifact.payer == funding.payer && artifact.intent == funding.intent,
        "staged provider evidence context"
    );
    dainet_protocol::settlement::validate_payload(&artifact, &funding.provider)?;
    Ok(Some(artifact))
}

async fn deliver_provider_evidence(
    engine: &Engine,
    state: &finality::SettlementState,
    reservation: &Reservation,
    funding: &Funding,
    artifact: &Artifact,
) -> Result<()> {
    ensure!(
        funding.provider == engine.identity.public_key()
            && !reservation.result.is_empty()
            && reservation.result_conflict.is_empty(),
        "provider evidence is not ready for publication"
    );
    let assignment = finality::historical_assignment(&engine.config, state, funding)?;
    ensure!(
        reservation.result
            == verified_result(
                engine,
                &assignment,
                reservation,
                &provider_evidence(&artifact.payload)?
            )?,
        "staged evidence does not match finalized provider result"
    );
    let bytes = artifact.encode_to_vec();
    let digest: [u8; 32] = blake3::hash(&bytes).into();
    let local = engine.identity.public_key();
    let mut recipients = HashSet::new();
    for key in [&funding.payer, &funding.provider]
        .into_iter()
        .chain(assignment.reviewers.iter())
        .chain(assignment.adjudicators.iter())
        .filter(|key| key.as_slice() != local)
    {
        if let Ok(peer) = dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(key))) {
            let peer = peer.to_string();
            if recipient_authorized(2, &peer, funding, &assignment, reservation) {
                recipients.insert(peer);
            }
        }
    }
    let mut failed = false;
    for peer in recipients {
        let delivered = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .settlement_delivered(61, &funding.intent, &peer, &digest)?;
        if delivered {
            continue;
        }
        if send_artifact(engine, 61, &peer, &bytes).await.is_err() {
            // One unavailable participant must not strand every other delivery.
            failed = true;
            continue;
        }
        engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .save_settlement_delivery(
                61,
                &funding.intent,
                &peer,
                &digest,
                dainet_scheduler::now()?,
            )?;
    }
    ensure!(
        !failed,
        "one or more provider evidence deliveries unavailable"
    );
    Ok(())
}

fn work_policy(
    engine: &Engine,
    assignment: &dainet_settlement::reference_funding::Assignment,
    funding: &Funding,
) -> Result<WorkPolicy> {
    Ok(WorkPolicy {
        application_genesis: assignment.genesis.clone(),
        provider: funding.provider.clone(),
        policy: assignment.policy.clone(),
        suite: assignment.suite.clone(),
        model: assignment.model.clone(),
        runtime: assignment.runtime.clone(),
        maximum_header_age_seconds: engine
            .config
            .network_profile
            .as_ref()
            .context("public network profile required")?
            .maximum_header_age_seconds,
        // This field governs legacy claim admission, not recomputation. Keep it
        // at the strict minimum valid value rather than accepting network input.
        minimum_claim_lead_blocks: 2,
    })
}

async fn local_vote(
    engine: &Engine,
    state: &finality::SettlementState,
    reservation: &Reservation,
    role: u32,
    evidence: Option<&ProviderEvidence>,
) -> Result<Option<(Artifact, DecisionCertificate)>> {
    let funding = reservation.funding.as_ref().context("missing funding")?;
    let local = engine.identity.public_key();
    let terms = funding
        .lines
        .iter()
        .find(|line| {
            line.role == role
                && line
                    .terms
                    .as_ref()
                    .is_some_and(|terms| terms.payee == local)
        })
        .and_then(|line| line.terms.as_ref())
        .context("missing local funded role line")?;
    let start = reservation
        .starts
        .iter()
        .find(|start| start.work_id == terms.work_id)
        .context("local funded role start is not finalized")?;
    let work_id: [u8; 32] = terms.work_id.as_slice().try_into()?;
    let start_nonce: [u8; 32] = start.nonce.as_slice().try_into()?;
    let phase = role - 1;
    if let Some(bytes) = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .settlement_vote(&funding.intent, phase, &work_id, &start_nonce)?
    {
        let artifact: Artifact = canonical(&bytes)?;
        let expected_kind = if phase == 1 { 3 } else { 6 };
        ensure!(
            artifact.kind == expected_kind
                && artifact.intent == funding.intent
                && artifact.payer == funding.payer,
            "durable vote context mismatch"
        );
        dainet_protocol::settlement::validate_payload(&artifact, &local)?;
        let certificate = canonical(&artifact.payload)?;
        return Ok(Some((artifact, certificate)));
    }

    let Some(evidence) = evidence else {
        return Ok(None);
    };
    let assignment = state.assignment_for(funding)?;
    // Reject malformed, cross-service or mismatched receipts before consuming
    // either the worker opportunity or the verifier's durable admission.
    ensure!(
        reservation.result == verified_result(engine, assignment, reservation, evidence)?
            && reservation.result_conflict.is_empty(),
        "provider evidence does not match finalized funded result"
    );
    if matches!(
        evidence,
        ProviderEvidence::Inference(_)
            | ProviderEvidence::Validation(_)
            | ProviderEvidence::Pipeline(_)
    ) && !engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .begin_settlement_vote(
            &funding.intent,
            phase,
            &work_id,
            &start_nonce,
            dainet_scheduler::now()?,
        )?
    {
        return Ok(None);
    }
    let certificate = match evidence {
        ProviderEvidence::Pipeline(evidence) => {
            crate::public_pipeline::decision(
                engine,
                assignment,
                reservation,
                evidence,
                role,
                start_nonce,
            )
            .await?
        }
        ProviderEvidence::Validation(evidence) => {
            crate::public_validation::decision(
                engine,
                assignment,
                reservation,
                evidence,
                role,
                start_nonce,
            )
            .await?
        }
        ProviderEvidence::Custody(evidence) => {
            crate::public_custody::decision(engine, &funding.intent, evidence, role, start_nonce)
                .await?
        }
        ProviderEvidence::Transfer(evidence) => {
            finality::transfer::decision(
                engine,
                funding.intent.as_slice().try_into()?,
                evidence,
                role,
                start_nonce,
            )
            .await?
        }
        ProviderEvidence::Inference(evidence) => {
            let mut attempt = [0_u8; 16];
            rand::rngs::OsRng
                .try_fill_bytes(&mut attempt)
                .map_err(|_| anyhow::anyhow!("OS entropy unavailable"))?;
            ensure!(attempt.iter().any(|byte| *byte != 0), "invalid attempt id");
            dainet_reference_execution::build_decision_fragment(
                dainet_reference_execution::DecisionRequest {
                    config: &engine.config,
                    policy: &work_policy(engine, assignment, funding)?,
                    assignment: state.assignment_for(funding)?,
                    reservation,
                    evidence,
                    signer: &engine.identity,
                    work_id,
                    start_nonce,
                    attempt,
                    phase,
                },
            )
            .await?
        }
    };
    if matches!(
        evidence,
        ProviderEvidence::Transfer(_) | ProviderEvidence::Custody(_)
    ) && !engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .begin_settlement_vote(
            &funding.intent,
            phase,
            &work_id,
            &start_nonce,
            dainet_scheduler::now()?,
        )?
    {
        return Ok(None);
    }
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("public network profile required")?;
    let artifact = Artifact {
        version: 1,
        kind: if phase == 1 { 3 } else { 6 },
        network_id: profile.network_id.clone(),
        profile_fingerprint: engine
            .config
            .trusted_profile_fingerprint
            .clone()
            .context("trusted profile fingerprint required")?,
        intent: funding.intent.clone(),
        payload: certificate.encode_to_vec(),
        payer: funding.payer.clone(),
    };
    dainet_protocol::settlement::validate_payload(&artifact, &local)?;
    engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .save_settlement_vote(
            &funding.intent,
            phase,
            &work_id,
            &start_nonce,
            &artifact.encode_to_vec(),
            dainet_scheduler::now()?,
        )?;
    Ok(Some((artifact, certificate)))
}

async fn deliver_vote(
    engine: &Engine,
    state: &finality::SettlementState,
    funding: &Funding,
    phase: u32,
    artifact: &Artifact,
) {
    let Ok(assignment) = state.assignment_for(funding) else {
        return;
    };
    let local = engine.identity.public_key();
    let operation = if phase == 1 { 62 } else { 65 };
    let digest = blake3::hash(&artifact.encode_to_vec()).into();
    let committee = if phase == 1 {
        &assignment.reviewers
    } else {
        &assignment.adjudicators
    };
    let mut recipients = HashSet::new();
    for key in [&funding.payer, &funding.provider]
        .into_iter()
        .chain(committee.iter())
        .filter(|key| key.as_slice() != local)
    {
        if let Ok(peer) = dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(key))) {
            recipients.insert(peer.to_string());
        }
    }
    let bytes = artifact.encode_to_vec();
    for peer in recipients {
        let delivery = async {
            if engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("journal lock"))?
                .settlement_delivered(operation, &funding.intent, &peer, &digest)?
            {
                return Ok(());
            }
            send_artifact(engine, operation, &peer, &bytes).await?;
            engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("journal lock"))?
                .save_settlement_delivery(
                    operation,
                    &funding.intent,
                    &peer,
                    &digest,
                    dainet_scheduler::now()?,
                )?;
            Ok::<_, anyhow::Error>(())
        }
        .await;
        if let Err(error) = delivery {
            eprintln!(
                "{}",
                serde_json::json!({
                    "event":"settlement_vote_delivery_error",
                    "phase":phase,
                    "intent":hex::encode(&funding.intent),
                    "peer":peer,
                    "error":error.to_string()
                })
            );
        }
    }
}

/// At most one replay per tick, with a rotating cursor across the bounded watch
/// list. No execution entry point is called and no signature is regenerated.
async fn retry_provider_result(
    engine: &Engine,
    state: &finality::SettlementState,
    cursor: &mut usize,
) -> Result<()> {
    let count = state.reservations.len();
    for offset in 0..count {
        let index = (*cursor + offset) % count;
        let reservation = &state.reservations[index];
        let Some(funding) = reservation.funding.as_ref() else {
            continue;
        };
        if funding.provider != engine.identity.public_key()
            || reservation.remaining == 0
            || !reservation.result.is_empty()
            || !reservation.result_conflict.is_empty()
            || state.height >= funding.provider_deadline
        {
            continue;
        }
        let completion = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .provider_completion(&funding.intent)?;
        let Some(completion) = completion else {
            let artifact = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("journal lock"))?
                .provider_evidence(&funding.intent)?;
            if let Some(bytes) = artifact {
                let artifact: Artifact = canonical(&bytes)?;
                if matches!(
                    provider_evidence(&artifact.payload)?,
                    ProviderEvidence::Pipeline(_)
                ) {
                    *cursor = (index + 1) % count;
                    let _ = tokio::time::timeout(
                        std::time::Duration::from_secs(5),
                        crate::public_pipeline::recover(engine, &artifact),
                    )
                    .await;
                    break;
                }
                if matches!(
                    provider_evidence(&artifact.payload)?,
                    ProviderEvidence::Validation(_)
                ) {
                    *cursor = (index + 1) % count;
                    let _ = tokio::time::timeout(
                        std::time::Duration::from_secs(5),
                        crate::public_validation::recover(engine, &artifact),
                    )
                    .await;
                    break;
                }
            }
            continue;
        };
        *cursor = (index + 1) % count;
        // The ordinary completion path rechecks signature, fresh funded scope,
        // finalized nonce and the matching verified transcript before submission.
        let replay = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            complete_provider(engine, &completion.encode_to_vec()),
        )
        .await;
        if !matches!(replay, Ok(Ok(_))) {
            eprintln!(
                "{}",
                serde_json::json!({"event":"provider_result_retry_pending",
                "intent":hex::encode(&funding.intent)})
            );
        }
        break;
    }
    Ok(())
}

async fn process(engine: &Engine, retry_cursor: &mut usize) -> Result<()> {
    let Some(state) = finality::settlement_state(&engine.config)? else {
        return Ok(());
    };
    retry_provider_result(engine, &state, retry_cursor).await?;
    crate::public_transfer::recover_receipts(engine, &state).await?;
    let local = engine.identity.public_key();
    // Provider completion is a drain operation: once a result is finalized,
    // pausing contribution must not strand its already-created evidence. Exact
    // successful deliveries are journaled so restart does not republish them.
    let mut deliveries = state.reservations.clone();
    let closed = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?
        .closed_public_reservations()?;
    for bytes in closed {
        let reservation: Reservation = canonical(&bytes)?;
        if !deliveries.iter().any(|r| {
            r.funding.as_ref().map(|f| &f.intent) == reservation.funding.as_ref().map(|f| &f.intent)
        }) {
            deliveries.push(reservation);
        }
    }
    let count = deliveries.len();
    let offset = if count == 0 {
        0
    } else {
        (dainet_scheduler::now()? / 5) as usize % count
    };
    deliveries.rotate_left(offset);
    for reservation in deliveries.iter().take(64) {
        let Some(funding) = reservation.funding.as_ref() else {
            continue;
        };
        if funding.provider != local
            || reservation.result.is_empty()
            || !reservation.result_conflict.is_empty()
        {
            continue;
        }
        match staged_provider_evidence(engine, funding) {
            Ok(Some(artifact)) => {
                if let Err(error) =
                    deliver_provider_evidence(engine, &state, reservation, funding, &artifact).await
                {
                    eprintln!(
                        "{}",
                        serde_json::json!({
                            "event":"provider_evidence_delivery_error",
                            "intent":hex::encode(&funding.intent),
                            "error":error.to_string()
                        })
                    );
                }
            }
            Ok(None) => {}
            Err(error) => eprintln!(
                "{}",
                serde_json::json!({
                    "event":"provider_evidence_staging_error",
                    "intent":hex::encode(&funding.intent),
                    "error":error.to_string()
                })
            ),
        }
    }
    for reservation in &state.reservations {
        if !engine.config.sharing || *engine.paused.borrow() {
            break;
        }
        let Some(funding) = reservation.funding.as_ref() else {
            continue;
        };
        let role = if state
            .assignment_for(funding)?
            .reviewers
            .contains(&local.to_vec())
            && !reservation.result.is_empty()
            && reservation.review.is_none()
            && reservation.challenge.is_empty()
            && state.height < funding.review_deadline
        {
            2
        } else if state
            .assignment_for(funding)?
            .adjudicators
            .contains(&local.to_vec())
            && !reservation.challenge.is_empty()
            && reservation.adjudication.is_none()
            && reservation.adjudication_conflict.is_empty()
            && state.height < funding.final_deadline
        {
            3
        } else {
            continue;
        };
        if crate::public_quotes::require_offer(engine, funding, role).is_err() {
            continue;
        }
        let Some(line) = funding.lines.iter().find(|line| {
            line.role == role
                && line
                    .terms
                    .as_ref()
                    .is_some_and(|terms| terms.payee == local)
        }) else {
            continue;
        };
        let Some(terms) = line.terms.as_ref() else {
            continue;
        };
        if !reservation
            .starts
            .iter()
            .any(|start| start.work_id == terms.work_id)
        {
            if reservation.cancelled {
                continue;
            }
            let payer: [u8; 32] = funding.payer.as_slice().try_into()?;
            let intent: [u8; 32] = funding.intent.as_slice().try_into()?;
            finality::authorize_role_start(
                &engine.config,
                engine.network.as_ref(),
                &engine.identity,
                payer,
                intent,
                role,
            )
            .await?;
            // Wait for the submitted start to become finalized before any role work.
            return Ok(());
        }
    }
    let inbox = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .settlement_inbox(dainet_scheduler::now()?)?;
    let mut fragments: HashMap<(Vec<u8>, u32), Vec<DecisionCertificate>> = HashMap::new();
    for item in &inbox {
        let phase = match item.operation {
            62 => 1,
            65 => 2,
            _ => continue,
        };
        let artifact: Artifact = canonical(&item.artifact)?;
        let certificate: DecisionCertificate = canonical(&artifact.payload)?;
        fragments
            .entry((item.intent.clone(), phase))
            .or_default()
            .push(certificate);
    }
    if engine.config.sharing && !*engine.paused.borrow() {
        for reservation in &state.reservations {
            let Some(funding) = reservation.funding.as_ref() else {
                continue;
            };
            let role = if state
                .assignment_for(funding)?
                .reviewers
                .contains(&local.to_vec())
                && !reservation.result.is_empty()
                && reservation.review.is_none()
                && reservation.challenge.is_empty()
                && state.height < funding.review_deadline
            {
                2
            } else if state
                .assignment_for(funding)?
                .adjudicators
                .contains(&local.to_vec())
                && !reservation.challenge.is_empty()
                && reservation.adjudication.is_none()
                && reservation.adjudication_conflict.is_empty()
                && state.height < funding.final_deadline
            {
                3
            } else {
                continue;
            };
            if crate::public_quotes::require_offer(engine, funding, role).is_err() {
                continue;
            }
            let Some(line) = funding.lines.iter().find(|line| {
                line.role == role
                    && line
                        .terms
                        .as_ref()
                        .is_some_and(|terms| terms.payee == local)
            }) else {
                continue;
            };
            let Some(terms) = line.terms.as_ref() else {
                continue;
            };
            if !reservation
                .starts
                .iter()
                .any(|start| start.work_id == terms.work_id)
            {
                continue;
            }
            let vote = match local_vote(engine, &state, reservation, role, None).await {
                Ok(Some(vote)) => Some(vote),
                Ok(None) => match received_provider_evidence(&inbox, funding) {
                    Ok(Some(evidence)) => {
                        match local_vote(engine, &state, reservation, role, Some(&evidence)).await {
                            Ok(vote) => vote,
                            Err(error) => {
                                eprintln!(
                                    "{}",
                                    serde_json::json!({
                                        "event":"settlement_recomputation_error",
                                        "intent":hex::encode(&funding.intent),
                                        "role":role,
                                        "error":error.to_string()
                                    })
                                );
                                None
                            }
                        }
                    }
                    Ok(None) => None,
                    Err(error) => {
                        eprintln!(
                            "{}",
                            serde_json::json!({
                                "event":"settlement_evidence_error",
                                "intent":hex::encode(&funding.intent),
                                "error":error.to_string()
                            })
                        );
                        None
                    }
                },
                Err(error) => {
                    eprintln!(
                        "{}",
                        serde_json::json!({
                            "event":"settlement_vote_recovery_error",
                            "intent":hex::encode(&funding.intent),
                            "role":role,
                            "error":error.to_string()
                        })
                    );
                    None
                }
            };
            let Some((artifact, certificate)) = vote else {
                continue;
            };
            let phase = role - 1;
            fragments
                .entry((funding.intent.clone(), phase))
                .or_default()
                .push(certificate);
            deliver_vote(engine, &state, funding, phase, &artifact).await;
        }
    }
    for ((intent, phase), votes) in fragments {
        let Some(reservation) = state.reservations.iter().find(|reservation| {
            reservation
                .funding
                .as_ref()
                .is_some_and(|funding| funding.intent == intent)
        }) else {
            continue;
        };
        let funding = reservation.funding.as_ref().context("fragment funding")?;
        // Validate fragments independently, deduplicate exact voter traffic and
        // seek a quorum for one exact decision. Extra malformed/conflicting
        // traffic must not poison an otherwise valid Byzantine quorum.
        let mut groups: HashMap<Vec<u8>, BTreeMap<Vec<u8>, DecisionCertificate>> = HashMap::new();
        for fragment in votes {
            let Ok((decision, vote)) = validate_decision_fragment_for_rules(
                engine
                    .config
                    .network_profile
                    .as_ref()
                    .context("network profile")?
                    .reference_rules()?,
                state.assignment_for(funding)?,
                reservation,
                phase,
                state.height,
                &fragment,
            ) else {
                continue;
            };
            groups
                .entry(decision.encode_to_vec())
                .or_default()
                .entry(vote.key)
                .or_insert(fragment);
        }
        let mut certificates = Vec::new();
        for group in groups.into_values() {
            let candidates = group.into_values().collect::<Vec<_>>();
            if let Ok(certificate) = aggregate_decision_fragments_for_rules(
                engine
                    .config
                    .network_profile
                    .as_ref()
                    .context("network profile")?
                    .reference_rules()?,
                state.assignment_for(funding)?,
                reservation,
                phase,
                state.height,
                &candidates,
            ) {
                certificates.push(certificate);
            }
        }
        if certificates.len() > 1 {
            eprintln!(
                "{}",
                serde_json::json!({
                    "event":"settlement_conflicting_quorums",
                    "intent":hex::encode(&intent),
                    "phase":phase
                })
            );
            continue;
        }
        let Some(certificate) = certificates.pop() else {
            continue;
        };
        let action = if phase == 1 {
            operation::Action::Review(certificate)
        } else {
            operation::Action::Adjudicate(certificate)
        };
        finality::submit_operation(
            &engine.config,
            engine.network.as_ref(),
            &intent,
            Operation {
                action: Some(action),
            },
        )
        .await?;
        // Mempool acceptance is not inclusion. The next bounded worker tick
        // may resubmit the same certificate until finalized state ends the
        // phase; a transiently lost transaction must not strand the hold.
    }
    Ok(())
}

pub fn start(engine: Engine) -> Option<tokio::task::JoinHandle<()>> {
    (engine.config.mode != "private"
        && (engine.config.consensus_rpc.is_some() || engine.network.is_some())).then(|| {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut retry_cursor = 0;
            loop {
                interval.tick().await;
                if let Err(error) = process(&engine, &mut retry_cursor).await {
                    eprintln!(
                        "{}",
                        serde_json::json!({"event":"settlement_worker_error","error":error.to_string()})
                    );
                }
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dainet_settlement::reference_funding::{Assignment, Funding, Reservation};

    fn key() -> Vec<u8> {
        dainet_identity::Identity::generate().public_key().to_vec()
    }

    #[test]
    fn artifact_egress_separates_roles_and_participants() {
        let payer = key();
        let provider = key();
        let reviewer = key();
        let adjudicator = key();
        let outsider = key();
        let funding = Funding {
            payer: payer.clone(),
            provider: provider.clone(),
            ..Default::default()
        };
        let assignment = Assignment {
            reviewers: vec![reviewer.clone()],
            adjudicators: vec![adjudicator.clone()],
            ..Default::default()
        };
        let mut reservation = Reservation {
            funding: Some(funding.clone()),
            result: vec![1; 32],
            ..Default::default()
        };
        assert!(sender_authorized(1, &provider, &funding, &assignment));
        assert!(!sender_authorized(1, &payer, &funding, &assignment));
        assert!(sender_authorized(3, &reviewer, &funding, &assignment));
        assert!(!sender_authorized(3, &provider, &funding, &assignment));
        assert!(sender_authorized(5, &payer, &funding, &assignment));
        assert!(sender_authorized(5, &provider, &funding, &assignment));
        assert!(sender_authorized(6, &adjudicator, &funding, &assignment));
        assert!(!sender_authorized(6, &reviewer, &funding, &assignment));
        assert!(!sender_authorized(7, &outsider, &funding, &assignment));

        let reviewer_peer = dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&reviewer)))
            .unwrap()
            .to_string();
        let outsider_peer = dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&outsider)))
            .unwrap()
            .to_string();
        assert!(recipient_authorized(
            2,
            &reviewer_peer,
            &funding,
            &assignment,
            &reservation
        ));
        assert!(!recipient_authorized(
            2,
            &outsider_peer,
            &funding,
            &assignment,
            &reservation
        ));
        let adjudicator_peer =
            dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&adjudicator)))
                .unwrap()
                .to_string();
        assert!(!recipient_authorized(
            2,
            &adjudicator_peer,
            &funding,
            &assignment,
            &reservation
        ));
        reservation.challenge = vec![9; 32];
        assert!(recipient_authorized(
            2,
            &adjudicator_peer,
            &funding,
            &assignment,
            &reservation
        ));
    }

    #[test]
    fn provider_evidence_deduplicates_exact_retries_and_rejects_equivocation() {
        let provider = key();
        let funding = Funding {
            payer: key(),
            provider: provider.clone(),
            intent: vec![7; 32],
            ..Default::default()
        };
        let evidence = EvidenceReference {
            version: 1,
            result: vec![1; 32],
            transcript: vec![2; 32],
            content_root: format!("blake3:{}", "3".repeat(64)),
            ..Default::default()
        };
        let artifact = Artifact {
            version: 1,
            kind: 2,
            network_id: "test".into(),
            profile_fingerprint: "11".repeat(32),
            intent: funding.intent.clone(),
            payload: evidence.encode_to_vec(),
            payer: funding.payer.clone(),
        }
        .encode_to_vec();
        let item = |id: u8, artifact: Vec<u8>| dainet_scheduler::SettlementInboxItem {
            id: vec![id; 32],
            operation: 61,
            issuer: provider.clone(),
            intent: funding.intent.clone(),
            artifact,
            received: 1,
            expires: 2,
        };
        assert_eq!(
            received_provider_evidence(
                &[item(1, artifact.clone()), item(2, artifact.clone())],
                &funding
            )
            .unwrap(),
            Some(ProviderEvidence::Inference(evidence.clone()))
        );
        let mut conflicting: Artifact = canonical(&artifact).unwrap();
        let mut changed = evidence;
        changed.result = vec![9; 32];
        conflicting.payload = changed.encode_to_vec();
        assert!(received_provider_evidence(
            &[item(1, artifact), item(2, conflicting.encode_to_vec())],
            &funding
        )
        .is_err());
    }
}
