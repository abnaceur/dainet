//! Daemon-owned continuation of explicitly approved public reference requests.
use crate::{finality, public_dispatch, public_quotes, runtime_client::Engine};
use anyhow::{ensure, Context, Result};
use dainet_protocol::{
    public_work::{canonical, Plan},
    settlement::{Artifact, EvidenceReference, ProviderExecution},
};
use dainet_scheduler::PublicRequest;
use dainet_settlement::reference_funding::{self as funding, Funding, Operation, Reservation};
use prost::Message;
use serde_json::{json, Value};

fn summary(request: &PublicRequest) -> Value {
    let outcome = serde_json::from_slice::<Value>(&request.outcome).ok();
    let finality = outcome
        .as_ref()
        .and_then(|v| v["finality"].as_bool())
        .unwrap_or(false);
    let status = outcome
        .as_ref()
        .and_then(|v| v["status"].as_str())
        .unwrap_or(&request.status);
    json!({"version":1,"intent":hex::encode(&request.intent),"status":status,
        "cancel_requested":request.cancel,"historical":!request.outcome.is_empty(),
        "finality":finality})
}
pub fn status(engine: &Engine, intent: &[u8]) -> Result<Value> {
    ensure!(
        engine.config.mode != "private",
        "public requests unavailable"
    );
    let request = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?
        .public_request(intent)?;
    if request.outcome.is_empty() {
        let mut value = summary(&request);
        let state = finality::settlement_state(&engine.config)?;
        let plan: Plan = canonical(&request.plan, 24576)?;
        let spec = plan.specification.context("saved request specification")?;
        ensure!(
            spec.intent == request.intent,
            "saved request intent mismatch"
        );
        value["finality_available"] = json!(state.is_some());
        value["settlement_deadline_height"] = json!(spec.final_deadline);
        if let Some(state) = state {
            value["current_finalized_height"] = json!(state.height);
            if request.cancel
                && state.reservations.iter().any(|r| {
                    r.cancelled
                        && r.funding
                            .as_ref()
                            .is_some_and(|f| f.intent == request.intent)
                })
            {
                value["status"] = json!("CANCELLED_AWAITING_SETTLEMENT");
            }
        }
        Ok(value)
    } else {
        // Historical result, never authority to start work or spend a balance.
        let mut value: Value = serde_json::from_slice(&request.outcome)?;
        value["historical"] = json!(true);
        Ok(value)
    }
}
pub fn list(engine: &Engine) -> Result<Value> {
    let jobs = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?;
    Ok(
        json!({"version":1,"requests":jobs.public_requests(false)?.iter().map(summary).collect::<Vec<_>>()}),
    )
}
pub fn cancel(engine: &Engine, intent: &[u8]) -> Result<Value> {
    ensure!(
        engine.config.mode != "private",
        "public requests unavailable"
    );
    engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?
        .cancel_public_request(intent)?;
    Ok(
        json!({"version":1,"intent":hex::encode(intent),"status":"CANCELLATION_REQUESTED","finality":false}),
    )
}

fn set_status(engine: &Engine, intent: &[u8], status: &str) -> Result<()> {
    engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?
        .public_request_status(intent, status)
}

/// Build the durable requester projection only after the caller has obtained
/// an authenticated closed reservation and its finalized height.
fn closed_outcome(
    intent: &[u8],
    maximum_debit: u64,
    reservation: &Reservation,
    height: u64,
    cancel_requested: bool,
) -> Result<Value> {
    let (accepted, charged, refunded) = funding::finalized_outcome(reservation, height)?;
    ensure!(
        charged
            .checked_add(refunded)
            .is_some_and(|n| n <= maximum_debit),
        "finalized charge/refund exceeds approved debit"
    );
    Ok(json!({"version":1,"intent":hex::encode(intent),
        "status":if accepted {"COMPLETED"} else {"CLOSED_WITHOUT_RESULT"},
        "accepted":accepted,"text":"","charged":charged,"refunded":refunded,
        "maximum_debit":maximum_debit,"finalized_height":height,"finality":true,
        "cancel_requested":cancel_requested}))
}

