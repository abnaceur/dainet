use crate::runtime_client::Engine;
use anyhow::{bail, Context, Result};
use dainet_p2p::ExecutionRequest;
use dainet_protocol::runtime::{Event, Request as Runtime};
use dainet_scheduler::{self as work, Acceptance, Offer, Poll, Receipt, Settlement, Spec};
use dainet_store::rpc::{Request, Response};
use prost::Message;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::sync::mpsc;
#[derive(Default)]
struct Output {
    events: Vec<Event>,
    receipt: Vec<u8>,
    failed: bool,
    done: bool,
}
struct Session {
    spec: Spec,
    request: Vec<u8>,
    offer: Vec<u8>,
    requester: Vec<u8>,
    peer: String,
    expires: u64,
    running: bool,
    output: Arc<Mutex<Output>>,
    last_poll: Arc<AtomicU64>,
}
fn authenticated(
    engine: &Engine,
    peer: &str,
    bytes: &[u8],
    kind: u32,
) -> Result<dainet_protocol::VerifiedEnvelope> {
    let value = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .accept(bytes, kind, work::now()?)?;
    if dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&value.body().issuer)))?.to_string()
        != peer
    {
        bail!("work signer does not match authenticated peer");
    }
    Ok(value)
}
pub fn start(
    engine: Engine,
    mut incoming: mpsc::Receiver<ExecutionRequest>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut sessions = HashMap::new();
        let mut errors = 0u64;
        let mut public = tokio::task::JoinSet::new();
        let mut observed = 0u64;
        let mut tick = tokio::time::interval(Duration::from_millis(500));
        loop {
            tokio::select! {
             next=incoming.recv()=>{
                let Some(next)=next else{break;};
                if next.reply.is_closed() { continue; }
                if (60..=71).contains(&next.request.operation) {
                    if public.len() >= 4 {
                        let _ = next.reply.send(Response { error:"execution_queue_full".into(), ..Default::default() });
                        continue;
                    }
                    let engine = engine.clone();
                    public.spawn(async move {
                        let result = tokio::time::timeout(Duration::from_secs(8),
                            handle_public(&engine,&next.peer,&next.request)).await
                            .map_err(|_| anyhow::anyhow!("public request preparation deadline"))
                            .and_then(|result|result);
                        let error = result.as_ref().err().map(ToString::to_string);
                        let _ = next.reply.send(result.unwrap_or_else(|_|Response{error:"work_unavailable_or_invalid".into(),..Default::default()}));
                        (next.request.operation, error)
                    });
                } else {
                    let result=handle(&engine,&mut sessions,&next.peer,&next.request).await;
                    report_error(&mut errors,next.request.operation,result.as_ref().err().map(ToString::to_string));
                    let _=next.reply.send(result.unwrap_or_else(|_|Response{error:"work_unavailable_or_invalid".into(),..Default::default()}));
                }
             },
             completed=public.join_next(),if !public.is_empty()=>{
                 if let Some(Ok((operation,error)))=completed { report_error(&mut errors,operation,error); }
             },
             _=tick.tick()=>{let at=work::now().unwrap_or(u64::MAX);if at.saturating_sub(observed)>=30 {let _=engine.observe_peers();observed=at;}let mut remove=vec![];for (id,session) in &sessions {
              let (done,failed)=session.output.lock().map(|v|(v.done,v.failed)).unwrap_or((false,true));
              if session.running && !done && !failed && (at>=session.spec.deadline || at.saturating_sub(session.last_poll.load(Ordering::Relaxed))>10){let _=engine.cancel(id);if let Ok(mut out)=session.output.lock(){out.failed=true;}}
              if (!session.running && at>=session.expires) || at>session.spec.deadline.saturating_add(60){let _=engine.jobs.lock().map(|mut j|j.set(id,"EXPIRED"));remove.push(id.clone());}
             }for id in remove {sessions.remove(&id);}}
            }
        }
    })
}
fn report_error(errors: &mut u64, operation: u32, error: Option<String>) {
    if let Some(error) = error {
        *errors = errors.saturating_add(1);
        if errors.is_power_of_two() {
            eprintln!(
                "{}",
                serde_json::json!({"event":"work_rejected","operation":operation,"error":error,"count":errors})
            );
        }
    }
}
async fn handle_public(engine: &Engine, peer: &str, r: &Request) -> Result<Response> {
    if r.operation == dainet_protocol::pipeline::OPERATION {
        return crate::public_pipeline::receive(engine, peer, r).await;
    }
    if r.operation == dainet_protocol::validation::OPERATION {
        return crate::public_validation::receive(engine, peer, r).await;
    }
    if r.operation == dainet_protocol::custody::OPERATION {
        return crate::public_custody::receive(engine, peer, r).await;
    }
    if r.operation == dainet_protocol::transfer::OPERATION {
        return crate::public_transfer::receive(engine, peer, r).await;
    }
    if r.operation == dainet_protocol::public_work::QUOTE_OPERATION {
        return crate::public_quotes::receive(engine, peer, r).await;
    }
    if r.operation == crate::public_dispatch::OPERATION {
        return crate::public_dispatch::receive(engine, peer, r).await;
    }
    if (dainet_protocol::settlement::FIRST_OPERATION..=dainet_protocol::settlement::LAST_OPERATION)
        .contains(&r.operation)
    {
        return settlement_transport(engine, peer, r).await;
    }
    bail!("unsupported public work operation")
}
async fn handle(
    engine: &Engine,
    sessions: &mut HashMap<String, Session>,
    peer: &str,
    r: &Request,
) -> Result<Response> {
    if (60..=71).contains(&r.operation) {
        return handle_public(engine, peer, r).await;
    }
    if engine.config.mode != "private" {
        bail!("private provisional work and credit protocols are disabled on public networks");
    }
    if (50..=52).contains(&r.operation) {
        return engine.custody_rpc(r, peer);
    }
    if (40..=42).contains(&r.operation) {
        return engine.credit_rpc(r);
    }
    if !engine.config.sharing
        || (*engine.paused.borrow() && matches!(r.operation, 30 | 31))
        || !r.path.is_empty()
        || !r.peer.is_empty()
    {
        bail!("compute sharing disabled");
    }
    let at = work::now()?;
    if r.operation == 30 {
        let signed = authenticated(engine, peer, &r.data, 3)?;
        let spec: Spec = work::decode(&signed.body().payload)?;
        spec.validate(at)?;
        if spec.policy
            != engine
                .config
                .registry
                .as_ref()
                .context("registry required")?
                .id()?
        {
            bail!("accounting network policy mismatch");
        }
        if signed.body().expires_at != spec.deadline
            || spec.job != r.id
            || spec.budget < u64::from(spec.tokens)
            || signed.body().issuer == engine.identity.public_key()
        {
            bail!("job commitment or budget");
        }
        if let Some(old) = sessions.get(&spec.job) {
            if old.request == r.data && !old.running && old.expires > at {
                return Ok(Response {
                    data: old.offer.clone(),
                    ..Default::default()
                });
            }
            bail!("job already known");
        }
        if sessions.len() >= 32 {
            bail!("market capacity");
        }
        let memory = {
            let store = engine
                .store
                .lock()
                .map_err(|_| anyhow::anyhow!("store lock"))?;
            let model = dainet_store::manifest::verify(&store.manifest(&spec.model)?)?;
            let registry = engine
                .registry
                .as_ref()
                .context("registry required")?
                .lock()
                .map_err(|_| anyhow::anyhow!("registry lock"))?;
            if registry.status(&model, at)?.state != "admitted" {
                bail!("model not admitted");
            }
            dainet_store::verify_execution(
                &engine.config.cache_dir,
                &model,
                match spec.strategy.as_str() {
                    "stage1" => 1,
                    "stage2" => 2,
                    _ => 0,
                },
            )?;
            model.minimum_ram.max(536870912)
        };
        engine.config.resources.reserve(
            dainet_resource_agent::detect()?.available_ram_bytes,
            0,
            engine.metrics.active.load(Ordering::Relaxed) as u32,
            memory,
            at,
        )?;
        engine.refresh_credits()?;
        let funds = engine
            .ledger
            .as_ref()
            .context("credit ledger")?
            .lock()
            .map_err(|_| anyhow::anyhow!("credit lock"))?
            .balance(&dainet_accounting::credits::node(&signed.body().issuer))?;
        if funds.status != "PROVISIONAL" || funds.available < i64::from(spec.tokens) {
            bail!("requester credit history insufficient; reconcile");
        }
        let expires = (at + 10).min(spec.deadline);
        let offer = Offer {
            request: work::hash(&r.data),
            price: u64::from(spec.tokens),
            expires,
            memory,
        };
        let bytes = {
            let mut jobs = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("journal lock"))?;
            jobs.create(&spec, "provider")?;
            jobs.set(&spec.job, "ADVERTISED")?;
            jobs.set(&spec.job, "OFFERED")?;
            jobs.sign(&engine.identity, 4, expires, &offer)?
        };
        sessions.insert(
            spec.job.clone(),
            Session {
                spec,
                request: r.data.clone(),
                offer: bytes.clone(),
                requester: signed.body().issuer.clone(),
                peer: peer.into(),
                expires,
                running: false,
                output: Arc::new(Mutex::new(Output::default())),
                last_poll: Arc::new(AtomicU64::new(at)),
            },
        );
        return Ok(Response {
            data: bytes,
            ..Default::default()
        });
    }
    let session = sessions.get_mut(&r.id).context("unknown reservation")?;
    if session.peer != peer {
        bail!("reservation belongs to another peer");
    }
    match r.operation {
        31 => {
            let signed = authenticated(engine, peer, &r.data, 5)?;
            let accept: Acceptance = work::decode(&signed.body().payload)?;
            if signed.body().issuer != session.requester
                || accept.request != session.request
                || accept.offer != session.offer
                || accept
                    .prompt
                    .len()
                    .saturating_add(accept.assistant_prefix.len())
                    > 4096
                || dainet_protocol::runtime::input_commitment(&Runtime {
                    prompt: accept.prompt.clone(),
                    assistant_prefix: accept.assistant_prefix.clone(),
                    stage_input: accept.stage_input.clone(),
                    ..Default::default()
                }) != session.spec.input
                || dainet_protocol::runtime::strategy(&Runtime {
                    stage_input: accept.stage_input.clone(),
                    max_tokens: session.spec.tokens,
                    ..Default::default()
                })? != session.spec.strategy
            {
                bail!("reservation binding");
            }
            if session.running {
                return Ok(Response {
                    data: b"running".to_vec(),
                    ..Default::default()
                });
            }
            if at >= session.expires {
                bail!("reservation expired");
            }
            engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("journal lock"))?
                .set(&r.id, "RESERVED")?;
            let result = engine
                .local(Runtime {
                    version: 1,
                    job_id: r.id.clone(),
                    model_root: session.spec.model.clone(),
                    prompt: accept.prompt,
                    assistant_prefix: accept.assistant_prefix,
                    stage_input: accept.stage_input,
                    max_tokens: session.spec.tokens,
                    device: "cpu".into(),
                    ..Default::default()
                })
                .await;
            let receiver = match result {
                Ok(value) => value,
                Err(error) => {
                    let _ = engine.jobs.lock().map(|mut j| j.set(&r.id, "FAILED"));
                    return Err(error);
                }
            };
            engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("journal lock"))?
                .set(&r.id, "RUNNING")?;
            session.running = true;
            session.last_poll.store(at, Ordering::Relaxed);
            supervise(
                engine.clone(),
                session.spec.clone(),
                session.requester.clone(),
                work::hash(&session.offer),
                session.output.clone(),
                receiver,
            );
            Ok(Response {
                data: b"running".to_vec(),
                ..Default::default()
            })
        }
        32 => {
            if r.data != session.request || r.offset > u64::from(session.spec.tokens) {
                bail!("poll binding");
            }
            session.last_poll.store(at, Ordering::Relaxed);
            let out = session
                .output
                .lock()
                .map_err(|_| anyhow::anyhow!("output lock"))?;
            if r.offset > out.events.len() as u64 {
                bail!("poll offset");
            }
            let mut events = vec![];
            let mut size = 0;
            for event in out.events.iter().skip(r.offset as usize).take(8) {
                size += event.encoded_len();
                if size > 32768 {
                    break;
                }
                events.push(event.clone());
            }
            Ok(Response {
                data: Poll {
                    events,
                    receipt: out.receipt.clone(),
                    state: if out.failed {
                        "FAILED"
                    } else if out.done {
                        "VERIFYING"
                    } else {
                        "RUNNING"
                    }
                    .into(),
                }
                .encode_to_vec(),
                ..Default::default()
            })
        }
        33 => {
            let signed = authenticated(engine, peer, &r.data, 8)?;
            let cancel: work::Ack = work::decode(&signed.body().payload)?;
            if cancel.job != r.id || !cancel.receipt.is_empty() {
                bail!("cancel binding");
            }
            engine.cancel(&r.id)?;
            if let Ok(mut out) = session.output.lock() {
                out.failed = true;
            }
            Ok(Response {
                data: b"cancelled".to_vec(),
                ..Default::default()
            })
        }
        34 => {
            let signed = authenticated(engine, peer, &r.data, 7)?;
            if signed.body().issuer != session.requester {
                bail!("acknowledgment issuer");
            }
            let bytes = session
                .output
                .lock()
                .map_err(|_| anyhow::anyhow!("output lock"))?
                .receipt
                .clone();
            let value = Settlement {
                receipt: bytes,
                ack: r.data.clone(),
            };
            let receipt = work::settlement(&value)?;
            if receipt.job != r.id {
                bail!("acknowledgment job");
            }
            let mut jobs = engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("journal lock"))?;
            if !matches!(jobs.get(&r.id)?.state.as_str(), "VERIFYING" | "SETTLED") {
                bail!("job no longer awaiting settlement");
            }
            jobs.save_receipt(&value.receipt, &value.ack)?;
            jobs.set(&r.id, "SETTLED")?;
            Ok(Response {
                data: b"settled-provisionally".to_vec(),
                ..Default::default()
            })
        }
        _ => bail!("unsupported work operation"),
    }
}

