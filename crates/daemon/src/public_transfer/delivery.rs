use super::*;
use dainet_protocol::transfer as wire;
use dainet_settlement::reference_funding::{Assignment, Reservation};
use dainet_store::rpc::{Request, Response};
use prost::Message;

pub(crate) struct Session {
    pub(crate) grant: dainet_finality_verifier::journal::AdmittedTransfer,
    served: u64,
    deadline: tokio::time::Instant,
}
pub(crate) fn provider_policy(engine: &Engine) -> Result<()> {
    ensure!(
        engine.config.mode != "private"
            && engine.config.sharing
            && engine.config.resources.enabled
            && engine.config.public_transfer_pricing.is_some()
            && engine
                .config
                .network
                .as_ref()
                .is_some_and(|n| n.serve_storage)
            && !*engine.paused.borrow(),
        "funded transfer sharing disabled or paused"
    );
    Ok(())
}
pub(crate) fn validate_pending(
    height: u64,
    assignment: &Assignment,
    reservation: &Reservation,
    intent: &[u8],
    job: &TransferJob,
) -> Result<()> {
    job.validate_funding(assignment, reservation)?;
    let funding = reservation.funding.as_ref().context("transfer funding")?;
    ensure!(
        funding.intent == intent
            && reservation.remaining > 0
            && !reservation.cancelled
            && reservation.result.is_empty()
            && reservation.result_conflict.is_empty()
            && height < funding.provider_deadline,
        "transfer no longer pending"
    );
    Ok(())
}
pub(crate) async fn resource_limits(engine: &Engine, disk_bytes: u64) -> Result<()> {
    let policy = &engine.config.resources;
    ensure!(
        !*engine.paused.borrow() && policy.permits_time(dainet_scheduler::now()?)?,
        "transfer paused by schedule"
    );
    let hardware = dainet_resource_agent::detect()?;
    ensure!(
        !(policy.pause_on_battery && hardware.on_battery)
            && hardware
                .available_ram_bytes
                .saturating_sub(policy.reserve_ram_bytes)
                >= 262144,
        "transfer paused by battery or RAM reserve"
    );
    if policy.idle_only {
        ensure!(
            crate::runtime_hardware::idle().await?,
            "transfer requires idle host"
        );
    }
    let disk = rustix::fs::statvfs(&engine.config.cache_dir)?;
    ensure!(
        u128::from(disk.f_bavail) * u128::from(disk.f_frsize)
            >= u128::from(policy.minimum_disk_bytes) + u128::from(disk_bytes),
        "transfer minimum free disk"
    );
    Ok(())
}
fn pending(engine: &Engine, intent: &[u8], job: &TransferJob) -> Result<finality::SettlementState> {
    let state =
        finality::settlement_state(&engine.config)?.context("fresh transfer state unavailable")?;
    let reservation = state
        .reservations
        .iter()
        .find(|r| r.funding.as_ref().is_some_and(|f| f.intent == intent))
        .context("transfer reservation unavailable")?;
    let funding = reservation.funding.as_ref().context("transfer funding")?;
    validate_pending(
        state.height,
        state.assignment_for(funding)?,
        reservation,
        intent,
        job,
    )?;
    Ok(state)
}
fn context(engine: &Engine) -> Result<(&str, &str)> {
    ensure!(
        engine.config.mode != "private",
        "public transfer unavailable"
    );
    Ok((
        &engine
            .config
            .network_profile
            .as_ref()
            .context("profile")?
            .network_id,
        engine
            .config
            .trusted_profile_fingerprint
            .as_deref()
            .context("profile pin")?,
    ))
}
fn wall() -> Result<tendermint::Time> {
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
        "transfer RPC shape"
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
        "transfer sender or lifetime"
    );
    let request = wire::validate(&body.payload, network, fingerprint)?;
    ensure!(
        rpc.id == hex::encode(&request.intent),
        "transfer RPC intent"
    );
    if request.action == 1 {
        provider_policy(engine)?;
        resource_limits(engine, 0).await?;
        let job = request.job.as_ref().context("transfer job")?;
        ensure!(
            job.payer == body.issuer && job.provider == engine.identity.public_key(),
            "transfer parties"
        );
        if pending(engine, &request.intent, job).is_err() {
            finality::admit_reservation(
                &engine.config,
                engine.network.as_ref(),
                engine.identity.public_key(),
                finality::ReservationAdmission::Transfer {
                    job: job.clone(),
                    intent: request.intent.clone(),
                    expires_at: body.expires_at,
                },
            )
            .await?;
        }
        dainet_protocol::verify(&rpc.data, wire::KIND, dainet_scheduler::now()?)?;
        provider_policy(engine)?;
        let state = pending(engine, &request.intent, job)?;
        let funding = state
            .reservations
            .iter()
            .filter_map(|r| r.funding.as_ref())
            .find(|f| f.intent == request.intent)
            .context("funding")?;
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
    // Receipt retries can drain a preserved acknowledgment after session loss.
    // This only returns identical bytes already validated and durably stored.
    if request.action == 3 {
        if let Some((job, receipt)) = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .transfer_receipt(&request.intent)?
        {
            let job = TransferJob::decode_canonical(&job)?;
            ensure!(
                job.payer == body.issuer
                    && job.provider == engine.identity.public_key()
                    && receipt == request.receipt,
                "transfer receipt retry differs"
            );
            let parsed =
                dainet_settlement::service_work::SignedTransferReceipt::decode(receipt.as_slice())?;
            ensure!(
                parsed.receipt.context("receipt")?.start_nonce == request.start_nonce,
                "receipt retry nonce"
            );
            return Ok(Response {
                data: receipt,
                ..Default::default()
            });
        }
    }
    if request.action == 3 {
        let has_session = engine
            .transfers
            .lock()
            .map_err(|_| anyhow::anyhow!("transfer lock"))?
            .contains_key(&request.intent);
        if !has_session {
            let bytes = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("journal lock"))?
                .transfer_dispatch(&request.intent)?
                .context("transfer dispatch unavailable")?;
            let dispatch = wire::validate(&bytes, network, fingerprint)?;
            let job = dispatch.job.context("transfer dispatch job")?;
            ensure!(
                dispatch.action == 1
                    && job.payer == body.issuer
                    && job.provider == engine.identity.public_key(),
                "transfer receipt recovery parties"
            );
            let parsed = dainet_settlement::service_work::SignedTransferReceipt::decode(
                request.receipt.as_slice(),
            )?;
            ensure!(
                parsed.receipt.context("receipt")?.start_nonce == request.start_nonce,
                "receipt recovery nonce"
            );
            // This signs only after verifying the preserved exact one-use
            // admission and fresh original funding. It creates no new grant.
            finality::transfer::complete(engine, &request.intent, &job, &request.receipt).await?;
            return Ok(Response {
                data: request.receipt,
                ..Default::default()
            });
        }
    }
    provider_policy(engine)?;
    resource_limits(engine, 0).await?;
    let mut sessions = engine
        .transfers
        .lock()
        .map_err(|_| anyhow::anyhow!("transfer lock"))?;
    let session = sessions
        .get_mut(&request.intent)
        .context("transfer session not ready")?;
    session.grant.ensure_fresh(wall()?)?;
    {
        let registry = engine
            .registry
            .as_ref()
            .context("registry unavailable")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?;
        session.grant.ensure_registry_admitted(&registry, wall()?)?;
    }
    ensure!(
        tokio::time::Instant::now() < session.deadline,
        "transfer owner execution deadline"
    );
    let job = session.grant.job();
    ensure!(
        job.payer == body.issuer && job.provider == engine.identity.public_key(),
        "transfer session payer"
    );
    let state = pending(engine, &request.intent, job)?;
    if request.action == 4 {
        return Ok(Response {
            data: session.grant.start_nonce().to_vec(),
            ..Default::default()
        });
    }
    ensure!(
        request.start_nonce == session.grant.start_nonce(),
        "transfer session nonce"
    );
    if request.action == 2 {
        let chunk = job
            .chunks
            .get(request.chunk as usize)
            .context("transfer chunk index")?;
        ensure!(
            request.offset < chunk.bytes && session.served < job.units()?.saturating_mul(2),
            "transfer range budget"
        );
        let bytes = engine
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?
            .range(
                &format!("blake3:{}", hex::encode(&chunk.digest)),
                request.offset,
            )?;
        ensure!(
            request.offset + bytes.len() as u64 <= chunk.bytes,
            "transfer content exceeds job"
        );
        session.grant.ensure_fresh(wall()?)?;
        ensure!(
            tokio::time::Instant::now() < session.deadline,
            "transfer owner execution deadline"
        );
        ensure!(!*engine.paused.borrow(), "transfer paused");
        let served = session
            .served
            .checked_add(bytes.len() as u64)
            .context("transfer budget overflow")?;
        ensure!(
            served <= job.units()?.saturating_mul(2),
            "transfer retry byte budget exhausted"
        );
        session.served = served;
        return Ok(Response {
            next_offset: request.offset + bytes.len() as u64,
            total: chunk.bytes,
            data: bytes,
            ..Default::default()
        });
    }
    let reservation = state
        .reservations
        .iter()
        .find(|r| {
            r.funding
                .as_ref()
                .is_some_and(|f| f.intent == request.intent)
        })
        .context("transfer reservation")?;
    let funding = reservation.funding.as_ref().context("funding")?;
    dainet_settlement::service_work::verify_transfer_receipt(
        &request.receipt,
        job,
        state.assignment_for(funding)?,
        reservation,
    )?;
    engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .save_transfer_receipt(&request.intent, &job.encode_to_vec(), &request.receipt)?;
    Ok(Response {
        data: request.receipt,
        ..Default::default()
    })
}

