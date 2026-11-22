use crate::runtime_client::Engine;
use anyhow::{bail, Context, Result};
use dainet_protocol::runtime::{Event, Request};
use dainet_scheduler::{self as work, Acceptance, Ack, Offer, Poll, Settlement, Spec};
use dainet_store::rpc::Request as Rpc;
use prost::Message;
use std::{
    sync::{atomic::Ordering, Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;
struct Candidate {
    reliability: u32,
    peer: String,
    bytes: Vec<u8>,
    price: u64,
    latency: u64,
}
pub async fn submit(engine: Engine, request: Request) -> Result<mpsc::Receiver<Event>> {
    if engine.config.mode != "private" {
        bail!("public community execution requires the finalized funded-work path; private provisional payments are disabled");
    }
    if *engine.paused.borrow()
        || request.purpose != 0
        || request
            .prompt
            .len()
            .saturating_add(request.assistant_prefix.len())
            > 4096
        || !matches!(request.device.as_str(), "" | "cpu")
        || request.max_budget > 1000000
    {
        bail!("community request policy");
    }
    let network = engine
        .network
        .as_ref()
        .context("peer networking disabled")?;
    {
        let store = engine
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?;
        let model = dainet_store::manifest::verify(&store.manifest(&request.model_root)?)?;
        let registry = engine
            .registry
            .as_ref()
            .context("community execution requires registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?;
        if registry.status(&model, work::now()?)?.state != "admitted" {
            bail!("model not admitted");
        }
    }
    let snapshot = network.snapshot();
    let peers: Vec<_> = snapshot
        .peers
        .into_iter()
        .filter(|p| {
            p.connected
                && engine.eligible(&p.peer_id)
                && p.signed_record_fresh
                && p.compute
                && !p.banned
                && (request.providers.is_empty() || request.providers.contains(&p.peer_id))
        })
        .take(8)
        .collect();
    if peers.is_empty() || request.providers.len() > 8 {
        bail!("no eligible compute peers");
    }
    let spec = Spec {
        policy: engine
            .config
            .registry
            .as_ref()
            .map(|p| p.id())
            .transpose()?
            .unwrap_or_default(),
        verification: 1,
        strategy: dainet_protocol::runtime::strategy(&request)?,
        job: request.job_id.clone(),
        model: request.model_root.clone(),
        input: dainet_protocol::runtime::input_commitment(&request),
        tokens: request.max_tokens,
        budget: request.max_budget,
        deadline: work::now()? + engine.config.resources.max_seconds as u64,
    };
    spec.validate(work::now()?)?;
    let budget =
        engine.reserve_credits(&spec.job, &request.budget_parent, u64::from(spec.tokens))?;
    let signed = {
        let mut jobs = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?;
        jobs.create(&spec, "requester")?;
        jobs.set(&spec.job, "ADVERTISED")?;
        jobs.sign(&engine.identity, 3, spec.deadline, &spec)?
    };
    let mut cancelled = engine.token(&spec.job)?;
    let mut paused = engine.paused.subscribe();
    let (sender, receiver) = mpsc::channel(8);
    engine.metrics.active.fetch_add(1, Ordering::Relaxed);
    tokio::spawn(async move {
        let _budget = budget;
        let active = Arc::new(Mutex::new(None::<String>));
        let start = Instant::now();
        let action = execute(
            &engine,
            &request,
            &spec,
            &signed,
            peers,
            &sender,
            active.clone(),
        );
        let result = tokio::select! {_ = cancelled.wait_for(|v|*v)=>Err(anyhow::anyhow!("cancelled")),_=paused.wait_for(|v|*v)=>Err(anyhow::anyhow!("paused")),_=sender.closed()=>Err(anyhow::anyhow!("disconnected")),value=tokio::time::timeout(Duration::from_secs(engine.config.resources.max_seconds as u64),action)=>value.unwrap_or_else(|_|Err(anyhow::anyhow!("deadline")))};
        match result {
            Ok((settlement, input_tokens)) => {
                engine.metrics.completed.fetch_add(1, Ordering::Relaxed);
                let _ = tokio::time::timeout(
                    Duration::from_secs(3),
                    sender.send(Event {
                        version: 1,
                        job_id: spec.job.clone(),
                        kind: 2,
                        generated_tokens: spec.tokens,
                        input_tokens,
                        elapsed_ms: start.elapsed().as_millis() as u64,
                        receipt: settlement.encode_to_vec(),
                        ..Default::default()
                    }),
                )
                .await;
            }
            Err(_) => {
                let peer = active.lock().ok().and_then(|p| p.clone());
                if let Some(peer) = peer {
                    let _ = cancel(&engine, &peer, &spec.job).await;
                }
                let _ = engine.jobs.lock().map(|mut j| j.set(&spec.job, "FAILED"));
                engine.metrics.failed.fetch_add(1, Ordering::Relaxed);
                let _ = sender.try_send(Event {
                    version: 1,
                    job_id: spec.job.clone(),
                    kind: 3,
                    error: "community_job_failed_or_cancelled".into(),
                    ..Default::default()
                });
            }
        }
        engine.metrics.active.fetch_sub(1, Ordering::Relaxed);
        engine.forget(&spec.job);
    });
    Ok(receiver)
}
async fn rpc(
    engine: &Engine,
    peer: &str,
    operation: u32,
    id: &str,
    offset: u64,
    data: Vec<u8>,
) -> Result<Vec<u8>> {
    let response = engine
        .network
        .as_ref()
        .context("network disabled")?
        .transfer(Rpc {
            operation,
            id: id.into(),
            offset,
            data,
            peer: peer.into(),
            ..Default::default()
        })
        .await?;
    if !response.error.is_empty() {
        bail!("peer work request rejected");
    }
    Ok(response.data)
}
async fn execute(
    engine: &Engine,
    request: &Request,
    spec: &Spec,
    signed: &[u8],
    peers: Vec<dainet_p2p::PeerStatus>,
    sender: &mpsc::Sender<Event>,
    active: Arc<Mutex<Option<String>>>,
) -> Result<(Settlement, u32)> {
    let attempts = futures::future::join_all(peers.into_iter().map(|peer| async move {
        let bytes = rpc(engine, &peer.peer_id, 30, &spec.job, 0, signed.to_vec()).await?;
        let verified = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .accept(&bytes, 4, work::now()?)?;
        let offer: Offer = work::decode(&verified.body().payload)?;
        if dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&verified.body().issuer)))?
            .to_string()
            != peer.peer_id
            || offer.request != work::hash(signed)
            || offer.price != u64::from(spec.tokens)
            || offer.price > spec.budget
            || offer.expires != verified.body().expires_at
            || offer.expires > spec.deadline
            || offer.memory < 536870912
        {
            bail!("invalid signed offer");
        }
        let reliability =
            engine.reputation_report(&peer.node_id)?.dimensions["reservation_completion"].score;
        Ok(Candidate {
            reliability: (reliability * 1000.) as u32,
            peer: peer.peer_id,
            bytes,
            price: offer.price,
            latency: peer.latency_ms,
        })
    }))
    .await;
    let mut offers = attempts
        .into_iter()
        .filter_map(Result::ok)
        .collect::<Vec<_>>();
    offers.sort_by(|a, b| {
        (
            a.price,
            std::cmp::Reverse(a.reliability),
            a.latency,
            &a.peer,
        )
            .cmp(&(
                b.price,
                std::cmp::Reverse(b.reliability),
                b.latency,
                &b.peer,
            ))
    });
    let mut emitted = 0;
    for (attempt, candidate) in offers.into_iter().take(3).enumerate() {
        {
            let mut jobs = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("journal lock"))?;
            if attempt > 0 {
                jobs.set(&spec.job, "ADVERTISED")?;
            }
            jobs.set(&spec.job, "OFFERED")?;
            jobs.set(&spec.job, "RESERVED")?;
        }
        *active
            .lock()
            .map_err(|_| anyhow::anyhow!("active route lock"))? = Some(candidate.peer.clone());
        match candidate_run(
            engine,
            request,
            spec,
            signed,
            &candidate,
            sender,
            &mut emitted,
        )
        .await
        {
            Ok(value) => return Ok(value),
            Err(_) => {
                engine.quarantine(&candidate.peer);
                let _ = cancel(engine, &candidate.peer, &spec.job).await;
                if emitted > 0 {
                    bail!("provider lost after streaming began");
                }
            }
        }
    }
    bail!("no provider completed the job")
}
async fn candidate_run(
    engine: &Engine,
    request: &Request,
    spec: &Spec,
    signed: &[u8],
    candidate: &Candidate,
    sender: &mpsc::Sender<Event>,
    emitted: &mut u32,
) -> Result<(Settlement, u32)> {
    let accept = Acceptance {
        request: signed.to_vec(),
        offer: candidate.bytes.clone(),
        prompt: request.prompt.clone(),
        stage_input: request.stage_input.clone(),
        assistant_prefix: request.assistant_prefix.clone(),
    };
    let bytes = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .sign(&engine.identity, 5, spec.deadline, &accept)?;
    rpc(engine, &candidate.peer, 31, &spec.job, 0, bytes).await?;
    engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .set(&spec.job, "RUNNING")?;
    let mut events = vec![];
    let mut size = 0;
    loop {
        let bytes = rpc(
            engine,
            &candidate.peer,
            32,
            &spec.job,
            events.len() as u64,
            signed.to_vec(),
        )
        .await?;
        let poll: Poll = work::decode(&bytes)?;
        if poll.events.len() > 8 || !matches!(poll.state.as_str(), "RUNNING" | "VERIFYING") {
            bail!("provider failed");
        }
        for event in poll.events {
            size += event.encoded_len();
            if size > 65536
                || event.kind != 1
                || event.version != 1
                || event.job_id != spec.job
                || event.generated_tokens != events.len() as u32 + 1
                || event.generated_tokens > spec.tokens
                || !event.receipt.is_empty()
            {
                bail!("invalid execution stream");
            }
            if spec.strategy == "stage1" {
                let input = dainet_protocol::runtime::StageInput::parse(&request.stage_input)?;
                if event.activation.len()
                    != (event.input_tokens as usize + input.generated.len() / 4) * 128
                    || !(1..=64).contains(&event.input_tokens)
                    || event
                        .activation
                        .chunks_exact(4)
                        .any(|v| !f32::from_le_bytes(v.try_into().unwrap()).is_finite())
                    || event.activation.is_empty()
                    || event.activation.len() > 8192
                    || event.activation.len() % 128 != 0
                    || !event.text.is_empty()
                {
                    bail!("invalid stage activation");
                }
            } else if !event.activation.is_empty() {
                bail!("unexpected activation");
            }
            if spec.strategy == "stage2" && event.token_id >= 16 {
                bail!("stage token outside fixed vocabulary");
            }
            events.push(event.clone());
            sender
                .send(event)
                .await
                .map_err(|_| anyhow::anyhow!("request cancelled"))?;
            *emitted += 1;
        }
        if !poll.receipt.is_empty() && events.len() == spec.tokens as usize {
            let verified = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("journal lock"))?
                .accept(&poll.receipt, 6, work::now()?)?;
            let receipt = work::receipt(&poll.receipt)?;
            let input_tokens = events.first().map(|e| e.input_tokens).unwrap_or(0);
            if !(1..=512).contains(&input_tokens)
                || events.iter().any(|e| e.input_tokens != input_tokens)
            {
                bail!("inconsistent prompt token accounting");
            }
            if dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&verified.body().issuer)))?
                .to_string()
                != candidate.peer
                || receipt.policy != spec.policy
                || receipt.pricing_version != 2
                || receipt.job != spec.job
                || receipt.model != spec.model
                || receipt.requester != engine.identity.public_key()
                || receipt.input != spec.input
                || receipt.output
                    != work::hash(
                        &Poll {
                            events,
                            ..Default::default()
                        }
                        .encode_to_vec(),
                    )
                || receipt.offer != work::hash(&candidate.bytes)
                || receipt.units != spec.tokens
                || receipt.price != candidate.price
            {
                bail!("receipt does not bind verified stream and offer");
            }
            let ack = {
                let mut jobs = engine
                    .jobs
                    .lock()
                    .map_err(|_| anyhow::anyhow!("journal lock"))?;
                jobs.set(&spec.job, "VERIFYING")?;
                let ack = jobs.sign(
                    &engine.identity,
                    7,
                    work::now()? + 86400,
                    &Ack {
                        job: spec.job.clone(),
                        receipt: work::hash(&poll.receipt),
                    },
                )?;
                jobs.save_receipt(&poll.receipt, &ack)?;
                jobs.set(&spec.job, "SETTLED")?;
                ack
            };
            let notify_engine = engine.clone();
            let notify_peer = candidate.peer.clone();
            let notify_job = spec.job.clone();
            let notify_ack = ack.clone();
            tokio::spawn(async move {
                let _ = rpc(&notify_engine, &notify_peer, 34, &notify_job, 0, notify_ack).await;
            });
            return Ok((
                Settlement {
                    receipt: poll.receipt,
                    ack,
                },
                input_tokens,
            ));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
async fn cancel(engine: &Engine, peer: &str, id: &str) -> Result<()> {
    let signed = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .sign(
            &engine.identity,
            8,
            work::now()? + 5,
            &Ack {
                job: id.into(),
                receipt: vec![],
            },
        )?;
    rpc(engine, peer, 33, id, 0, signed).await?;
    Ok(())
}
