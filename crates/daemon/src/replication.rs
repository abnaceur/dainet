mod public;
use crate::runtime_client::Engine;
use anyhow::{bail, Context, Result};
use dainet_accounting::{
    credits::Object,
    custody::{self, Answer, Challenge, Evidence, Lease},
};
use dainet_scheduler as work;
use dainet_store::{
    manifest,
    rpc::{Request, Response},
};
use prost::Message;
use rand::RngCore;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};
#[derive(Default)]
pub struct State {
    leases: BTreeMap<String, Vec<u8>>,
    known: BTreeMap<String, (String, Vec<u8>)>,
    pending: BTreeMap<String, Instant>,
    public_cursor: BTreeMap<String, usize>,
    pub health: BTreeMap<String, Health>,
}
#[derive(Clone, Serialize, Default)]
pub struct Health {
    pub root: String,
    pub target: u32,
    pub live_replicas: usize,
    pub known_archival_leases: usize,
    pub unverified_domains: usize,
    pub domain_target: u32,
    pub demand_requesters: usize,
    pub repaired_bytes: u64,
    pub successful_challenges: u64,
    pub last_check: u64,
    pub error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advertised_peers: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified_local_copy: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub received_bytes: Option<u64>,
}
fn lock<T>(v: &std::sync::Mutex<T>) -> Result<std::sync::MutexGuard<'_, T>> {
    v.lock()
        .map_err(|_| anyhow::anyhow!("replication state lock"))
}
impl Engine {
    fn repair_model(&self, root: &str) -> Result<manifest::Manifest> {
        if !self.config.replication.enabled
            || !self.config.replication.roots.iter().any(|r| r == root)
            || *self.paused.borrow()
        {
            bail!("replication disabled or paused");
        }
        let model = manifest::verify(&lock(&self.store)?.manifest(root)?)?;
        if lock(self.registry.as_ref().context("registry")?)?
            .status(&model, work::now()?)?
            .state
            != "admitted"
        {
            bail!("replication model not admitted");
        }
        Ok(model)
    }
    pub fn custody_rpc(&self, r: &Request, peer: &str) -> Result<Response> {
        if self.config.mode != "private" {
            bail!("private custody evidence is not public payment authority");
        }
        if !r.path.is_empty() || !r.peer.is_empty() || r.offset != 0 {
            bail!("custody RPC fields");
        }
        let policy = self.config.registry.as_ref().context("registry")?;
        let at = work::now()?;
        if r.operation == 52 {
            if !r.id.is_empty() {
                bail!("custody import ID");
            }
            let object: Object = work::decode(&r.data)?;
            if object.custody.is_none() {
                bail!("custody evidence required");
            }
            let added = lock(self.ledger.as_ref().context("ledger")?)?.ingest(&r.data)?;
            return Ok(Response {
                data: serde_json::to_vec(&serde_json::json!({"inserted":added}))?,
                ..Default::default()
            });
        }
        let model = self.repair_model(&r.id)?;
        if r.operation == 50 && r.data.is_empty() {
            let complete = lock(&self.store)?.inventory(&r.id)?.len() == model.chunks().len();
            if let Some(bytes) = lock(&self.repair)?.leases.get(&r.id).cloned() {
                let (lease, signed) = custody::lease(&bytes, policy)?;
                if signed.body().expires_at > at + 15 && lease.state == u32::from(complete) {
                    return Ok(Response {
                        data: bytes,
                        ..Default::default()
                    });
                }
            }
            let expires = at + self.config.replication.lease_seconds;
            let bytes = lock(&self.jobs)?.sign(
                &self.identity,
                9,
                expires,
                &Lease {
                    root: r.id.clone(),
                    policy: policy.id()?,
                    state: u32::from(complete),
                    domain: self.config.replication.domain.clone(),
                    reward: lock(&self.repair)?
                        .health
                        .get(&r.id)
                        .map(|h| 1 + h.target.saturating_sub(h.live_replicas as u32).min(2))
                        .unwrap_or(1),
                },
            )?;
            if complete {
                lock(&self.store)?.lease(
                    &r.id,
                    &format!("blake3:{}", hex::encode(work::hash(&bytes))),
                    expires,
                    at,
                )?;
            }
            lock(&self.repair)?
                .leases
                .insert(r.id.clone(), bytes.clone());
            return Ok(Response {
                data: bytes,
                ..Default::default()
            });
        }
        if r.operation == 51 {
            let c = lock(&self.jobs)?.accept(&r.data, 10, at)?;
            let witness = dainet_accounting::credits::node(&c.body().issuer);
            if !policy.validators.contains(&witness)
                || dainet_p2p::node_peer(&witness)?.to_string() != peer
                || c.body().issuer == self.identity.public_key()
            {
                bail!("independent custody witness");
            }
            let challenge: Challenge = work::decode(&c.body().payload)?;
            let (lease, signed) = custody::lease(&challenge.lease, policy)?;
            if signed.body().issuer != self.identity.public_key()
                || lease.root != r.id
                || lease.state != 1
                || signed.body().expires_at <= at
                || c.body().issued_at < signed.body().issued_at + 10
                || challenge.nonce.len() != 32
                || !model
                    .chunks()
                    .iter()
                    .any(|v| v.hash == challenge.chunk && challenge.offset < v.size)
            {
                bail!("custody challenge binding");
            }
            let mut sample = lock(&self.store)?.range(&challenge.chunk, challenge.offset)?;
            sample.truncate(256);
            let bytes = lock(&self.jobs)?.sign(
                &self.identity,
                11,
                c.body().expires_at,
                &Answer {
                    challenge: work::hash(&r.data),
                    sample,
                },
            )?;
            return Ok(Response {
                data: bytes,
                ..Default::default()
            });
        }
        bail!("custody operation")
    }
    pub fn replication_health(&self) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec(&lock(&self.repair)?.health)?)
    }
    async fn repair_call(
        &self,
        peer: &str,
        operation: u32,
        root: &str,
        offset: u64,
        data: Vec<u8>,
    ) -> Result<Response> {
        let r = Request {
            operation,
            id: root.into(),
            offset,
            data,
            ..Default::default()
        };
        let reply = if peer == self.identity.node_id() {
            self.custody_rpc(&r, "")?
        } else {
            self.network
                .as_ref()
                .context("network")?
                .transfer(Request {
                    peer: peer.into(),
                    ..r
                })
                .await
                .map_err(anyhow::Error::msg)?
        };
        if !reply.error.is_empty() {
            bail!("{}", reply.error);
        }
        Ok(reply)
    }
    async fn repair_limits(&self) -> Result<()> {
        let policy = &self.config.resources;
        if *self.paused.borrow()
            || !policy.permits_time(work::now()?)?
            || policy.pause_on_battery && dainet_resource_agent::detect()?.on_battery
        {
            bail!("repair paused by owner policy");
        }
        if policy.idle_only && !crate::runtime_hardware::idle().await? {
            bail!("repair requires idle host");
        }
        let disk = rustix::fs::statvfs(&self.config.cache_dir)?;
        if u128::from(disk.f_bavail) * u128::from(disk.f_frsize)
            < u128::from(policy.minimum_disk_bytes)
                + u128::from(self.config.replication.max_cycle_bytes)
        {
            bail!("repair minimum free disk");
        }
        Ok(())
    }
    async fn repair_cycle(&self, root: &str) -> Result<()> {
        if self.config.mode != "private" {
            return self.public_repair_cycle(root).await;
        }
        self.repair_limits().await?;
        let model = self.repair_model(root)?;
        let at = work::now()?;
        let network = self.network.as_ref().context("network")?;
        let policy = self.config.registry.as_ref().context("registry")?;
        let self_node = self.identity.node_id();
        let peers: Vec<_> = network
            .snapshot()
            .peers
            .into_iter()
            .filter(|p| p.connected && p.signed_record_fresh && !p.banned)
            .collect();
        let mut candidates = BTreeMap::<String, (String, Vec<u8>, Lease)>::new();
        let own = self.repair_call(&self_node, 50, root, 0, vec![]).await?;
        let (own_lease, _) = custody::lease(&own.data, policy)?;
        candidates.insert(self_node.clone(), (self_node.clone(), own.data, own_lease));
        for p in &peers {
            if let Ok(reply) = self.repair_call(&p.peer_id, 50, root, 0, vec![]).await {
                if let Ok((lease, signed)) = custody::lease(&reply.data, policy) {
                    if lease.root == root
                        && signed.body().expires_at > at
                        && dainet_accounting::credits::node(&signed.body().issuer) == p.node_id
                    {
                        candidates
                            .insert(p.node_id.clone(), (p.peer_id.clone(), reply.data, lease));
                    }
                }
            }
        }
        let live = candidates.values().filter(|(_, _, l)| l.state == 1).count();
        self.refresh_credits()?;
        let demand = lock(self.ledger.as_ref().context("ledger")?)?.demand(root, at)?;
        let target = self.config.replication.target(demand);
        {
            let mut state = lock(&self.repair)?;
            for (node, (_, bytes, lease)) in &candidates {
                if lease.state == 1 {
                    state
                        .known
                        .insert(format!("{root}{node}"), (root.into(), bytes.clone()));
                }
            }
            state.known.retain(|_, (_, bytes)| {
                custody::lease(bytes, policy).is_ok_and(|(_, signed)| signed.body().expires_at > at)
            });
            let archival = state.known.values().filter(|(r, _)| r == root).count();
            let health = state.health.entry(root.into()).or_default();
            health.root = root.into();
            health.target = target;
            health.live_replicas = live;
            health.known_archival_leases = archival;
            health.unverified_domains = candidates
                .values()
                .filter(|(_, _, l)| l.state == 1 && l.domain != "unknown")
                .map(|(_, _, l)| l.domain.clone())
                .collect::<BTreeSet<_>>()
                .len();
            health.domain_target = self.config.replication.minimum_domains;
            health.demand_requesters = demand;
            health.last_check = at;
            health.error.clear();
        }
        if live < target as usize && candidates[&self_node].2.state == 0 {
            let known_domains: BTreeSet<_> = candidates
                .values()
                .filter(|(_, _, l)| l.state == 1 && l.domain != "unknown")
                .map(|(_, _, l)| l.domain.as_str())
                .collect();
            let mut ranked: Vec<_> = candidates
                .iter()
                .filter(|(_, (_, _, l))| l.state == 0)
                .map(|(id, (_, _, lease))| {
                    (
                        (
                            if lease.domain == "unknown" {
                                2
                            } else if known_domains.contains(lease.domain.as_str()) {
                                1
                            } else {
                                0
                            },
                            work::hash(format!("{root}{id}").as_bytes()),
                        ),
                        id,
                    )
                })
                .collect();
            ranked.sort();
            let rank = ranked
                .iter()
                .position(|(_, id)| *id == &self_node)
                .context("repair rank")?;
            let elapsed = lock(&self.repair)?
                .pending
                .entry(root.into())
                .or_insert_with(Instant::now)
                .elapsed();
            if rank < (target as usize - live)
                && elapsed
                    >= Duration::from_secs(
                        5 + rank as u64 * 5 + u64::from(self.identity.public_key()[0] % 4),
                    )
            {
                self.fetch_repair(&model, &peers).await?;
                lock(&self.repair)?.leases.remove(root);
            }
        } else {
            lock(&self.repair)?.pending.remove(root);
        }
        if policy.validators.contains(&self_node) {
            for (node, (peer, bytes, l)) in candidates
                .iter()
                .filter(|(_, (_, _, l))| l.state == 1)
                .take(target as usize)
            {
                if node != &self_node
                    && l.state == 1
                    && self.probe_custody(&model, peer, bytes).await.is_ok()
                {
                    lock(&self.repair)?
                        .health
                        .entry(root.into())
                        .or_default()
                        .successful_challenges += 1;
                }
            }
        }
        Ok(())
    }
    async fn fetch_repair(
        &self,
        model: &manifest::Manifest,
        peers: &[dainet_p2p::PeerStatus],
    ) -> Result<()> {
        let root = model.id()?;
        let at = work::now()?;
        let lease = format!(
            "blake3:{}",
            hex::encode(work::hash(format!("repair{root}{at}").as_bytes()))
        );
        lock(&self.store)?.lease(&root, &lease, at + 120, at)?;
        let mut copied = 0u64;
        for chunk in model.chunks() {
            if *self.paused.borrow() {
                bail!("repair paused");
            }
            let mut offset = lock(&self.store)?.offset(&chunk.hash)?;
            while offset < chunk.size && copied < self.config.replication.max_cycle_bytes {
                self.repair_limits().await?;
                if *self.paused.borrow() {
                    bail!("repair paused");
                }
                let mut received = false;
                for peer in peers.iter().filter(|p| p.model_roots.contains(&root)) {
                    if let Ok(reply) = self
                        .repair_call(&peer.peer_id, 2, &chunk.hash, offset, vec![])
                        .await
                    {
                        if reply.data.is_empty() {
                            continue;
                        }
                        let data = &reply.data[..reply
                            .data
                            .len()
                            .min((self.config.replication.max_cycle_bytes - copied) as usize)];
                        let size = data.len() as u64;
                        if let Ok(next) = lock(&self.store)?.append(&chunk.hash, offset, data) {
                            offset = next;
                            copied += size;
                            received = true;
                            break;
                        }
                        offset = lock(&self.store)?.offset(&chunk.hash)?;
                    }
                }
                if !received {
                    bail!("repair providers unavailable; verified partial retained");
                }
            }
            if copied >= self.config.replication.max_cycle_bytes {
                break;
            }
        }
        lock(&self.repair)?
            .health
            .entry(root)
            .or_default()
            .repaired_bytes += copied;
        Ok(())
    }
    async fn probe_custody(
        &self,
        model: &manifest::Manifest,
        peer: &str,
        lease: &[u8],
    ) -> Result<()> {
        let policy = self.config.registry.as_ref().context("policy")?;
        let at = work::now()?;
        let (_, l) = custody::lease(lease, policy)?;
        if at < l.body().issued_at + 10 {
            bail!("lease too young");
        }
        let mut nonce = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut nonce);
        let chunks = model.chunks();
        let chunk = &chunks[u64::from_le_bytes(nonce[..8].try_into()?) as usize % chunks.len()];
        let offset = u64::from_le_bytes(nonce[8..16].try_into()?) % chunk.size;
        let mut expected = lock(&self.store)?.range(&chunk.hash, offset)?;
        expected.truncate(256);
        let challenge = lock(&self.jobs)?.sign(
            &self.identity,
            10,
            at + 15,
            &Challenge {
                lease: lease.into(),
                chunk: chunk.hash.clone(),
                offset,
                nonce: nonce.to_vec(),
            },
        )?;
        let response = self
            .repair_call(peer, 51, &model.id()?, 0, challenge.clone())
            .await?;
        let a = work::archived(&response.data, 11)?;
        let answer: Answer = work::decode(&a.body().payload)?;
        if answer.sample != expected || answer.challenge != work::hash(&challenge) {
            bail!("custody sample mismatch");
        }
        let acknowledgment = lock(&self.jobs)?.sign(
            &self.identity,
            12,
            at + 15,
            &work::Ack {
                job: custody::id(&challenge, policy)?,
                receipt: work::hash(&response.data),
            },
        )?;
        let object = Object {
            work: None,
            grant: None,
            custody: Some(Evidence {
                challenge,
                answer: response.data,
                acknowledgment,
            }),
        }
        .encode_to_vec();
        lock(self.ledger.as_ref().context("ledger")?)?.ingest(&object)?;
        self.repair_call(peer, 52, "", 0, object).await?;
        Ok(())
    }
}
pub fn start(engine: Engine) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(
            engine.config.replication.interval_seconds,
        ));
        let mut index = 0;
        loop {
            tick.tick().await;
            if !engine.config.replication.enabled
                || engine.config.replication.roots.is_empty()
                || *engine.paused.borrow()
            {
                continue;
            }
            let root =
                &engine.config.replication.roots[index % engine.config.replication.roots.len()];
            index += 1;
            let result = tokio::time::timeout(
                Duration::from_secs(if engine.config.mode == "private" {
                    30
                } else {
                    u64::from(engine.config.resources.max_seconds).min(30)
                }),
                engine.repair_cycle(root),
            )
            .await;
            let error = match result {
                Ok(Ok(())) => continue,
                Ok(Err(e)) => e.to_string(),
                Err(_) => "repair cycle deadline".into(),
            };
            if let Ok(mut state) = engine.repair.lock() {
                state.health.entry(root.clone()).or_default().error = error;
            }
        }
    })
}