pub(crate) async fn settlement_transport(
    engine: &Engine,
    peer: &str,
    request: &Request,
) -> Result<Response> {
    if engine.config.mode == "private"
        || request.offset != 0
        || !request.path.is_empty()
        || !request.peer.is_empty()
    {
        bail!("public settlement transport unavailable");
    }
    let envelope_kind = dainet_protocol::settlement::envelope_kind(request.operation)?;
    let at = work::now()?;
    // Validate all rejectable context before updating the durable replay journal.
    let envelope = dainet_protocol::verify(&request.data, envelope_kind, at)?;
    if dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&envelope.body().issuer)))?
        .to_string()
        != peer
    {
        bail!("settlement signer does not match authenticated peer");
    }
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
    let expected_kind = request.operation - dainet_protocol::settlement::FIRST_OPERATION + 1;
    let artifact = dainet_protocol::settlement::validate(
        &envelope.body().payload,
        expected_kind,
        &profile.network_id,
        fingerprint,
    )?;
    dainet_protocol::settlement::validate_payload(&artifact, &envelope.body().issuer)?;
    if request.id != hex::encode(&artifact.intent) {
        bail!("settlement request intent mismatch");
    }
    if crate::settlement_worker::authorize_inbound(engine, &artifact, &envelope.body().issuer)
        .is_err()
    {
        crate::finality::admit_reservation(
            &engine.config,
            engine.network.as_ref(),
            engine.identity.public_key(),
            crate::finality::ReservationAdmission::Artifact {
                artifact: artifact.clone(),
                issuer: envelope.body().issuer.clone(),
                expires_at: envelope.body().expires_at,
            },
        )
        .await?;
    }
    let at = work::now()?;
    dainet_protocol::verify(&request.data, envelope_kind, at)?;
    crate::settlement_worker::authorize_inbound(engine, &artifact, &envelope.body().issuer)?;
    let closed = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .closed_public_reservation(&artifact.intent)?
        .is_some();
    if !closed {
        crate::finality::watch_reservation(
            &engine.config,
            &engine.identity.public_key(),
            &artifact.payer,
            &artifact.intent,
        )?;
    }
    let accepted = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .accept_settlement(
            &request.data,
            envelope_kind,
            request.operation,
            &artifact.intent,
            &envelope.body().payload,
            at,
        )?;
    Ok(Response {
        data: accepted.id().to_vec(),
        total: request.data.len() as u64,
        ..Default::default()
    })
}
fn supervise(
    engine: Engine,
    spec: Spec,
    requester: Vec<u8>,
    offer: Vec<u8>,
    output: Arc<Mutex<Output>>,
    mut events: mpsc::Receiver<Event>,
) {
    tokio::spawn(async move {
        let result = async {
            let mut count = 0;
            let mut size = 0;
            while let Some(event) = events.recv().await {
                if event.kind == 1 {
                    count += 1;
                    size += event.encoded_len();
                    if count > spec.tokens
                        || size > 65536
                        || event.encoded_len() > 16384
                        || event.generated_tokens != count
                        || event.job_id != spec.job
                    {
                        bail!("remote output bounds");
                    }
                    output
                        .lock()
                        .map_err(|_| anyhow::anyhow!("output lock"))?
                        .events
                        .push(event);
                } else if event.kind == 2 {
                    if count != spec.tokens {
                        bail!("incomplete work");
                    }
                    let tokens = output
                        .lock()
                        .map_err(|_| anyhow::anyhow!("output lock"))?
                        .events
                        .clone();
                    let receipt = Receipt {
                        policy: spec.policy.clone(),
                        job: spec.job.clone(),
                        model: spec.model.clone(),
                        requester,
                        provider: engine.identity.public_key().to_vec(),
                        input: spec.input.clone(),
                        output: work::hash(
                            &Poll {
                                events: tokens,
                                ..Default::default()
                            }
                            .encode_to_vec(),
                        ),
                        offer,
                        units: count,
                        price: u64::from(count),
                        work: if spec.strategy == "whole" {
                            "whole-inference".into()
                        } else {
                            spec.strategy.clone()
                        },
                        pricing_version: 2,
                    };
                    let bytes = {
                        let mut jobs = engine
                            .jobs
                            .lock()
                            .map_err(|_| anyhow::anyhow!("journal lock"))?;
                        jobs.set(&spec.job, "VERIFYING")?;
                        let bytes =
                            jobs.sign(&engine.identity, 6, work::now()? + 86400, &receipt)?;
                        jobs.save_receipt(&bytes, &[])?;
                        bytes
                    };
                    let mut out = output.lock().map_err(|_| anyhow::anyhow!("output lock"))?;
                    out.receipt = bytes;
                    out.done = true;
                    return Ok(());
                } else {
                    bail!("provider runtime failed");
                }
            }
            bail!("provider stream ended")
        }
        .await;
        if result.is_err() {
            if let Ok(mut out) = output.lock() {
                out.failed = true;
            }
            let _ = engine.jobs.lock().map(|mut j| j.set(&spec.job, "FAILED"));
        }
    });
}