/// Both the reservation and its assignment must already be proof-authenticated.
/// Provider signatures/transcript consistency alone are not successful work.
pub(crate) fn result_text(
    policy: &dainet_finality_verifier::work::WorkPolicy,
    reservation: &Reservation,
    execution: &ProviderExecution,
    evidence: &EvidenceReference,
) -> Result<String> {
    ensure!(reservation.remaining == 0, "result is not finalized");
    let terms = reservation.funding.as_ref().context("funding")?;
    let verified = dainet_reference_execution::verify_provider_evidence(policy, evidence)?;
    ensure!(
        evidence.prompt == execution.prompt
            && evidence.maximum_output_tokens == execution.maximum_output_tokens
            && terms.payer == execution.payer
            && terms.intent == execution.intent
            && terms.job == verified.job().commitment()
            && reservation.result == verified.result().commitment()
            && reservation.result_conflict.is_empty()
            && reservation.adjudication_conflict.is_empty(),
        "provider result differs from funded request"
    );
    let certificate = if reservation.adjudication.is_some() {
        reservation.adjudication.as_ref()
    } else {
        reservation.review.as_ref()
    }
    .context("accepted decision missing")?;
    let decision = certificate.decision.as_ref().context("decision missing")?;
    ensure!(
        decision.accepted
            && decision.provider_result == verified.result().commitment()
            && decision.expected_result == verified.result().commitment()
            && decision.provider_units == u64::from(verified.result().generated_tokens()),
        "transcript differs from accepted decision"
    );
    Ok(verified.result().text().to_owned())
}

