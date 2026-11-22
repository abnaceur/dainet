use anyhow::{bail, Context, Result};
use dainet_api::Config;
use dainet_protocol::runtime::{Event, Request};
use prost::Message;
use std::sync::Mutex;
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    net::UnixStream,
    sync::{mpsc, watch, Semaphore},
};
mod capacity;
#[derive(Default)]
pub struct Metrics {
    pub completed: AtomicU64,
    pub failed: AtomicU64,
    pub active: AtomicU64,
}
#[derive(Clone)]
pub struct Engine {
    pub repair: Arc<Mutex<crate::replication::State>>,
    pub transfers: Arc<Mutex<std::collections::HashMap<Vec<u8>, crate::public_transfer::Session>>>,
    pub custody: Arc<Mutex<std::collections::HashMap<Vec<u8>, crate::public_custody::Session>>>,
    pub reputation: Arc<Mutex<dainet_reputation::Reputation>>,
    pub ledger: Option<Arc<Mutex<dainet_accounting::credits::Ledger>>>,
    pub credit_seen: Arc<Mutex<std::collections::HashSet<Vec<u8>>>>,
    pub config: Arc<Config>,
    pub paused: watch::Sender<bool>,
    pub metrics: Arc<Metrics>,
    capacity: Arc<Semaphore>,
    pub registry: Option<Arc<Mutex<dainet_registry::Registry>>>,
    pub store: Arc<Mutex<dainet_store::Store>>,
    node_id: String,
    pub identity: Arc<dainet_identity::Identity>,
    pub jobs: Arc<Mutex<dainet_scheduler::Journal>>,
    pub network: Option<dainet_p2p::Handle>,
    cancellations: Arc<Mutex<std::collections::HashMap<String, watch::Sender<bool>>>>,
    quarantine: Arc<Mutex<std::collections::HashMap<String, std::time::Instant>>>,
}
impl Engine {
    pub fn new(
        config: Config,
        registry: Option<Arc<Mutex<dainet_registry::Registry>>>,
        store: Arc<Mutex<dainet_store::Store>>,
        identity: dainet_identity::Identity,
        network: Option<dainet_p2p::Handle>,
    ) -> Result<Self> {
        let (paused, _) = watch::channel(false);
        let mut jobs = dainet_scheduler::Journal::open(&config.data_dir.join("jobs.sqlite3"))?;
        jobs.configure_local_history(&identity, dainet_scheduler::now()?)?;
        jobs.recover()?;
        jobs.archive_local_jobs(&identity, dainet_scheduler::now()?)?;
        let reputation = Arc::new(Mutex::new(dainet_reputation::Reputation::open(
            &config.data_dir.join("reputation.sqlite3"),
        )?));
        let node_id = identity.node_id();
        let ledger = config
            .registry
            .clone()
            .map(|policy| {
                dainet_accounting::credits::Ledger::open(
                    &config.data_dir.join("credits.sqlite3"),
                    policy,
                )
                .map(|v| Arc::new(Mutex::new(v)))
            })
            .transpose()?;
        Ok(Self {
            repair: Arc::new(Mutex::new(crate::replication::State::default())),
            transfers: Arc::new(Mutex::new(std::collections::HashMap::new())),
            custody: Arc::new(Mutex::new(std::collections::HashMap::new())),
            reputation,
            ledger,
            credit_seen: Arc::new(Mutex::new(std::collections::HashSet::new())),
            config: Arc::new(config),
            paused,
            metrics: Arc::new(Metrics::default()),
            capacity: Arc::new(Semaphore::new(1)),
            registry,
            store,
            node_id,
            identity: Arc::new(identity),
            network,
            jobs: Arc::new(Mutex::new(jobs)),
            cancellations: Arc::new(Mutex::new(std::collections::HashMap::new())),
            quarantine: Arc::new(Mutex::new(std::collections::HashMap::new())),
        })
    }
    pub fn eligible(&self, peer: &str) -> bool {
        self.quarantine.lock().is_ok_and(|map| {
            map.get(peer)
                .is_none_or(|until| *until <= std::time::Instant::now())
        })
    }
    pub fn quarantine(&self, peer: &str) {
        if let Ok(mut map) = self.quarantine.lock() {
            map.retain(|_, until| *until > std::time::Instant::now());
            if map.len() < 64 {
                map.insert(
                    peer.into(),
                    std::time::Instant::now() + Duration::from_secs(30),
                );
            }
        }
    }
    pub fn token(&self, id: &str) -> Result<watch::Receiver<bool>> {
        let mut map = self
            .cancellations
            .lock()
            .map_err(|_| anyhow::anyhow!("cancellation lock"))?;
        if map.len() >= 64 && !map.contains_key(id) {
            bail!("active job limit");
        }
        Ok(map
            .entry(id.into())
            .or_insert_with(|| watch::channel(false).0)
            .subscribe())
    }
    pub fn cancel(&self, id: &str) -> Result<()> {
        let mut jobs = self
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("job journal lock"))?;
        let state = jobs.get(id)?.state;
        if matches!(
            state.as_str(),
            "SETTLED" | "FAILED" | "CANCELLED" | "EXPIRED" | "DISPUTED"
        ) {
            return Ok(());
        }
        jobs.set(id, "CANCELLED")?;
        if let Some(sender) = self
            .cancellations
            .lock()
            .map_err(|_| anyhow::anyhow!("cancellation lock"))?
            .get(id)
        {
            sender.send_replace(true);
        }
        Ok(())
    }
    pub fn forget(&self, id: &str) {
        if let Ok(mut map) = self.cancellations.lock() {
            map.remove(id);
        }
    }
    /// Advisory only: local submission still checks admission and acquires the
    /// runtime lease. Losing capacity after this check never authorizes spending.
    pub fn local_available(&self, root: &str) -> bool {
        let check = || -> Result<bool> {
            if *self.paused.borrow()
                || !self.config.resources.enabled
                || self.capacity.available_permits() == 0
                || !std::path::Path::new("/run/dainet-runtime/broker.sock").exists()
            {
                return Ok(false);
            }
            let model = dainet_store::manifest::verify(
                &self
                    .store
                    .lock()
                    .map_err(|_| anyhow::anyhow!("store lock"))?
                    .manifest(root)?,
            )?;
            let hardware = dainet_resource_agent::detect()?;
            if self.config.resources.pause_on_battery && hardware.on_battery {
                return Ok(false);
            }
            self.config.resources.reserve(
                hardware.available_ram_bytes,
                0,
                0,
                model.minimum_ram.max(64 * 1024 * 1024),
                dainet_scheduler::now()?,
            )?;
            let admitted = if let Some(registry) = &self.registry {
                registry
                    .lock()
                    .map_err(|_| anyhow::anyhow!("registry lock"))?
                    .status(&model, dainet_scheduler::now()?)?
                    .state
                    == "admitted"
            } else {
                self.config
                    .gateway
                    .as_ref()
                    .is_some_and(|g| g.local_models.iter().any(|id| id == root))
            };
            if !admitted {
                return Ok(false);
            }
            if model.runtime == "smollm2-135m-instruct-cuda-v1"
                && (self.config.resources.gpu_uuids.is_empty()
                    || !std::path::Path::new("/opt/dainet/runtime/cuda-venv/bin/python3").is_file())
            {
                return Ok(false);
            }
            dainet_store::verify_execution(&self.config.cache_dir, &model, 0)?;
            Ok(true)
        };
        check().unwrap_or(false)
    }
    pub async fn submit(&self, mut request: Request) -> Result<mpsc::Receiver<Event>> {
        if request.job_id.is_empty() {
            request.job_id = dainet_scheduler::id();
        }
        if !dainet_scheduler::valid_id(&request.job_id) {
            bail!("invalid job id");
        }
        if request.purpose != 0 {
            return self.local(request).await;
        }
        if matches!(request.mode.as_str(), "pipeline" | "hybrid") {
            return crate::pipeline::submit(self.clone(), request).await;
        }
        if request.mode == "community" {
            return crate::market_client::submit(self.clone(), request).await;
        }
        if !matches!(request.mode.as_str(), "" | "local" | "auto") {
            bail!("unsupported execution mode");
        }
        if request.mode == "auto"
            && (!self.config.resources.enabled
                || !std::path::Path::new("/run/dainet-runtime/broker.sock").exists())
        {
            return crate::market_client::submit(self.clone(), request).await;
        }
        let spec = dainet_scheduler::Spec {
            policy: self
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
            budget: 0,
            deadline: dainet_scheduler::now()? + self.config.resources.max_seconds as u64,
        };
        {
            let mut jobs = self
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("job journal lock"))?;
            jobs.archive_local_jobs(&self.identity, dainet_scheduler::now()?)?;
            jobs.create(&spec, "local")?;
            for state in ["ADVERTISED", "OFFERED", "RESERVED"] {
                jobs.set(&spec.job, state)?;
            }
        }
        let mut events = match self.local(request).await {
            Ok(events) => events,
            Err(error) => {
                let _ = self.jobs.lock().map(|mut j| j.set(&spec.job, "FAILED"));
                return Err(error);
            }
        };
        self.jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("job journal lock"))?
            .set(&spec.job, "RUNNING")?;
        let (sender, receiver) = mpsc::channel(8);
        let jobs = self.jobs.clone();
        tokio::spawn(async move {
            let mut complete = false;
            loop {
                let event = tokio::select! {_=sender.closed()=>break,value=events.recv()=>{let Some(event)=value else{break;};event}};
                let kind = event.kind;
                if kind == 2 {
                    if let Ok(mut journal) = jobs.lock() {
                        if journal
                            .set(&spec.job, "VERIFYING")
                            .and_then(|_| journal.set(&spec.job, "SETTLED"))
                            .is_ok()
                        {
                            complete = true;
                        }
                    }
                }
                if kind == 2 && !complete {
                    let _ = sender
                        .send(Event {
                            version: 1,
                            job_id: spec.job.clone(),
                            kind: 3,
                            error: "job_cancelled_before_completion".into(),
                            ..Default::default()
                        })
                        .await;
                    break;
                }
                if !matches!(
                    tokio::time::timeout(Duration::from_secs(3), sender.send(event)).await,
                    Ok(Ok(()))
                ) || kind == 2
                    || kind == 3
                {
                    break;
                }
            }
            if !complete {
                let _ = jobs.lock().map(|mut j| j.set(&spec.job, "FAILED"));
            }
        });
        Ok(receiver)
    }
    pub(crate) fn content_capacity(&self) -> Result<tokio::sync::OwnedSemaphorePermit> {
        self.capacity
            .clone()
            .try_acquire_owned()
            .map_err(|_| anyhow::anyhow!("node work capacity busy"))
    }
    pub(crate) async fn wait_content_capacity(&self) -> Result<tokio::sync::OwnedSemaphorePermit> {
        capacity::wait(
            self.capacity.clone(),
            self.paused.subscribe(),
            Duration::from_secs(30),
        )
        .await
    }
    pub async fn local(&self, request: Request) -> Result<mpsc::Receiver<Event>> {
        if *self.paused.borrow() || !self.config.resources.enabled {
            bail!("runtime_paused_or_disabled");
        }
        let permit = self
            .capacity
            .clone()
            .try_acquire_owned()
            .map_err(|_| anyhow::anyhow!("runtime_busy"))?;
        self.local_with_capacity(request, permit).await
    }
    pub(crate) async fn local_with_capacity(
        &self,
        mut request: Request,
        permit: tokio::sync::OwnedSemaphorePermit,
    ) -> Result<mpsc::Receiver<Event>> {
        if *self.paused.borrow() || !self.config.resources.enabled {
            bail!("runtime_paused_or_disabled");
        }
        let mut funded_lock = None;
        if matches!(
            request.purpose,
            4 | dainet_protocol::validation::BROKER_PURPOSE
                | dainet_protocol::pipeline::BROKER_PURPOSE
        ) {
            let validation = if request.purpose == dainet_protocol::validation::BROKER_PURPOSE {
                if !self
                    .config
                    .registry
                    .as_ref()
                    .is_some_and(|p| p.allow_validation)
                {
                    bail!("funded validation not enabled by owner");
                }
                Some(dainet_protocol::validation::BrokerRequest::parse(
                    &request,
                    &dainet_reference_execution::runtime_root(),
                )?)
            } else {
                None
            };
            let pipeline = if request.purpose == dainet_protocol::pipeline::BROKER_PURPOSE {
                if self.config.public_pipeline_pricing.is_none() {
                    bail!("funded pipeline not enabled by owner");
                }
                Some(dainet_protocol::pipeline::BrokerRequest::parse(
                    &request,
                    &dainet_reference_execution::runtime_root(),
                )?)
            } else {
                None
            };
            let preparation_deadline = tokio::time::Instant::now() + Duration::from_secs(45);
            let mut prepared = tokio::time::timeout(
                Duration::from_secs(45),
                crate::finality::prepare_funded_runtime(
                    &self.config,
                    self.network.as_ref(),
                    self.identity.public_key(),
                    &request,
                ),
            )
            .await
            .context("funded runtime preparation timeout")??;
            if let Some(mut envelope) = validation {
                envelope.funding = Some(prepared.evidence);
                request.certificate = envelope.encode_to_vec();
            } else {
                let model = dainet_store::manifest::verify(
                    &self
                        .store
                        .lock()
                        .map_err(|_| anyhow::anyhow!("store lock"))?
                        .manifest(&request.model_root)?,
                )?;
                prepared.evidence.model_certificate = tokio::time::timeout_at(
                    preparation_deadline,
                    crate::funded_registry::recover(self, &model, &prepared.registry),
                )
                .await
                .context("funded certificate preparation timeout")??;
                if let Some(mut envelope) = pipeline {
                    envelope.funding = Some(prepared.evidence);
                    request.certificate = envelope.encode_to_vec();
                } else {
                    request.certificate = prepared.evidence.encode_to_vec();
                }
            }
            funded_lock = Some(prepared.broker_lock);
        } else {
            request.certificate.clear();
            if let Some(registry) = &self.registry {
                let model = dainet_store::manifest::verify(
                    &self
                        .store
                        .lock()
                        .map_err(|_| anyhow::anyhow!("store lock"))?
                        .manifest(&request.model_root)?,
                )?;
                let registry = registry
                    .lock()
                    .map_err(|_| anyhow::anyhow!("registry lock"))?;
                let (policy, records) = registry.records_with_policy(&request.model_root)?;
                if request.purpose == 1 {
                    if !policy.allow_validation
                        || !policy.validators.contains(&self.node_id)
                        || model.proposer
                            == hex::decode(self.node_id.trim_start_matches("ed25519:"))?
                    {
                        bail!("validation role not enabled or proposer self-validation");
                    }
                } else if request.purpose == 0 {
                    request.certificate = dainet_registry::Bundle { records }.encode_to_vec();
                    dainet_registry::admitted_certificate(
                        &policy,
                        &model,
                        &request.certificate,
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)?
                            .as_secs(),
                    )?;
                } else {
                    bail!("unsupported runtime purpose");
                }
            } else if request.purpose != 0
                || !self
                    .config
                    .gateway
                    .as_ref()
                    .is_some_and(|g| g.local_models.contains(&request.model_root))
            {
                bail!("model_not_locally_authorized");
            }
        }
        if request.device.is_empty() && request.purpose == 0 {
            let model = dainet_store::manifest::verify(
                &self
                    .store
                    .lock()
                    .map_err(|_| anyhow::anyhow!("store lock"))?
                    .manifest(&request.model_root)?,
            )?;
            if model.runtime == "smollm2-135m-instruct-cuda-v1" {
                request.device = self
                    .config
                    .resources
                    .gpu_devices
                    .first()
                    .filter(|device| self.config.resources.gpu_uuids.contains_key(*device))
                    .context("allocate a GPU before running this CUDA model")?
                    .clone();
            }
        }
        if request.version != 1
            || request
                .prompt
                .len()
                .saturating_add(request.assistant_prefix.len())
                > 4096
            || !(1..=32).contains(&request.max_tokens)
        {
            bail!("invalid_inference_request");
        }
        if request.job_id.is_empty() {
            request.job_id = hex::encode(rand::random::<[u8; 16]>());
        }
        let mut stream = tokio::time::timeout(
            Duration::from_secs(3),
            UnixStream::connect("/run/dainet-runtime/broker.sock"),
        )
        .await??;
        let lease_id =
            dainet_store::manifest::hash("dainet/job-store-lease/v1", request.job_id.as_bytes());
        let now = dainet_scheduler::now()?;
        self.store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?
            .lease(
                &request.model_root,
                &lease_id,
                now + self.config.resources.max_seconds as u64 + 5,
                now,
            )?;
        let lease = JobLease {
            store: self.store.clone(),
            id: lease_id,
        };
        crate::runtime_broker::write(&mut stream, &request).await?;
        let (sender, receiver) = mpsc::channel(8);
        let mut cancelled = self.token(&request.job_id)?;
        let mut paused = self.paused.subscribe();
        let metrics = self.metrics.clone();
        let deadline = self.config.resources.max_seconds as u64 + 5;
        let cancellations = self.cancellations.clone();
        let job_id = request.job_id.clone();
        metrics.active.fetch_add(1, Ordering::Relaxed);
        tokio::spawn(async move {
            let _permit = permit;
            let _lease = lease;
            let result=tokio::time::timeout(Duration::from_secs(deadline),async {
                loop {
                    let event:Event=tokio::select! { _=cancelled.wait_for(|v|*v)=>bail!("job_cancelled"), _=paused.wait_for(|value|*value)=>bail!("runtime_paused"), _=sender.closed()=>bail!("request_cancelled"), value=crate::runtime_broker::read(&mut stream)=>value? };
                    // A first broker frame means admission happened or failed;
                    // ordinary updates can no longer race this proof handoff.
                    drop(funded_lock.take());
                    let kind=event.kind;sender.send(event).await.map_err(|_|anyhow::anyhow!("request_cancelled"))?;
                    if kind==2 {return Ok(());}
                    if kind==3 {bail!("runtime_failed");}
                }
            }).await;
            if matches!(result, Ok(Ok(()))) {
                metrics.completed.fetch_add(1, Ordering::Relaxed);
            } else {
                metrics.failed.fetch_add(1, Ordering::Relaxed);
                let _ = sender.try_send(Event {
                    version: 1,
                    job_id: request.job_id,
                    kind: 3,
                    error: "inference_failed_or_cancelled".into(),
                    ..Default::default()
                });
            }
            metrics.active.fetch_sub(1, Ordering::Relaxed);
            if let Ok(mut map) = cancellations.lock() {
                map.remove(&job_id);
            }
        });
        Ok(receiver)
    }
}

struct JobLease {
    store: Arc<Mutex<dainet_store::Store>>,
    id: String,
}
impl Drop for JobLease {
    fn drop(&mut self) {
        if let Ok(store) = self.store.lock() {
            let _ = store.release_lease(&self.id);
        }
    }
}
