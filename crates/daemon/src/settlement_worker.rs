use crate::{finality, runtime_client::Engine};
use anyhow::{ensure, Context, Result};
use dainet_finality_verifier::work::WorkPolicy;
use dainet_protocol::settlement::{Artifact, EvidenceReference, ProviderCompletion};
use dainet_settlement::reference_funding::{
    aggregate_decision_fragments, operation, validate_decision_fragment, DecisionCertificate,
    Funding, Operation, Reservation,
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
        sender_authorized(artifact.kind, &local, funding, &state.assignment),
        "local identity is not authorized for artifact kind"
    );
    ensure!(
        recipient_authorized(artifact.kind, peer, funding, &state.assignment, reservation),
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
    let policy = work_policy(engine, &state.assignment, funding)?;
    let evidence: EvidenceReference = canonical(&evidence_artifact.payload)?;
    let verified = dainet_reference_execution::verify_provider_evidence(&policy, &evidence)?;
    ensure!(
        funding.job == verified.job().commitment()
            && command.work_id == terms.work_id
            && command.nonce == start.nonce
            && command.result == verified.result().commitment()
            && evidence.result == command.result,
        "provider completion result/evidence mismatch"
    );
    engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .save_provider_evidence(
            &funding.intent,
            &completion.evidence_artifact,
            dainet_scheduler::now()?,
        )?;
    finality::submit_operation(&engine.config, &funding.intent, operation).await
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

fn received_provider_evidence(
    inbox: &[dainet_scheduler::SettlementInboxItem],
    funding: &Funding,
) -> Result<Option<EvidenceReference>> {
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
    selected
        .map(|bytes| canonical::<EvidenceReference>(&bytes))
        .transpose()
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
    let evidence: EvidenceReference = canonical(&artifact.payload)?;
    let policy = work_policy(engine, &state.assignment, funding)?;
    let verified = dainet_reference_execution::verify_provider_evidence(&policy, &evidence)?;
    ensure!(
        funding.job == verified.job().commitment()
            && reservation.result == verified.result().commitment(),
        "staged evidence does not match finalized provider result"
    );
    let bytes = artifact.encode_to_vec();
    let digest: [u8; 32] = blake3::hash(&bytes).into();
    let local = engine.identity.public_key();
    let mut recipients = HashSet::new();
    for key in [&funding.payer, &funding.provider]
        .into_iter()
        .chain(state.assignment.reviewers.iter())
        .chain(state.assignment.adjudicators.iter())
        .filter(|key| key.as_slice() != local)
    {
        if let Ok(peer) = dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(key))) {
            let peer = peer.to_string();
            if recipient_authorized(2, &peer, funding, &state.assignment, reservation) {
                recipients.insert(peer);
            }
        }
    }
    for peer in recipients {
        let delivered = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .settlement_delivered(61, &funding.intent, &peer, &digest)?;
        if delivered {
            continue;
        }
        send_artifact(engine, 61, &peer, &bytes).await?;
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
    evidence: Option<&EvidenceReference>,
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

    let policy = work_policy(engine, &state.assignment, funding)?;
    let Some(evidence) = evidence else {
        return Ok(None);
    };
    // Do not let malformed provider input consume the local role opportunity.
    // Once authenticated input is ready, record the one-shot tombstone before
    // crossing the runtime boundary; crashes/setup failures do not auto-rerun.
    let verified = dainet_reference_execution::verify_provider_evidence(&policy, evidence)?;
    ensure!(
        funding.job == verified.job().commitment()
            && reservation.result == verified.result().commitment()
            && reservation.result_conflict.is_empty(),
        "provider evidence does not match finalized funded result"
    );
    if !engine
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
    let mut attempt = [0_u8; 16];
    rand::rngs::OsRng
        .try_fill_bytes(&mut attempt)
        .map_err(|_| anyhow::anyhow!("OS entropy unavailable"))?;
    ensure!(attempt.iter().any(|byte| *byte != 0), "invalid attempt id");
    let certificate = dainet_reference_execution::build_decision_fragment(
        dainet_reference_execution::DecisionRequest {
            config: &engine.config,
            policy: &policy,
            assignment: &state.assignment,
            reservation,
            evidence,
            signer: &engine.identity,
            work_id,
            start_nonce,
            attempt,
            phase,
        },
    )
    .await?;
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
    delivered: &mut HashSet<(Vec<u8>, u32, String, [u8; 32])>,
) {
    let local = engine.identity.public_key();
    let operation = if phase == 1 { 62 } else { 65 };
    let digest = blake3::hash(&artifact.encode_to_vec()).into();
    let committee = if phase == 1 {
        &state.assignment.reviewers
    } else {
        &state.assignment.adjudicators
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
        let marker = (funding.intent.clone(), phase, peer.clone(), digest);
        if delivered.contains(&marker) {
            continue;
        }
        match send_artifact(engine, operation, &peer, &bytes).await {
            Ok(_) => {
                delivered.insert(marker);
            }
            Err(error) => eprintln!(
                "{}",
                serde_json::json!({
                    "event":"settlement_vote_delivery_error",
                    "phase":phase,
                    "intent":hex::encode(&funding.intent),
                    "peer":peer,
                    "error":error.to_string()
                })
            ),
        }
    }
}