async fn advance(engine: &Engine, mut request: PublicRequest) -> Result<()> {
    let plan: Plan = canonical(&request.plan, 24576)?;
    let spec = plan.specification.as_ref().context("specification")?;
    public_quotes::scope(engine, spec)?;
    ensure!(
        spec.payer == engine.identity.public_key(),
        "request payer changed"
    );
    let expected: Funding = canonical(&request.funding, 16384)?;
    let execution: Option<ProviderExecution> = if matches!(spec.version, 3..=6) {
        None
    } else {
        Some(canonical(&request.execution, 8192)?)
    };
    let transfer = if spec.version == 3 {
        let job =
            dainet_settlement::service_work::TransferJob::decode_canonical(&request.execution)?;
        ensure!(
            spec.transfer.as_ref() == Some(&job),
            "approved transfer job changed"
        );
        Some(job)
    } else {
        None
    };
    let custody = if spec.version == 4 {
        let job =
            dainet_settlement::custody_work::CustodyJob::decode_canonical(&request.execution)?;
        ensure!(
            spec.custody.as_ref() == Some(&job),
            "approved custody job changed"
        );
        Some(job)
    } else {
        None
    };
    let pipeline = if spec.version == 6 {
        let job = dainet_settlement::pipeline_work::StageJob::decode_canonical(&request.execution)?;
        ensure!(
            spec.pipeline.as_ref() == Some(&job),
            "approved pipeline job changed"
        );
        Some(job)
    } else {
        None
    };
    let validation = if spec.version == 5 {
        let work = dainet_protocol::validation::Work::parse(&request.execution)?;
        ensure!(
            spec.validation.as_ref() == Some(&work),
            "approved validation work changed"
        );
        Some(work)
    } else {
        None
    };
    let state =
        finality::settlement_state(&engine.config)?.context("fresh finality unavailable")?;
    let archived = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?
        .closed_public_reservation(&spec.intent)?;
    let archived = archived
        .map(|(height, bytes)| {
            Ok::<_, anyhow::Error>((height, canonical::<Reservation>(&bytes, 49152)?))
        })
        .transpose()?;
    let reservation = state
        .reservations
        .iter()
        .find(|r| {
            r.funding
                .as_ref()
                .is_some_and(|f| f.payer == spec.payer && f.intent == spec.intent)
        })
        .or_else(|| archived.as_ref().map(|(_, r)| r));
    if let Some(reservation) = reservation {
        ensure!(
            reservation.funding.as_ref() == Some(&expected),
            "finalized funding differs from approval"
        );
        if reservation.remaining == 0 {
            let height = archived
                .as_ref()
                .map_or(state.height, |(height, _)| *height);
            let mut outcome = closed_outcome(
                &spec.intent,
                spec.maximum_debit,
                reservation,
                height,
                request.cancel,
            )?;
            let accepted = outcome["accepted"]
                .as_bool()
                .context("closed outcome acceptance")?;
            let text = if accepted && transfer.is_some() {
                let job = transfer.as_ref().context("transfer job")?;
                let saved = engine
                    .jobs
                    .lock()
                    .map_err(|_| anyhow::anyhow!("journal lock"))?
                    .transfer_receipt(&spec.intent)?;
                let Some((saved_job, receipt)) = saved else {
                    return set_status(engine, &spec.intent, "FINALIZED_AWAITING_RESULT");
                };
                ensure!(
                    saved_job == job.encode_to_vec(),
                    "transfer receipt job changed"
                );
                let assignment =
                    finality::historical_assignment(&engine.config, &state, &expected)?;
                let evidence = dainet_settlement::service_work::TransferEvidence {
                    version: 3,
                    job: Some(job.clone()),
                    receipt,
                };
                let result = evidence.verify(&assignment, reservation)?;
                let decision = reservation
                    .adjudication
                    .as_ref()
                    .or(reservation.review.as_ref())
                    .and_then(|c| c.decision.as_ref())
                    .context("transfer decision")?;
                ensure!(
                    decision.accepted
                        && decision.provider_result == result
                        && decision.expected_result == result
                        && decision.provider_units == job.units()?
                        && reservation.adjudication_conflict.is_empty(),
                    "transfer decision mismatch"
                );
                format!("Verified {} content bytes delivered", job.units()?)
            } else if accepted && custody.is_some() {
                let job = custody.as_ref().context("custody job")?;
                let assignment =
                    finality::historical_assignment(&engine.config, &state, &expected)?;
                let offer = dainet_settlement::custody_work::CustodyOffer::for_started_job(
                    job,
                    &assignment,
                    reservation,
                )?;
                let result = offer.commitment()?;
                let decision = reservation
                    .adjudication
                    .as_ref()
                    .or(reservation.review.as_ref())
                    .and_then(|c| c.decision.as_ref())
                    .context("custody decision")?;
                ensure!(
                    decision.accepted
                        && decision.provider_result == result
                        && decision.expected_result == result
                        && reservation.result == result
                        && decision.provider_units == job.units()?
                        && reservation.adjudication_conflict.is_empty(),
                    "custody decision mismatch"
                );
                format!(
                    "Sampled storage lease verified: {} bytes over {} seconds ({} byte-seconds)",
                    job.bytes()?,
                    job.lease_seconds,
                    job.units()?
                )
            } else if accepted && pipeline.is_some() {
                let job = pipeline.as_ref().context("pipeline job")?;
                let artifacts = engine
                    .jobs
                    .lock()
                    .map_err(|_| anyhow::anyhow!("job lock"))?
                    .public_result_artifacts(&spec.intent, &expected.provider)?;
                let assignment =
                    finality::historical_assignment(&engine.config, &state, &expected)?;
                let Some(bytes) = artifacts.into_iter().next() else {
                    return set_status(engine, &spec.intent, "FINALIZED_AWAITING_RESULT");
                };
                let artifact: Artifact = canonical(&bytes, 49152)?;
                ensure!(
                    artifact.network_id == spec.network
                        && artifact.profile_fingerprint == spec.fingerprint
                        && artifact.payer == spec.payer
                        && artifact.intent == spec.intent
                        && artifact.kind == 2,
                    "pipeline result artifact scope"
                );
                let evidence = dainet_protocol::pipeline::Evidence::parse(&artifact.payload)?;
                ensure!(
                    evidence.job.as_ref() == Some(job),
                    "pipeline result differs from approval"
                );
                evidence.verify_funding(&assignment, reservation)?;
                let id = job.validate()?.commitment()?;
                let mut jobs = engine
                    .jobs
                    .lock()
                    .map_err(|_| anyhow::anyhow!("job lock"))?;
                jobs.close_settlement_with_assignment(
                    &spec.intent,
                    height,
                    &reservation.encode_to_vec(),
                    &assignment,
                )?;
                jobs.finish_pipeline_paid(&id, &evidence)?;
                evidence.inspect()?.text().to_string()
            } else if accepted && validation.is_some() {
                let work = validation.as_ref().context("validation work")?;
                let artifacts = engine
                    .jobs
                    .lock()
                    .map_err(|_| anyhow::anyhow!("job lock"))?
                    .public_result_artifacts(&spec.intent, &expected.provider)?;
                let assignment =
                    finality::historical_assignment(&engine.config, &state, &expected)?;
                let mut result = None;
                if let Some(bytes) = artifacts.into_iter().next() {
                    let artifact: Artifact = canonical(&bytes, 49152)?;
                    ensure!(
                        artifact.network_id == spec.network
                            && artifact.profile_fingerprint == spec.fingerprint
                            && artifact.payer == spec.payer
                            && artifact.intent == spec.intent
                            && artifact.kind == 2,
                        "validation result artifact scope"
                    );
                    let evidence = dainet_protocol::validation::Evidence::parse(&artifact.payload)?;
                    ensure!(
                        evidence.job == work.job && evidence.proposal == work.proposal,
                        "validation result differs from approval"
                    );
                    evidence.verify_funding(&assignment, reservation)?;
                    let commitment = evidence.commitment()?;
                    let decision = reservation
                        .adjudication
                        .as_ref()
                        .or(reservation.review.as_ref())
                        .and_then(|c| c.decision.as_ref())
                        .context("validation decision")?;
                    ensure!(
                        decision.accepted
                            && decision.provider_result == commitment
                            && decision.expected_result == commitment
                            && reservation.result == commitment
                            && decision.provider_units == 1
                            && reservation.adjudication_conflict.is_empty(),
                        "validation decision mismatch"
                    );
                    result = Some(format!("Paid validation completed; model suite verdict: {}. Model admission remains a separate registry decision.",
                        if evidence.passed { "passed" } else { "failed" }));
                }
                let Some(text) = result else {
                    return set_status(engine, &spec.intent, "FINALIZED_AWAITING_RESULT");
                };
                text
            } else if accepted {
                let artifacts = engine
                    .jobs
                    .lock()
                    .map_err(|_| anyhow::anyhow!("job lock"))?
                    .public_result_artifacts(&spec.intent, &expected.provider)?;
                let assignment =
                    finality::historical_assignment(&engine.config, &state, &expected)?;
                let policy = public_quotes::policy(engine, &assignment, expected.provider.clone())?;
                let mut result = None;
                for bytes in artifacts {
                    let artifact: Artifact = canonical(&bytes, 49152)?;
                    ensure!(
                        artifact.network_id == spec.network
                            && artifact.profile_fingerprint == spec.fingerprint
                            && artifact.payer == spec.payer
                            && artifact.intent == spec.intent
                            && artifact.kind == 2,
                        "result artifact scope"
                    );
                    let evidence: EvidenceReference = canonical(&artifact.payload, 49152)?;
                    if let Ok(text) = result_text(
                        &policy,
                        reservation,
                        execution.as_ref().context("inference execution")?,
                        &evidence,
                    ) {
                        result = Some(text);
                        break;
                    }
                }
                let Some(text) = result else {
                    return set_status(engine, &spec.intent, "FINALIZED_AWAITING_RESULT");
                };
                text
            } else {
                String::new()
            };
            outcome["text"] = json!(text);
            engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job lock"))?
                .finish_public_request(&spec.intent, &serde_json::to_vec(&outcome)?)?;
            return Ok(());
        }
        // Re-read cancellation immediately before dispatch. Cancellation remains
        // pending until ordered state includes it; already-started work may pay.
        request.cancel = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("job lock"))?
            .public_request(&spec.intent)?
            .cancel;
        if request.cancel {
            set_status(
                engine,
                &spec.intent,
                if reservation.cancelled {
                    "CANCELLED_AWAITING_SETTLEMENT"
                } else {
                    "CANCELLATION_PENDING_FINALITY"
                },
            )?;
            if !reservation.cancelled && state.height.saturating_add(1) < spec.final_deadline {
                finality::cancel_reservation(
                    &engine.config,
                    engine.network.as_ref(),
                    &engine.identity,
                    spec.intent.as_slice().try_into()?,
                )
                .await?;
            }
        } else if reservation.cancelled {
            set_status(engine, &spec.intent, "CANCELLED_AWAITING_SETTLEMENT")?;
        } else if reservation.result.is_empty()
            && state.height < spec.provider_deadline
            && !*engine.paused.borrow()
        {
            if let Some(job) = &pipeline {
                crate::public_pipeline::dispatch(
                    engine,
                    &spec.intent,
                    &dainet_protocol::pipeline::Work {
                        version: 1,
                        job: Some(job.clone()),
                    },
                )
                .await?;
            } else if let Some(work) = &validation {
                crate::public_validation::dispatch(engine, &spec.intent, work).await?;
            } else if let Some(job) = &custody {
                crate::public_custody::dispatch(engine, &spec.intent, job).await?;
            } else if let Some(job) = &transfer {
                crate::public_transfer::download(engine, &spec.intent, job).await?;
            } else {
                public_dispatch::send(engine, &request.execution).await?;
            }
            set_status(engine, &spec.intent, "DISPATCHED_AWAITING_VERIFICATION")?;
        } else {
            set_status(engine, &spec.intent, "AWAITING_SETTLEMENT")?;
        }
        return Ok(());
    }
    if state.height >= spec.final_deadline {
        set_status(
            engine,
            &spec.intent,
            "FUNDING_EXPIRED_REQUIRES_RECONCILIATION",
        )?;
        let height = finality::reconcile_expired_funding(
            &engine.config,
            engine.network.as_ref(),
            &engine.identity,
            &expected,
        )
        .await?;
        let outcome = json!({"version":1,"intent":hex::encode(&spec.intent),
            "status":"EXPIRED_UNFUNDED","accepted":false,"text":"","charged":0,"refunded":0,
            "maximum_debit":spec.maximum_debit,"finalized_height":height,"finality":true,
            "cancel_requested":request.cancel});
        return engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("job lock"))?
            .finish_public_request(&spec.intent, &serde_json::to_vec(&outcome)?);
    }
    if *engine.paused.borrow() {
        return set_status(engine, &spec.intent, "PAUSED");
    }
    if request.signed.is_empty() {
        let recovered = finality::recover_funding(
            &engine.config,
            engine.network.as_ref(),
            &engine.identity,
            &expected,
        )
        .await?;
        let signed = match recovered {
            Some(bytes) => bytes,
            None => {
                request.cancel = engine
                    .jobs
                    .lock()
                    .map_err(|_| anyhow::anyhow!("job lock"))?
                    .public_request(&spec.intent)?
                    .cancel;
                if request.cancel {
                    let outcome = json!({"version":1,"intent":hex::encode(&spec.intent),"status":"CANCELLED_BEFORE_SIGNING","accepted":false,"text":"","charged":0,"refunded":0,"finality":false});
                    engine
                        .jobs
                        .lock()
                        .map_err(|_| anyhow::anyhow!("job lock"))?
                        .finish_public_request(&spec.intent, &serde_json::to_vec(&outcome)?)?;
                    return Ok(());
                }
                finality::authorize_quoted(
                    &engine.config,
                    engine.network.as_ref(),
                    &engine.identity,
                    &plan,
                )
                .await?
            }
        };
        let decoded: funding::SignedFunding = canonical(&signed, 16384)?;
        ensure!(
            decoded.funding.as_ref() == Some(&expected),
            "signed funding differs from approval"
        );
        engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("job lock"))?
            .sign_public_request(&spec.intent, &signed)?;
        request.signed = signed;
    }
    finality::watch_reservation(
        &engine.config,
        &engine.identity.public_key(),
        &spec.payer,
        &spec.intent,
    )?;
    // An already-signed authorization has consumed a durable account sequence.
    // Submit those exact approved bytes, then cancel the finalized hold; never
    // dispatch a cancelled request or silently release/reuse that sequence.
    finality::submit_operation(
        &engine.config,
        engine.network.as_ref(),
        &spec.intent,
        Operation {
            action: Some(funding::operation::Action::Fund(request.signed)),
        },
    )
    .await?;
    set_status(engine, &spec.intent, "SUBMITTED_NOT_FINALIZED")
}