pub(crate) async fn execute(
    engine: &Engine,
    bytes: &[u8],
) -> Result<dainet_api::consensus::CommitReceipt> {
    let (network, fingerprint) = context(engine)?;
    let request = wire::validate(bytes, network, fingerprint)?;
    ensure!(request.action == 1, "transfer dispatch action");
    let job = request.job.context("transfer job")?;
    provider_policy(engine)?;
    resource_limits(engine, 0).await?;
    ensure!(
        job.provider == engine.identity.public_key(),
        "transfer provider"
    );
    let state = pending(engine, &request.intent, &job)?;
    let funding = state
        .reservations
        .iter()
        .filter_map(|r| r.funding.as_ref())
        .find(|f| f.intent == request.intent)
        .context("funding")?;
    public_quotes::require_offer(engine, funding, 1)?;
    let mut signed_start = None;
    for _ in 0..5 {
        provider_policy(engine)?;
        match finality::transfer::start(engine, &request.intent, &job).await {
            Ok(bytes) => {
                signed_start = Some(bytes);
                break;
            }
            Err(_) => tokio::time::sleep(Duration::from_secs(1)).await,
        }
    }
    let signed_start = signed_start.context("transfer start proof/signing unavailable")?;
    let work_id =
        dainet_settlement::reference_funding::scoped_work_id(&request.intent, 1, &job.provider)?;
    let mut nonce = None;
    for attempt in 0..30 {
        provider_policy(engine)?;
        if attempt == 10 || attempt == 20 {
            let _ = finality::transfer::retry_start(engine, &request.intent, &signed_start).await;
        }
        if finality::refresh(
            &engine.config,
            engine.network.as_ref(),
            engine.identity.public_key(),
        )
        .await
        .is_ok()
        {
            let state = pending(engine, &request.intent, &job)?;
            nonce = state
                .reservations
                .iter()
                .find(|r| {
                    r.funding
                        .as_ref()
                        .is_some_and(|f| f.intent == request.intent)
                })
                .and_then(|r| r.starts.iter().find(|s| s.work_id == work_id))
                .map(|s| s.nonce.clone());
            if nonce.is_some() {
                break;
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let nonce = nonce.context("transfer start finality deadline")?;
    let mut grant = None;
    for _ in 0..5 {
        provider_policy(engine)?;
        match finality::transfer::admit(engine, &request.intent, &job, nonce.as_slice().try_into()?)
            .await
        {
            Ok(permission) => {
                grant = Some(permission);
                break;
            }
            Err(_) => tokio::time::sleep(Duration::from_secs(1)).await,
        }
    }
    // A successful admission can never be repeated. Its immutable tombstone
    // also protects against retries after an ambiguous storage failure.
    let grant = grant.context("transfer one-use admission unavailable")?;
    let execution_deadline = tokio::time::Instant::now()
        + Duration::from_secs(u64::from(engine.config.resources.max_seconds).min(300));
    {
        let mut sessions = engine
            .transfers
            .lock()
            .map_err(|_| anyhow::anyhow!("transfer lock"))?;
        ensure!(
            sessions.len() < 1 && !sessions.contains_key(&request.intent),
            "transfer concurrency"
        );
        sessions.insert(
            request.intent.clone(),
            Session {
                grant,
                served: 0,
                deadline: execution_deadline,
            },
        );
    }
    // A guard removes the in-memory permission on timeout, cancellation or error.
    struct Cleanup<'a>(&'a Engine, Vec<u8>);
    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            if let Ok(mut s) = self.0.transfers.lock() {
                s.remove(&self.1);
            }
        }
    }
    let _cleanup = Cleanup(engine, request.intent.clone());
    let mut refresh_at = tokio::time::Instant::now() + Duration::from_secs(5);
    let receipt = loop {
        let saved = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .transfer_receipt(&request.intent)?;
        if let Some((saved_job, receipt)) = saved {
            ensure!(
                saved_job == job.encode_to_vec(),
                "saved transfer job changed"
            );
            break receipt;
        }
        provider_policy(engine)?;
        ensure!(
            tokio::time::Instant::now() < execution_deadline,
            "transfer owner execution deadline"
        );
        if tokio::time::Instant::now() >= refresh_at {
            // Network proof fetching never holds the session mutex. The verifier
            // checks that this same grant is still alive when proofs arrive.
            let _ = finality::transfer::renew(
                engine,
                &request.intent,
                &job,
                nonce.as_slice().try_into()?,
            )
            .await;
            refresh_at = tokio::time::Instant::now() + Duration::from_secs(5);
        }
        engine
            .transfers
            .lock()
            .map_err(|_| anyhow::anyhow!("transfer lock"))?
            .get(&request.intent)
            .context("transfer permission lost")?
            .grant
            .ensure_fresh(wall()?)?;
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    finality::transfer::complete(engine, &request.intent, &job, &receipt).await
}

async fn send(engine: &Engine, job: &TransferJob, request: wire::Request) -> Result<Response> {
    let (network, fingerprint) = context(engine)?;
    wire::validate(&request.encode_to_vec(), network, fingerprint)?;
    let data = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .sign(
            &engine.identity,
            wire::KIND,
            dainet_scheduler::now()? + 60,
            &request,
        )?;
    let response = engine
        .network
        .as_ref()
        .context("transfer network")?
        .transfer(Request {
            operation: wire::OPERATION,
            id: hex::encode(&request.intent),
            data,
            peer: dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&job.provider)))?
                .to_string(),
            ..Default::default()
        })
        .await?;
    ensure!(
        response.error.is_empty(),
        "transfer peer unavailable; retry after synchronization"
    );
    Ok(response)
}
fn request(engine: &Engine, intent: &[u8], action: u32) -> Result<wire::Request> {
    let (network, fingerprint) = context(engine)?;
    Ok(wire::Request {
        version: 3,
        network: network.into(),
        fingerprint: fingerprint.into(),
        intent: intent.into(),
        action,
        ..Default::default()
    })
}
fn requester_live(
    engine: &Engine,
    intent: &[u8],
    job: &TransferJob,
) -> Result<finality::SettlementState> {
    ensure!(
        job.payer == engine.identity.public_key() && !*engine.paused.borrow(),
        "transfer recipient paused or changed"
    );
    let approved = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .public_request(intent)?;
    ensure!(
        !approved.cancel && approved.execution == job.encode_to_vec(),
        "transfer cancelled or differs from approval"
    );
    pending(engine, intent, job)
}
/// One bounded pull. Every requested byte is streamed through the content
/// verifier, even if an identical copy is already cached. No retry adds units.
pub(crate) async fn download(engine: &Engine, intent: &[u8], job: &TransferJob) -> Result<()> {
    let saved = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .transfer_receipt(intent)?;
    if let Some((saved_job, receipt)) = saved {
        ensure!(
            saved_job == job.encode_to_vec(),
            "saved receipt job changed"
        );
        let parsed =
            dainet_settlement::service_work::SignedTransferReceipt::decode(receipt.as_slice())?;
        let mut ack = request(engine, intent, 3)?;
        ack.start_nonce = parsed.receipt.context("receipt")?.start_nonce;
        ack.receipt = receipt.clone();
        ensure!(
            send(engine, job, ack).await?.data == receipt,
            "transfer acknowledgment changed"
        );
        return Ok(());
    }
    requester_live(engine, intent, job)?;
    let mut dispatch = request(engine, intent, 1)?;
    dispatch.job = Some(job.clone());
    send(engine, job, dispatch).await?;
    let nonce = send(engine, job, request(engine, intent, 4)?).await?.data;
    ensure!(nonce.len() == 32, "transfer start nonce length");
    let state = requester_live(engine, intent, job)?;
    let reservation = state
        .reservations
        .iter()
        .find(|r| r.funding.as_ref().is_some_and(|f| f.intent == intent))
        .context("transfer reservation")?;
    let funding = reservation.funding.as_ref().context("funding")?;
    let model = dainet_store::manifest::verify(
        &engine
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?
            .manifest(&format!("blake3:{}", hex::encode(&job.model)))?,
    )?;
    ensure!(
        engine
            .registry
            .as_ref()
            .context("registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?
            .status(&model, dainet_scheduler::now()?)?
            .state
            == "admitted",
        "recipient model not admitted"
    );
    let receipt_scope = dainet_settlement::service_work::TransferReceipt::for_started_job(
        job,
        state.assignment_for(funding)?,
        reservation,
        state.height,
    )?;
    ensure!(
        nonce == receipt_scope.start_nonce,
        "unfinalized transfer session nonce"
    );
    let mut delivery = dainet_store::funded_transfer::Delivery::new(
        job.clone(),
        state.assignment_for(funding)?,
        reservation,
        &model,
        state.height,
    )?;
    let deadline = std::time::Instant::now()
        + Duration::from_secs(u64::from(engine.config.resources.max_seconds).min(300));
    for (index, chunk) in job.chunks.iter().enumerate() {
        let hash = format!("blake3:{}", hex::encode(&chunk.digest));
        let mut stored = engine
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?
            .offset(&hash)?;
        let mut offset = 0;
        while offset < chunk.bytes {
            requester_live(engine, intent, job)?;
            resource_limits(engine, dainet_store::RANGE as u64).await?;
            ensure!(std::time::Instant::now() < deadline, "transfer deadline");
            let mut frame = request(engine, intent, 2)?;
            frame.start_nonce = nonce.clone();
            frame.chunk = index as u32;
            frame.offset = offset;
            let response = send(engine, job, frame).await?;
            ensure!(
                response.total == chunk.bytes
                    && response.next_offset == offset + response.data.len() as u64,
                "transfer range response scope"
            );
            delivery.push(index, offset, &response.data)?;
            let end = offset + response.data.len() as u64;
            if end > stored {
                ensure!(stored >= offset, "transfer store offset changed");
                stored = engine
                    .store
                    .lock()
                    .map_err(|_| anyhow::anyhow!("store lock"))?
                    .append(&hash, stored, &response.data[(stored - offset) as usize..])?;
            }
            offset = end;
            // Respect the existing public peer request-rate limit with margin
            // for discovery, finality and committee traffic on the same peer.
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        ensure!(
            engine
                .store
                .lock()
                .map_err(|_| anyhow::anyhow!("store lock"))?
                .offset(&hash)?
                == chunk.bytes,
            "received content was not durably stored"
        );
    }
    requester_live(engine, intent, job)?;
    let receipt = delivery.acknowledge(&engine.identity)?;
    engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .save_transfer_receipt(intent, &job.encode_to_vec(), &receipt)?;
    let mut ack = request(engine, intent, 3)?;
    ack.start_nonce = nonce;
    ack.receipt = receipt.clone();
    ensure!(
        send(engine, job, ack).await?.data == receipt,
        "transfer acknowledgment changed"
    );
    Ok(())
}

/// Recover a received receipt after a provider crash, without restoring a range
/// grant or changing the original dispatch state. At most one result per tick.
pub(crate) async fn recover_receipts(
    engine: &Engine,
    state: &finality::SettlementState,
) -> Result<()> {
    for reservation in &state.reservations {
        let Some(funding) = &reservation.funding else {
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
        let saved = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .transfer_receipt(&funding.intent)?;
        if let Some((job, receipt)) = saved {
            let job = TransferJob::decode_canonical(&job)?;
            finality::transfer::complete(engine, &funding.intent, &job, &receipt).await?;
            break;
        }
    }
    Ok(())
}