async fn process(
    engine: &Engine,
    completed: &mut HashSet<(Vec<u8>, u32)>,
    delivered: &mut HashSet<(Vec<u8>, u32, String, [u8; 32])>,
) -> Result<()> {
    let Some(state) = finality::settlement_state(&engine.config)? else {
        return Ok(());
    };
    let local = engine.identity.public_key();
    // Provider completion is a drain operation: once a result is finalized,
    // pausing contribution must not strand its already-created evidence. Exact
    // successful deliveries are journaled so restart does not republish them.
    for reservation in &state.reservations {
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
        let role = if state.assignment.reviewers.contains(&local.to_vec())
            && !reservation.result.is_empty()
            && reservation.review.is_none()
            && reservation.challenge.is_empty()
            && state.height < funding.review_deadline
        {
            2
        } else if state.assignment.adjudicators.contains(&local.to_vec())
            && !reservation.challenge.is_empty()
            && reservation.adjudication.is_none()
            && reservation.adjudication_conflict.is_empty()
            && state.height < funding.final_deadline
        {
            3
        } else {
            continue;
        };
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
            let role = if state.assignment.reviewers.contains(&local.to_vec())
                && !reservation.result.is_empty()
                && reservation.review.is_none()
                && reservation.challenge.is_empty()
                && state.height < funding.review_deadline
            {
                2
            } else if state.assignment.adjudicators.contains(&local.to_vec())
                && !reservation.challenge.is_empty()
                && reservation.adjudication.is_none()
                && reservation.adjudication_conflict.is_empty()
                && state.height < funding.final_deadline
            {
                3
            } else {
                continue;
            };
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
            deliver_vote(engine, &state, funding, phase, &artifact, delivered).await;
        }
    }
    for ((intent, phase), votes) in fragments {
        if completed.contains(&(intent.clone(), phase)) {
            continue;
        }
        let Some(reservation) = state.reservations.iter().find(|reservation| {
            reservation
                .funding
                .as_ref()
                .is_some_and(|funding| funding.intent == intent)
        }) else {
            continue;
        };
        // Validate fragments independently, deduplicate exact voter traffic and
        // seek a quorum for one exact decision. Extra malformed/conflicting
        // traffic must not poison an otherwise valid Byzantine quorum.
        let mut groups: HashMap<Vec<u8>, BTreeMap<Vec<u8>, DecisionCertificate>> = HashMap::new();
        for fragment in votes {
            let Ok((decision, vote)) = validate_decision_fragment(
                &state.assignment,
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
            if let Ok(certificate) = aggregate_decision_fragments(
                &state.assignment,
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
            &intent,
            Operation {
                action: Some(action),
            },
        )
        .await?;
        completed.insert((intent, phase));
    }
    Ok(())
}

pub fn start(engine: Engine) -> Option<tokio::task::JoinHandle<()>> {
    (engine.config.mode != "private" && engine.config.consensus_rpc.is_some()).then(|| {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut completed = HashSet::new();
            let mut delivered = HashSet::new();
            loop {
                interval.tick().await;
                if let Err(error) = process(&engine, &mut completed, &mut delivered).await {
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
            Some(evidence.clone())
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