pub fn start(engine: Engine) -> Option<tokio::task::JoinHandle<()>> {
    if engine.config.mode == "private" {
        return None;
    }
    Some(tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(2));
        let mut cursor = 0usize;
        loop {
            tick.tick().await;
            let requests = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job lock"))
                .and_then(|jobs| jobs.public_requests(true));
            let Ok(mut requests) = requests else {
                continue;
            };
            if requests.is_empty() {
                continue;
            }
            cursor %= requests.len();
            let request = requests.swap_remove(cursor);
            cursor = cursor.wrapping_add(1);
            let intent = request.intent.clone();
            if advance(&engine, request).await.is_err() {
                // Avoid leaking prompts, signatures, or provider-controlled error
                // text into logs. Durable terms remain available for retry.
                let _ = set_status(&engine, &intent, "WAITING_FOR_VERIFIED_NETWORK_PROGRESS");
            }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dainet_settlement::wire::Line;
    use prost::Message;

    #[test]
    fn cancelled_closed_request_refunds_only_after_its_final_deadline() {
        let intent = vec![9; 32];
        let reservation = Reservation {
            funding: Some(Funding {
                intent: intent.clone(),
                maximum_debit: 40,
                final_deadline: 30,
                lines: vec![funding::RoleLine {
                    role: 1,
                    terms: Some(Line {
                        work_id: vec![1; 32],
                        payee: vec![2; 32],
                        policy: vec![3; 32],
                        job_commitment: vec![4; 32],
                        maximum_units: 2,
                        price_numerator: 10,
                        price_denominator: 1,
                    }),
                }],
                ..Default::default()
            }),
            remaining: 0,
            cancelled: true,
            ..Default::default()
        };
        assert!(closed_outcome(&intent, 40, &reservation, 29, true).is_err());
        let outcome = closed_outcome(&intent, 40, &reservation, 30, true).unwrap();
        assert_eq!(outcome["status"], "CLOSED_WITHOUT_RESULT");
        assert_eq!(outcome["cancel_requested"], true);
        assert_eq!(outcome["charged"], 0);
        assert_eq!(outcome["refunded"], 20);
        assert_eq!(outcome["maximum_debit"], 40);
        assert_eq!(outcome["finalized_height"], 30);
        assert_eq!(outcome["finality"], true);
    }

    #[test]
    fn requester_releases_only_exact_finalized_accepted_transcript() {
        let policy = dainet_finality_verifier::work::WorkPolicy {
            application_genesis: vec![1; 32],
            provider: dainet_identity::Identity::generate().public_key().to_vec(),
            policy: vec![3; 32],
            suite: vec![4; 32],
            model: vec![5; 32],
            runtime: vec![6; 32],
            maximum_header_age_seconds: 5,
            minimum_claim_lead_blocks: 2,
        };
        let execution = ProviderExecution {
            payer: vec![7; 32],
            intent: vec![8; 32],
            prompt: "exact prompt".into(),
            maximum_output_tokens: 1,
        };
        let mut events = Vec::new();
        for kind in [1, 2] {
            dainet_protocol::runtime::Event {
                version: 1,
                job_id: "01".repeat(16),
                kind,
                token_id: if kind == 1 { 42 } else { 0 },
                text: if kind == 1 {
                    "hello".into()
                } else {
                    String::new()
                },
                generated_tokens: 1,
                input_tokens: 4,
                ..Default::default()
            }
            .encode_length_delimited(&mut events)
            .unwrap();
        }
        let evidence = dainet_reference_execution::build_provider_evidence(
            &policy,
            execution.prompt.clone(),
            1,
            events,
        )
        .unwrap();
        let verified =
            dainet_reference_execution::verify_provider_evidence(&policy, &evidence).unwrap();
        // This unit tests the projection boundary with a supplied reservation;
        // finality proof authentication is covered separately by admission tests.
        let reservation = Reservation {
            funding: Some(Funding {
                payer: execution.payer.clone(),
                intent: execution.intent.clone(),
                job: verified.job().commitment().to_vec(),
                ..Default::default()
            }),
            result: evidence.result.clone(),
            review: Some(funding::DecisionCertificate {
                decision: Some(funding::Decision {
                    accepted: true,
                    provider_result: evidence.result.clone(),
                    expected_result: evidence.result.clone(),
                    provider_units: 1,
                    ..Default::default()
                }),
                votes: vec![],
            }),
            ..Default::default()
        };
        assert_eq!(
            result_text(&policy, &reservation, &execution, &evidence).unwrap(),
            "hello"
        );
        for change in 0..6 {
            let mut changed = reservation.clone();
            match change {
                0 => changed.remaining = 1,
                1 => changed.result[0] ^= 1,
                2 => changed.result_conflict = vec![9; 32],
                3 => {
                    changed
                        .review
                        .as_mut()
                        .unwrap()
                        .decision
                        .as_mut()
                        .unwrap()
                        .accepted = false
                }
                4 => {
                    changed
                        .review
                        .as_mut()
                        .unwrap()
                        .decision
                        .as_mut()
                        .unwrap()
                        .provider_units = 2
                }
                _ => changed.adjudication_conflict = vec![9; 32],
            }
            assert!(result_text(&policy, &changed, &execution, &evidence).is_err());
        }
        let mut changed = execution;
        changed.prompt.push('!');
        assert!(result_text(&policy, &reservation, &changed, &evidence).is_err());
    }
}
