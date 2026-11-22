use super::*;
use dainet_protocol::custody as wire;
use dainet_settlement::{
    custody_work::{CustodyOffer, ReviewEvidence, SignedAnswer, SignedChallenge},
    reference_funding::{Assignment, Reservation},
};
use dainet_store::rpc::{Request, Response};
use prost::Message;
pub(crate) struct Session {
    grant: dainet_finality_verifier::journal::AdmittedCustodyProvider,
    deadline: tokio::time::Instant,
    samples: std::collections::BTreeMap<Vec<u8>, PendingSample>,
}
struct PendingSample {
    challenge: SignedChallenge,
    answer: Option<SignedAnswer>,
    attempts: u32,
}
pub(crate) fn validate_pending(
    height: u64,
    assignment: &Assignment,
    reservation: &Reservation,
    intent: &[u8],
    job: &CustodyJob,
    offered: bool,
) -> Result<()> {
    job.validate_funding(assignment, reservation)?;
    let funding = reservation.funding.as_ref().context("custody funding")?;
    ensure!(
        funding.intent == intent
            && reservation.remaining > 0
            && !reservation.cancelled
            && reservation.result_conflict.is_empty()
            && reservation.review.is_none()
            && reservation.conflicting_review.is_none()
            && reservation.challenge.is_empty(),
        "custody no longer pending"
    );
    if reservation.result.is_empty() {
        ensure!(
            height < funding.provider_deadline,
            "custody provider deadline"
        );
    } else {
        ensure!(
            offered
                && height < funding.review_deadline
                && reservation.result
                    == CustodyOffer::for_started_job(job, assignment, reservation)?.commitment()?,
            "custody offer or review deadline"
        );
    }
    Ok(())
}
fn pending(
    engine: &Engine,
    intent: &[u8],
    job: &CustodyJob,
    offered: bool,
) -> Result<finality::SettlementState> {
    let state = finality::settlement_state(&engine.config)?
        .context("fresh custody finality unavailable")?;
    let r = state
        .reservations
        .iter()
        .find(|r| r.funding.as_ref().is_some_and(|f| f.intent == intent))
        .context("custody reservation")?;
    let f = r.funding.as_ref().context("custody funding")?;
    validate_pending(
        state.height,
        state.assignment_for(f)?,
        r,
        intent,
        job,
        offered,
    )?;
    Ok(state)
}
pub(super) fn context(engine: &Engine) -> Result<(&str, &str)> {
    ensure!(
        engine.config.mode != "private",
        "public custody unavailable"
    );
    Ok((
        &engine
            .config
            .network_profile
            .as_ref()
            .context("custody profile")?
            .network_id,
        engine
            .config
            .trusted_profile_fingerprint
            .as_deref()
            .context("custody profile pin")?,
    ))
}
pub(super) fn wall() -> Result<tendermint::Time> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    Ok(tendermint::Time::from_unix_timestamp(
        now.as_secs().try_into()?,
        now.subsec_nanos(),
    )?)
}
pub(crate) async fn receive(engine: &Engine, peer: &str, rpc: &Request) -> Result<Response> {
    let (network, fingerprint) = context(engine)?;
    ensure!(
        rpc.operation == wire::OPERATION
            && rpc.offset == 0
            && rpc.path.is_empty()
            && rpc.peer.is_empty(),
        "custody RPC shape"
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
        "custody sender or expiry"
    );
    let request = wire::validate(&body.payload, network, fingerprint)?;
    ensure!(rpc.id == hex::encode(&request.intent), "custody RPC intent");
    if request.action == 1 {
        let job = request.job.as_ref().context("custody dispatch job")?;
        owner_policy(engine, job, true)?;
        crate::public_transfer::resource_limits(engine, 0).await?;
        ensure!(
            job.payer == body.issuer && job.provider == engine.identity.public_key(),
            "custody dispatch parties"
        );
        if pending(engine, &request.intent, job, false).is_err() {
            finality::admit_reservation(
                &engine.config,
                engine.network.as_ref(),
                engine.identity.public_key(),
                finality::ReservationAdmission::Custody {
                    job: job.clone(),
                    intent: request.intent.clone(),
                    expires_at: body.expires_at,
                },
            )
            .await?;
        }
        dainet_protocol::verify(&rpc.data, wire::KIND, dainet_scheduler::now()?)?;
        let state = pending(engine, &request.intent, job, false)?;
        let funding = state
            .reservations
            .iter()
            .filter_map(|r| r.funding.as_ref())
            .find(|f| f.intent == request.intent)
            .context("custody funding")?;
        public_quotes::require_offer(engine, funding, 1)?;
        finality::watch_reservation(
            &engine.config,
            &engine.identity.public_key(),
            &job.payer,
            &request.intent,
        )?;
        let status = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .enqueue_dispatch(&job.payer, &request.intent, &body.payload, at)?;
        return Ok(Response {
            data: status.into_bytes(),
            ..Default::default()
        });
    }
    if request.action == 4 {
        let bytes = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .transfer_dispatch(&request.intent)?
            .context("custody dispatch absent")?;
        let dispatch = wire::validate(&bytes, network, fingerprint)?;
        let job = dispatch.job.context("custody dispatch job")?;
        ensure!(
            job.payer == body.issuer && job.provider == engine.identity.public_key(),
            "custody status parties"
        );
        let active = engine
            .custody
            .lock()
            .map_err(|_| anyhow::anyhow!("custody lock"))?
            .contains_key(&request.intent);
        return Ok(Response {
            data: if active {
                b"ACTIVE".to_vec()
            } else {
                b"INACTIVE".to_vec()
            },
            ..Default::default()
        });
    }
    if request.action == 5 {
        let state =
            finality::settlement_state(&engine.config)?.context("custody history finality")?;
        let r = state
            .reservations
            .iter()
            .find(|r| {
                r.funding
                    .as_ref()
                    .is_some_and(|f| f.intent == request.intent)
            })
            .context("custody history scope")?;
        let funding = r.funding.as_ref().context("custody history funding")?;
        let assignment = state.assignment_for(funding)?;
        ensure!(
            body.issuer == funding.payer
                || body.issuer == funding.provider
                || assignment.reviewers.contains(&body.issuer)
                || assignment.adjudicators.contains(&body.issuer),
            "custody history requester"
        );
        let values = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .custody_reviews(&request.intent)?;
        for bytes in values {
            let evidence = ReviewEvidence::decode_canonical(&bytes)?;
            evidence.verify_funding(assignment, r)?;
            if evidence.validate()?.witness == engine.identity.public_key() {
                return Ok(Response {
                    data: bytes,
                    ..Default::default()
                });
            }
        }
        anyhow::bail!("custody observation unavailable");
    }
    let job = engine
        .custody
        .lock()
        .map_err(|_| anyhow::anyhow!("custody lock"))?
        .get(&request.intent)
        .context("custody live permission absent")?
        .grant
        .job()
        .clone();
    owner_policy(engine, &job, true)?;
    crate::public_transfer::resource_limits(engine, 0).await?;
    let state = pending(engine, &request.intent, &job, true)?;
    if request.action == 2 {
        let challenge = request.challenge.as_ref().context("custody challenge")?;
        ensure!(
            challenge.verify(&job)?.witness == body.issuer,
            "custody witness sender"
        );
        let c = challenge.verify(&job)?;
        ensure!(
            at >= c.issued_at && at < c.issued_at + job.response_seconds,
            "custody challenge deadline"
        );
        let reservation = state
            .reservations
            .iter()
            .find(|r| {
                r.funding
                    .as_ref()
                    .is_some_and(|f| f.intent == request.intent)
            })
            .context("custody sample funding")?;
        let assignment =
            state.assignment_for(reservation.funding.as_ref().context("custody funding")?)?;
        ensure!(
            assignment.reviewers.contains(&body.issuer),
            "custody assigned witness"
        );
        let mut sessions = engine
            .custody
            .lock()
            .map_err(|_| anyhow::anyhow!("custody lock"))?;
        let s = sessions
            .get_mut(&request.intent)
            .context("custody live permission lost")?;
        ensure!(
            tokio::time::Instant::now() < s.deadline,
            "custody owner deadline"
        );
        let registry = engine
            .registry
            .as_ref()
            .context("custody registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?;
        s.grant.ensure_registry_admitted(&registry, wall()?)?;
        if let Some(previous) = s.samples.get(&body.issuer) {
            if previous.challenge == *challenge {
                return Ok(Response {
                    data: previous
                        .answer
                        .as_ref()
                        .map(Message::encode_to_vec)
                        .unwrap_or_default(),
                    ..Default::default()
                });
            }
            let old = previous.challenge.verify(&job)?;
            ensure!(
                previous.answer.is_some()
                    && c.round == old.round + 1
                    && c.started_at == old.started_at
                    && c.work_id == old.work_id
                    && c.start_nonce == old.start_nonce,
                "custody queued round order"
            );
        } else {
            ensure!(
                c.round == 0 && s.samples.len() < 16,
                "custody queued sample capacity"
            );
        }
        // This queue confers no authority. The live worker verifies fresh original
        // proofs and the exact finalized witness start before producing an answer.
        s.samples.insert(
            body.issuer.clone(),
            PendingSample {
                challenge: challenge.clone(),
                answer: None,
                attempts: 0,
            },
        );
        eprintln!(
            "{}",
            serde_json::json!({"event":"custody_sample_queued","intent":hex::encode(&request.intent),"round":c.round,"issued_at":c.issued_at,"at":at})
        );
        return Ok(Response::default());
    }

    ensure!(request.action == 3, "custody action");
    let mut sessions = engine
        .custody
        .lock()
        .map_err(|_| anyhow::anyhow!("custody lock"))?;
    let s = sessions
        .get_mut(&request.intent)
        .context("custody permission lost")?;
    ensure!(
        tokio::time::Instant::now() < s.deadline,
        "custody owner deadline"
    );
    let registry = engine
        .registry
        .as_ref()
        .context("custody registry")?
        .lock()
        .map_err(|_| anyhow::anyhow!("registry lock"))?;
    let store = engine
        .store
        .lock()
        .map_err(|_| anyhow::anyhow!("store lock"))?;
    let bytes = s.grant.sample_range(
        &body.issuer,
        &request.challenge_hash,
        request.offset,
        &store,
        &registry,
        wall()?,
    )?;
    ensure!(
        tokio::time::Instant::now() < s.deadline,
        "custody owner deadline after read"
    );
    owner_policy(engine, &job, true)?;
    Ok(Response {
        data: bytes,
        ..Default::default()
    })
}

pub(crate) async fn execute(engine: &Engine, bytes: &[u8]) -> Result<()> {
    let (network, fingerprint) = context(engine)?;
    let request = wire::validate(bytes, network, fingerprint)?;
    ensure!(request.action == 1, "custody dispatch action");
    let job = request.job.context("custody dispatch job")?;
    owner_policy(engine, &job, true)?;
    // Wait before any start/admission; a consenting cache cycle can briefly
    // hold the same permit. This never resets a claimed dispatch or its grant.
    let _capacity = engine.wait_content_capacity().await?;
    owner_policy(engine, &job, true)?;
    let state = pending(engine, &request.intent, &job, false)?;
    let funding = state
        .reservations
        .iter()
        .filter_map(|r| r.funding.as_ref())
        .find(|f| f.intent == request.intent)
        .context("custody funding")?;
    public_quotes::require_offer(engine, funding, 1)?;
    let start = {
        let prepared = finality::custody::Prepared::wait(engine, &request.intent, &job).await?;
        prepared.start(engine, &job)?
    };
    let _ = finality::transfer::retry_start(engine, &request.intent, &start).await;
    let work =
        dainet_settlement::reference_funding::scoped_work_id(&request.intent, 1, &job.provider)?;
    let mut nonce = None;
    for attempt in 0..30 {
        owner_policy(engine, &job, true)?;
        if attempt == 10 || attempt == 20 {
            let _ = finality::transfer::retry_start(engine, &request.intent, &start).await;
        }
        if finality::refresh(
            &engine.config,
            engine.network.as_ref(),
            engine.identity.public_key(),
        )
        .await
        .is_ok()
        {
            let state = pending(engine, &request.intent, &job, false)?;
            nonce = state
                .reservations
                .iter()
                .find(|r| {
                    r.funding
                        .as_ref()
                        .is_some_and(|f| f.intent == request.intent)
                })
                .and_then(|r| r.starts.iter().find(|s| s.work_id == work))
                .map(|s| s.nonce.clone());
            if nonce.is_some() {
                break;
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let nonce = nonce.context("custody start finality deadline")?;
    let prepared = finality::custody::Prepared::wait(engine, &request.intent, &job).await?;
    let grant = prepared.admit_provider(engine, &job, nonce.as_slice().try_into()?)?;
    let seconds = u64::from(engine.config.resources.max_seconds).min(600);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds);
    let lease = format!("blake3:{}", hex::encode(&request.intent));
    {
        let chunks = job
            .chunks
            .iter()
            .map(|c| (format!("blake3:{}", hex::encode(&c.digest)), c.bytes))
            .collect::<Vec<_>>();
        let now = dainet_scheduler::now()?;
        engine
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?
            .lease_chunks(
                &format!("blake3:{}", hex::encode(&job.model)),
                &lease,
                &chunks,
                now + seconds,
                now,
            )?;
    }
    struct Cleanup<'a>(&'a Engine, Vec<u8>, String);
    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            if let Ok(mut s) = self.0.custody.lock() {
                s.remove(&self.1);
            }
            if let Ok(store) = self.0.store.lock() {
                let _ = store.release_chunk_lease(&self.2);
            }
        }
    }
    let _cleanup = Cleanup(engine, request.intent.clone(), lease);
    {
        let mut sessions = engine
            .custody
            .lock()
            .map_err(|_| anyhow::anyhow!("custody lock"))?;
        ensure!(sessions.is_empty(), "custody provider capacity");
        sessions.insert(
            request.intent.clone(),
            Session {
                grant,
                deadline,
                samples: Default::default(),
            },
        );
    }
    let completion = {
        let sessions = engine
            .custody
            .lock()
            .map_err(|_| anyhow::anyhow!("custody lock"))?;
        prepared.offer(
            engine,
            &sessions
                .get(&request.intent)
                .context("custody permission lost")?
                .grant,
        )?
    };
    drop(prepared);
    // A lost submission response cannot revoke this live lease. Stage the exact
    // offer before sending, then let the existing durable result courier retry.
    // Bound this first send so proof renewal continues during network trouble.
    let _ = tokio::time::timeout(
        Duration::from_secs(5),
        crate::settlement_worker::complete_provider(engine, &completion.encode_to_vec()),
    )
    .await;
    ensure!(
        engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .provider_completion(&request.intent)?
            .as_ref()
            == Some(&completion),
        "custody offer was not durably staged"
    );
    let mut refresh_at = tokio::time::Instant::now();
    let mut sample_refresh_at = refresh_at;
    loop {
        owner_policy(engine, &job, true)?;
        ensure!(
            tokio::time::Instant::now() < deadline,
            "custody owner execution deadline"
        );
        if let Ok(Some(state)) = finality::settlement_state(&engine.config) {
            if let Some(r) = state.reservations.iter().find(|r| {
                r.funding
                    .as_ref()
                    .is_some_and(|f| f.intent == request.intent)
            }) {
                if r.remaining == 0 || r.review.is_some() {
                    ensure!(
                        r.review.is_some() && !r.result.is_empty(),
                        "custody closed without completed review"
                    );
                    return Ok(());
                }
                ensure!(
                    !r.cancelled && r.challenge.is_empty() && r.result_conflict.is_empty(),
                    "custody stopped by finalized state"
                );
            }
        }
        let has_pending = engine
            .custody
            .lock()
            .map_err(|_| anyhow::anyhow!("custody lock"))?
            .get(&request.intent)
            .is_some_and(|s| {
                s.samples.values().any(|p| {
                    p.answer.is_none()
                        && p.challenge.challenge.as_ref().is_some_and(|c| {
                            dainet_scheduler::now()
                                .is_ok_and(|at| at < c.issued_at + job.response_seconds)
                        })
                })
            });
        if tokio::time::Instant::now() >= refresh_at
            || (has_pending && tokio::time::Instant::now() >= sample_refresh_at)
        {
            if let Ok(prepared) =
                finality::custody::Prepared::new(engine, &request.intent, &job).await
            {
                let mut sessions = engine
                    .custody
                    .lock()
                    .map_err(|_| anyhow::anyhow!("custody lock"))?;
                let session = sessions
                    .get_mut(&request.intent)
                    .context("custody permission lost")?;
                prepared.renew_provider(engine, &mut session.grant)?;
                for pending in session.samples.values_mut().filter(|p| p.answer.is_none()) {
                    let c = pending.challenge.verify(&job)?;
                    if dainet_scheduler::now()? < c.issued_at + job.response_seconds {
                        // A witness start may still be catching up in our fresh view.
                        // Retry only this same challenge, never reset its deadline.
                        pending.attempts = pending.attempts.saturating_add(1);
                        match prepared.sample(engine, &mut session.grant, &pending.challenge) {
                            Ok(answer) => {
                                pending.answer = Some(answer);
                                eprintln!(
                                    "{}",
                                    serde_json::json!({"event":"custody_sample_ready","intent":hex::encode(&request.intent),"round":c.round,"issued_at":c.issued_at,"at":dainet_scheduler::now()?})
                                );
                            }
                            Err(error) if pending.attempts == 1 => {
                                eprintln!(
                                    "{}",
                                    serde_json::json!({"event":"custody_sample_pending","intent":hex::encode(&request.intent),"round":c.round,"error":error.to_string(),"at":dainet_scheduler::now()?})
                                );
                            }
                            Err(_) => {}
                        }
                    }
                }
            }
            refresh_at = tokio::time::Instant::now() + Duration::from_secs(5);
            sample_refresh_at = tokio::time::Instant::now() + Duration::from_secs(1);
        }
        {
            let sessions = engine
                .custody
                .lock()
                .map_err(|_| anyhow::anyhow!("custody lock"))?;
            let registry = engine
                .registry
                .as_ref()
                .context("custody registry")?
                .lock()
                .map_err(|_| anyhow::anyhow!("registry lock"))?;
            sessions
                .get(&request.intent)
                .context("custody permission lost")?
                .grant
                .ensure_registry_admitted(&registry, wall()?)?;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
