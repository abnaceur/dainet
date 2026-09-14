mod bandwidth;
mod transfer;
use anyhow::{bail, Context, Result};
use dainet_accounting::Journal;
use dainet_identity::Identity;
use futures::StreamExt;
use libp2p::{
    allow_block_list, autonat, connection_limits, identify,
    kad::{
        self,
        store::{MemoryStore, MemoryStoreConfig, RecordStore},
    },
    multiaddr::Protocol,
    noise, ping, request_response,
    swarm::{dial_opts::DialOpts, NetworkBehaviour, SwarmEvent},
    tcp, yamux, Multiaddr, PeerId, StreamProtocol, Transport,
};
use prost::Message;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{mpsc, oneshot, watch};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NetworkMode {
    #[default]
    Private,
    PublicTestnet,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default)]
    pub mode: NetworkMode,
    #[serde(default)]
    pub serve_storage: bool,
    #[serde(default)]
    pub serve_compute: bool,
    pub listen: Vec<String>,
    pub bootstrap: Vec<String>,
    pub allowlist: Vec<String>,
}
impl Settings {
    pub fn validate(&self) -> Result<()> {
        if self.listen.is_empty()
            || self.listen.len() > 4
            || self.bootstrap.len() > 8
            || self.allowlist.is_empty()
            || self.allowlist.len() > 64
        {
            bail!("network requires 1–4 listeners, 0–8 bootstrap addresses and 1–64 invited nodes");
        }
        let allowed = self
            .allowlist
            .iter()
            .map(|s| node_peer(s))
            .collect::<Result<HashSet<_>>>()?;
        for address in &self.listen {
            network_address(self.mode, &address.parse()?, true)?;
        }
        for address in &self.bootstrap {
            let address: Multiaddr = address.parse()?;
            network_address(self.mode, &address, false)?;
            let Some(Protocol::P2p(peer)) = address.iter().last() else {
                bail!("bootstrap address must end in /p2p/PEER_ID");
            };
            if !allowed.contains(&peer) {
                bail!("bootstrap peer is not allowlisted");
            }
        }
        Ok(())
    }
}
fn network_address(mode: NetworkMode, address: &Multiaddr, listener: bool) -> Result<()> {
    let mut parts: Vec<_> = address.iter().collect();
    if matches!(parts.last(), Some(Protocol::P2p(_))) {
        parts.pop();
    }
    if !matches!(
        parts.as_slice(),
        [Protocol::Ip4(_), Protocol::Tcp(_)]
            | [Protocol::Ip6(_), Protocol::Tcp(_)]
            | [Protocol::Ip4(_), Protocol::Udp(_), Protocol::QuicV1]
            | [Protocol::Ip6(_), Protocol::Udp(_), Protocol::QuicV1]
            | [Protocol::Dns4(_), Protocol::Tcp(_)]
            | [Protocol::Dns6(_), Protocol::Tcp(_)]
            | [Protocol::Dns4(_), Protocol::Udp(_), Protocol::QuicV1]
            | [Protocol::Dns6(_), Protocol::Udp(_), Protocol::QuicV1]
    ) {
        bail!("address must specify supported TCP or UDP/QUIC transport");
    }

    match address.iter().next() {
        Some(Protocol::Ip4(ip)) => match mode {
            NetworkMode::Private if ip.is_loopback() || ip.is_private() => {}
            NetworkMode::Private => {
                bail!("private mode only accepts explicit loopback or private IP addresses")
            }
            NetworkMode::PublicTestnet
                if !ip.is_multicast()
                    && !ip.is_broadcast()
                    && (listener || !ip.is_unspecified()) => {}
            NetworkMode::PublicTestnet => bail!("invalid public-testnet IPv4 address"),
        },
        Some(Protocol::Ip6(ip)) => match mode {
            NetworkMode::Private
                if ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00 => {}
            NetworkMode::Private => {
                bail!("private mode only accepts explicit loopback or private IP addresses")
            }
            NetworkMode::PublicTestnet
                if !ip.is_multicast() && (listener || !ip.is_unspecified()) => {}
            NetworkMode::PublicTestnet => bail!("invalid public-testnet IPv6 address"),
        },
        Some(Protocol::Dns4(name)) | Some(Protocol::Dns6(name)) => {
            if mode != NetworkMode::PublicTestnet || listener || name.is_empty() || name.len() > 253 {
                bail!("DNS addresses are dial-only and public-testnet-only");
            }
        }
        _ => bail!("network address must start with IP or DNS4/DNS6"),
    }
    if address.iter().any(|p| {
        !matches!(
            p,
            Protocol::Ip4(_)
                | Protocol::Ip6(_)
                | Protocol::Dns4(_)
                | Protocol::Dns6(_)
                | Protocol::Tcp(_)
                | Protocol::Udp(_)
                | Protocol::QuicV1
                | Protocol::P2p(_)
        )
    }) {
        bail!("unsupported transport address");
    }
    Ok(())
}
pub fn node_peer(node: &str) -> Result<PeerId> {
    let raw = hex::decode(
        node.strip_prefix("ed25519:")
            .context("invalid node ID prefix")?,
    )?;
    if raw.len() != 32 || node != format!("ed25519:{}", hex::encode(&raw)) {
        bail!("noncanonical node ID");
    }
    let public = libp2p::identity::ed25519::PublicKey::try_from_bytes(&raw)?;
    Ok(libp2p::identity::PublicKey::from(public).to_peer_id())
}
#[derive(Clone, PartialEq, Message, Serialize)]
pub struct PeerStatus {
    #[prost(bool, tag = "9")]
    pub compute: bool,
    #[prost(string, tag = "1")]
    pub peer_id: String,
    #[prost(string, tag = "2")]
    pub node_id: String,
    #[prost(bool, tag = "3")]
    pub connected: bool,
    #[prost(bool, tag = "4")]
    pub signed_record_fresh: bool,
    #[prost(uint64, tag = "5")]
    pub latency_ms: u64,
    #[prost(bool, tag = "6")]
    pub banned: bool,
    #[prost(uint64, tag = "7")]
    pub record_sequence: u64,
    #[prost(string, repeated, tag = "8")]
    pub model_roots: Vec<String>,
}
#[derive(Clone, PartialEq, Message, Serialize)]
pub struct Snapshot {
    #[prost(string, tag = "1")]
    pub peer_id: String,
    #[prost(string, repeated, tag = "2")]
    pub listeners: Vec<String>,
    #[prost(message, repeated, tag = "3")]
    pub peers: Vec<PeerStatus>,
}
#[derive(Clone, PartialEq, Message)]
struct Capability {
    #[prost(string, tag = "1")]
    node_id: String,
    #[prost(string, tag = "2")]
    peer_id: String,
    #[prost(string, repeated, tag = "3")]
    addresses: Vec<String>,
    #[prost(bool, tag = "4")]
    sharing: bool,
    #[prost(string, repeated, tag = "5")]
    model_roots: Vec<String>,
}
#[derive(NetworkBehaviour)]
struct Behaviour {
    transfer: request_response::Behaviour<transfer::Codec>,
    kad: kad::Behaviour<MemoryStore>,
    identify: identify::Behaviour,
    ping: ping::Behaviour,
    autonat: autonat::Behaviour,
    limits: connection_limits::Behaviour,
    allowed: allow_block_list::Behaviour<allow_block_list::AllowedPeers>,
}
enum Command {
    Transfer(
        transfer::Request,
        oneshot::Sender<Result<transfer::Response, String>>,
    ),
    Ban(String, bool, oneshot::Sender<Result<(), String>>),
    Stop,
}
#[derive(Clone)]
pub struct Handle {
    commands: mpsc::Sender<Command>,
    state: watch::Receiver<Snapshot>,
}
impl Handle {
    pub fn snapshot(&self) -> Snapshot {
        self.state.borrow().clone()
    }
    pub async fn ban(&self, peer: String, banned: bool) -> Result<()> {
        let (sender, receiver) = oneshot::channel();
        tokio::time::timeout(
            Duration::from_secs(2),
            self.commands.send(Command::Ban(peer, banned, sender)),
        )
        .await??;
        tokio::time::timeout(Duration::from_secs(2), receiver)
            .await??
            .map_err(anyhow::Error::msg)
    }
    pub async fn transfer(&self, request: transfer::Request) -> Result<transfer::Response> {
        let (sender, receiver) = oneshot::channel();
        self.commands
            .try_send(Command::Transfer(request, sender))
            .map_err(|_| anyhow::anyhow!("transfer queue full"))?;
        tokio::time::timeout(Duration::from_secs(2), receiver)
            .await??
            .map_err(anyhow::Error::msg)
    }
    pub async fn stop(&self) {
        let _ = self.commands.send(Command::Stop).await;
    }
}
fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}
fn record_key(peer: &PeerId) -> kad::RecordKey {
    kad::RecordKey::new(&format!("/dainet/cap/v6/{peer}"))
}

pub fn start(
    settings: Settings,
    identity: Identity,
    database: &Path,
    services: LocalServices,
    ingress: u64,
    egress: u64,
) -> Result<(Handle, tokio::task::JoinHandle<Result<()>>)> {
    settings.validate()?;
    if ingress == 0 || egress == 0 || ingress > 1073741824 || egress > 1073741824 {
        bail!("invalid bandwidth limits");
    }
    let limits = bandwidth::Limits::new(ingress, egress);
    let journal = Journal::open(database)?;
    let (commands, receiver) = mpsc::channel(16);
    let (state, snapshot) = watch::channel(Snapshot::default());
    let task = tokio::spawn(run(
        settings, identity, journal, receiver, state, services, limits,
    ));
    Ok((
        Handle {
            commands,
            state: snapshot,
        },
        task,
    ))
}
pub struct LocalServices {
    pub store: Arc<Mutex<dainet_store::Store>>,
    pub registry: Option<Arc<Mutex<dainet_registry::Registry>>>,
    pub execution: mpsc::Sender<ExecutionRequest>,
}
pub struct ExecutionRequest {
    pub peer: String,
    pub request: transfer::Request,
    pub reply: oneshot::Sender<transfer::Response>,
}
async fn run(
    settings: Settings,
    identity: Identity,
    mut journal: Journal,
    mut commands: mpsc::Receiver<Command>,
    state: watch::Sender<Snapshot>,
    services: LocalServices,
    limits: bandwidth::Limits,
) -> Result<()> {
    let LocalServices {
        store,
        registry,
        execution,
    } = services;
    let key = identity.transport_keypair()?;
    let local = key.public().to_peer_id();
    let allowed: HashMap<PeerId, String> = settings
        .allowlist
        .iter()
        .map(|s| Ok((node_peer(s)?, s.clone())))
        .collect::<Result<_>>()?;
    let mut bans: HashSet<PeerId> = journal
        .bans()?
        .iter()
        .map(|s| s.parse())
        .collect::<std::result::Result<_, _>>()?;
    let dht_store = MemoryStore::with_config(
        local,
        MemoryStoreConfig {
            max_records: 256,
            max_value_bytes: 65536,
            max_providers_per_key: 8,
            max_provided_keys: 64,
        },
    );
    let mut config = kad::Config::new(StreamProtocol::new("/dainet/kad/6"));
    config
        .set_query_timeout(Duration::from_secs(5))
        .set_record_ttl(Some(Duration::from_secs(60)))
        .set_record_filtering(kad::StoreInserts::FilterBoth);
    let mut kad = kad::Behaviour::with_config(local, dht_store, config);
    kad.set_mode(Some(kad::Mode::Server));
    let mut allow = allow_block_list::Behaviour::<allow_block_list::AllowedPeers>::default();
    for peer in allowed.keys().filter(|p| !bans.contains(p)) {
        allow.allow_peer(*peer);
    }
    let behaviour = Behaviour {
        transfer: request_response::Behaviour::with_codec(
            transfer::Codec,
            [(
                StreamProtocol::new("/dainet/store/1"),
                request_response::ProtocolSupport::Full,
            )],
            request_response::Config::default()
                .with_request_timeout(Duration::from_secs(2))
                .with_max_concurrent_streams(8),
        ),
        kad,
        identify: identify::Behaviour::new(identify::Config::new(
            "/dainet/identify/6".into(),
            key.public(),
        )),
        ping: ping::Behaviour::new(ping::Config::new().with_interval(Duration::from_secs(5))),
        autonat: autonat::Behaviour::new(local, Default::default()),
        limits: connection_limits::Behaviour::new(
            connection_limits::ConnectionLimits::default()
                .with_max_pending_incoming(Some(8))
                .with_max_pending_outgoing(Some(8))
                .with_max_established(Some(64))
                .with_max_established_per_peer(Some(2)),
        ),
        allowed: allow,
    };
    let tcp = tcp::tokio::Transport::new(tcp::Config::default().nodelay(true))
        .upgrade(libp2p::core::upgrade::Version::V1Lazy)
        .authenticate(noise::Config::new(&key)?)
        .multiplex(yamux::Config::default());
    let quic = libp2p::quic::tokio::Transport::new(libp2p::quic::Config::new(&key));
    let transport = libp2p::dns::tokio::Transport::system(tcp.or_transport(quic))?
        .map(move |connection, _| {
            let (peer, mux) = match connection {
                futures::future::Either::Left((peer, mux)) => {
                    (peer, libp2p::core::muxing::StreamMuxerBox::new(mux))
                }
                futures::future::Either::Right((peer, mux)) => {
                    (peer, libp2p::core::muxing::StreamMuxerBox::new(mux))
                }
            };
            (
                peer,
                libp2p::core::muxing::StreamMuxerBox::new(bandwidth::Mux::new(mux, limits.clone())),
            )
        })
        .boxed();
    let mut swarm = libp2p::Swarm::new(
        transport,
        behaviour,
        local,
        libp2p::swarm::Config::with_tokio_executor()
            .with_idle_connection_timeout(Duration::from_secs(120)),
    );
    for address in &settings.listen {
        swarm.listen_on(address.parse()?)?;
    }
    for (peer, address) in journal.known_addresses()? {
        let peer: PeerId = peer.parse()?;
        let address: Multiaddr = address.parse()?;
        if allowed.contains_key(&peer)
            && !bans.contains(&peer)
            && network_address(settings.mode, &address, false).is_ok()
        {
            swarm
                .behaviour_mut()
                .kad
                .add_address(&peer, address.clone());
            let _ = swarm.dial(DialOpts::peer_id(peer).addresses(vec![address]).build());
        }
    }
    for address in &settings.bootstrap {
        let mut address: Multiaddr = address.parse()?;
        let Some(Protocol::P2p(peer)) = address.pop() else {
            unreachable!()
        };
        if !bans.contains(&peer) {
            journal.remember_address(&peer.to_string(), &address.to_string(), now()?)?;
            swarm
                .behaviour_mut()
                .kad
                .add_address(&peer, address.clone());
            let _ = swarm.dial(DialOpts::peer_id(peer).addresses(vec![address]).build());
        }
    }
    let mut fresh: HashMap<PeerId, Fresh> = HashMap::new();
    let mut latency: HashMap<PeerId, u64> = HashMap::new();
    let mut dialed: HashMap<PeerId, Instant> = HashMap::new();
    let mut queries = HashSet::new();
    type PendingTransfer = (
        transfer::Request,
        PeerId,
        oneshot::Sender<Result<transfer::Response, String>>,
    );
    let mut transfers: HashMap<request_response::OutboundRequestId, PendingTransfer> =
        HashMap::new();
    let mut workers: tokio::task::JoinSet<(
        request_response::ResponseChannel<transfer::Response>,
        transfer::Response,
        transfer::Request,
    )> = tokio::task::JoinSet::new();
    let mut rates: HashMap<PeerId, (Instant, u32)> = HashMap::new();
    let mut tick = tokio::time::interval(Duration::from_secs(5));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            command=commands.recv()=>match command {
                Some(Command::Stop)|None=>break,
                Some(Command::Transfer(mut request,reply))=>{
                    let parsed=request.peer.parse::<PeerId>();
                    if let Ok(peer)=parsed {
                        if allowed.contains_key(&peer) && !bans.contains(&peer) && transfers.len()<8 && (request.operation<=4 || (30..=34).contains(&request.operation) || ((40..=42).contains(&request.operation) || (50..=52).contains(&request.operation))) {
                            request.peer.clear();
                            let request_copy=request.clone();
                            let id=swarm.behaviour_mut().transfer.send_request(&peer,request);
                            transfers.insert(id,(request_copy,peer,reply));
                        } else { let _=reply.send(Err("peer unavailable or transfer capacity exceeded".into())); }
                    } else { let _=reply.send(Err("invalid peer ID".into())); }
                },
                Some(Command::Ban(text,banned,reply))=>{
                    let result=(|| -> Result<()> {
                        let peer:PeerId=text.parse()?;
                        if !allowed.contains_key(&peer) { bail!("peer is not in this invited network"); }
                        journal.set_ban(&text,banned)?;
                        if banned { bans.insert(peer); fresh.remove(&peer); swarm.behaviour_mut().allowed.disallow_peer(peer); swarm.behaviour_mut().kad.remove_peer(&peer); swarm.behaviour_mut().kad.store_mut().remove(&record_key(&peer)); let _=swarm.disconnect_peer_id(peer); }
                        else { bans.remove(&peer); swarm.behaviour_mut().allowed.allow_peer(peer);
                            for (known,address) in journal.known_addresses()? { if known==text { let address:Multiaddr=address.parse()?; network_address(settings.mode,&address,false)?; swarm.behaviour_mut().kad.add_address(&peer,address.clone()); let _=swarm.dial(DialOpts::peer_id(peer).addresses(vec![address]).build()); } }
                        }
                        Ok(())
                    })();
                    let _=reply.send(result.map_err(|e|e.to_string()));
                }
            },
            Some(result)=workers.join_next(), if !workers.is_empty()=>{
                if let Ok((channel,mut response,request))=result {
                    if request.operation==3 && response.error.is_empty() {
                        let payload=transfer::Inventory {root:request.id,offset:request.offset,total:response.total,ids:response.ids.clone(),next_offset:response.next_offset}.encode_to_vec();
                        let time=now()?;
                        response.data=dainet_protocol::sign(&identity,2,journal.next_sequence(2)?,time,time+60,payload)?;
                    }
                    let _=swarm.behaviour_mut().transfer.send_response(channel,response);
                }
            },
            _=tick.tick()=>{
                let time=now()?;
                // A failed dial need not generate a new RoutingUpdated event.
                // Retry bounded, authenticated/configured addresses explicitly.
                let mut retries: HashMap<PeerId, Vec<Multiaddr>> = HashMap::new();
                for (peer,address) in journal.known_addresses()? {
                    let peer:PeerId=peer.parse()?;
                    if peer==local || !allowed.contains_key(&peer) || bans.contains(&peer) || swarm.is_connected(&peer) || dialed.get(&peer).is_some_and(|last|last.elapsed()<Duration::from_secs(5)) {continue;}
                    let address:Multiaddr=address.parse()?;
                    if network_address(settings.mode,&address,false).is_ok() {let list=retries.entry(peer).or_default();if list.len()<4 {list.push(address);}}
                }
                for (peer,addresses) in retries {
                    dialed.insert(peer,Instant::now());
                    for address in &addresses {swarm.behaviour_mut().kad.add_address(&peer,address.clone());}
                    let _=swarm.dial(DialOpts::peer_id(peer).addresses(addresses).build());
                }
                if swarm.listeners().next().is_some() {
                    let payload=Capability {node_id:identity.node_id(),peer_id:local.to_string(),addresses:swarm.listeners().take(4).map(ToString::to_string).collect(),sharing:settings.serve_compute,model_roots:if settings.serve_storage { store.lock().map_err(|_|anyhow::anyhow!("store lock"))?.list()? } else {vec![]}}.encode_to_vec();
                    let sequence=journal.next_sequence(1)?;
                    let value=dainet_protocol::sign(&identity,1,sequence,time,time+60,payload)?;
                    let record=kad::Record {key:record_key(&local),value,publisher:Some(local),expires:Some(Instant::now()+Duration::from_secs(60))};
                    if queries.len()<64 { if let Ok(query)=swarm.behaviour_mut().kad.put_record(record,kad::Quorum::One) { queries.insert(query); } }
                    for peer in allowed.keys().filter(|p|**p!=local && !bans.contains(p)) {
                        if queries.len()>=64 { break; }
                        queries.insert(swarm.behaviour_mut().kad.get_record(record_key(peer)));
                    }
                }
            },
            event=swarm.select_next_some()=>match event {
                SwarmEvent::Behaviour(BehaviourEvent::Transfer(request_response::Event::Message {peer,message,..}))=>match message {
                    request_response::Message::Request {request,channel,..}=>{
                        let rate=rates.entry(peer).or_insert((Instant::now(),0));
                        if rate.0.elapsed()>=Duration::from_secs(1) { *rate=(Instant::now(),0); }
                        rate.1=rate.1.saturating_add(1);
                        if bans.contains(&peer) || workers.len()>=4 || rate.1>32 || (request.operation<=4 && !settings.serve_storage) || ((30..=34).contains(&request.operation) && !settings.serve_compute) {
                            let _=swarm.behaviour_mut().transfer.send_response(channel,transfer::Response {error:"storage_disabled_or_rate_limited".into(),..Default::default()});
                        } else if (30..=34).contains(&request.operation) || ((40..=42).contains(&request.operation) || (50..=52).contains(&request.operation)) {
                            let execution=execution.clone();
                            workers.spawn(async move {
                                let (reply,wait)=oneshot::channel();
                                let work=ExecutionRequest{peer:peer.to_string(),request:request.clone(),reply};
                                let response=if execution.try_send(work).is_ok() {tokio::time::timeout(Duration::from_secs(1),wait).await.ok().and_then(Result::ok).unwrap_or(transfer::Response{error:"execution_timeout".into(),..Default::default()})}else{transfer::Response{error:"execution_queue_full".into(),..Default::default()}};
                                (channel,response,request)
                            });
                        } else {
                            let store=store.clone();let registry=registry.clone();
                            workers.spawn_blocking(move || {
                                let result=if request.operation==4 && request.data.is_empty() && request.path.is_empty() && request.peer.is_empty() {registry.as_ref().ok_or_else(||anyhow::anyhow!("registry disabled")).and_then(|r|r.lock().map_err(|_|anyhow::anyhow!("registry lock"))?.page(&request.id,request.offset))}else{store.lock().map_err(|_|anyhow::anyhow!("store unavailable")).and_then(|mut store|dainet_store::rpc::execute(&mut store,&request,false))};
                                let response=result.unwrap_or_else(|_|transfer::Response {error:"object_unavailable_or_invalid_request".into(),..Default::default()});
                                (channel,response,request)
                            });
                        }
                    },
                    request_response::Message::Response {request_id,response}=>{ if let Some((request,expected_peer,reply))=transfers.remove(&request_id) {
                        let result=(||->Result<_> {
                            if request.operation==3 && response.error.is_empty() {
                                let signed=dainet_protocol::verify(&response.data,2,now()?)?;
                                let body=signed.body();
                                if node_peer(&format!("ed25519:{}",hex::encode(&body.issuer)))?!=expected_peer || body.expires_at-body.issued_at>60 { bail!("inventory signer mismatch"); }
                                let inventory=transfer::Inventory::decode(body.payload.as_slice())?;
                                if inventory.encode_to_vec()!=body.payload || inventory.root!=request.id || inventory.offset!=request.offset || inventory.total!=response.total || inventory.ids!=response.ids || inventory.next_offset!=response.next_offset { bail!("inventory binding mismatch"); }
                            }
                            Ok(response)
                        })();
                        let _=reply.send(result.map_err(|e|e.to_string()));
                    } },
                },
                SwarmEvent::Behaviour(BehaviourEvent::Transfer(request_response::Event::OutboundFailure {request_id,..}))=>{ if let Some((_,_,reply))=transfers.remove(&request_id) { let _=reply.send(Err("peer_transfer_failed".into())); } },
                SwarmEvent::Behaviour(BehaviourEvent::Identify(identify::Event::Received {peer_id,info,..}))=>{
                    if allowed.contains_key(&peer_id) && !bans.contains(&peer_id) {
                        for address in info.listen_addrs.into_iter().take(4).filter(|a|network_address(settings.mode,a,false).is_ok()) { let _=journal.remember_address(&peer_id.to_string(),&address.to_string(),now()?); swarm.behaviour_mut().kad.add_address(&peer_id,address); }
                    }
                }
                SwarmEvent::Behaviour(BehaviourEvent::Ping(ping::Event {peer,result:Ok(rtt),..}))=>{ if allowed.contains_key(&peer) { latency.insert(peer,rtt.as_millis() as u64); } }
                SwarmEvent::Behaviour(BehaviourEvent::Kad(kad::Event::RoutingUpdated {peer,addresses,..}))=>{
                    if peer!=local && allowed.contains_key(&peer) && !bans.contains(&peer) && !swarm.is_connected(&peer) && dialed.get(&peer).is_none_or(|t|t.elapsed()>Duration::from_secs(5)) {
                        let addresses:Vec<_>=addresses.iter().filter(|a|network_address(settings.mode,a,false).is_ok()).take(4).cloned().collect();
                        dialed.insert(peer,Instant::now());
                        if !addresses.is_empty() { let _=swarm.dial(DialOpts::peer_id(peer).addresses(addresses).build()); }
                    }
                }
                SwarmEvent::Behaviour(BehaviourEvent::Kad(kad::Event::InboundRequest {request:kad::InboundRequest::PutRecord {record:Some(record),..}}))=>{
                    if ingest(&record,settings.mode,&allowed,&bans,&mut fresh,&mut journal).is_ok() { let _=swarm.behaviour_mut().kad.store_mut().put(record); }
                }
                SwarmEvent::Behaviour(BehaviourEvent::Kad(kad::Event::OutboundQueryProgressed {id,result,step,..}))=>{
                    if step.last { queries.remove(&id); }
                    if let kad::QueryResult::GetRecord(Ok(kad::GetRecordOk::FoundRecord(found)))=result { let _=ingest(&found.record,settings.mode,&allowed,&bans,&mut fresh,&mut journal); }
                }
                _=>{}
            }
        }
        let time = now()?;
        let mut peers: Vec<_> = allowed
            .iter()
            .filter(|(peer, _)| **peer != local)
            .map(|(peer, node)| PeerStatus {
                peer_id: peer.to_string(),
                node_id: node.clone(),
                compute: fresh
                    .get(peer)
                    .is_some_and(|r| r.expiry > time && r.compute),
                connected: swarm.is_connected(peer),
                signed_record_fresh: fresh.get(peer).is_some_and(|record| record.expiry > time),
                model_roots: fresh
                    .get(peer)
                    .filter(|record| record.expiry > time)
                    .map(|record| record.roots.iter().take(4).cloned().collect())
                    .unwrap_or_default(),
                latency_ms: *latency.get(peer).unwrap_or(&0),
                banned: bans.contains(peer),
                record_sequence: fresh.get(peer).map(|record| record.sequence).unwrap_or(0),
            })
            .collect();
        peers.sort_by(|a, b| a.peer_id.cmp(&b.peer_id));
        state.send_replace(Snapshot {
            peer_id: local.to_string(),
            listeners: swarm.listeners().take(4).map(ToString::to_string).collect(),
            peers,
        });
    }
    Ok(())
}
struct Fresh {
    expiry: u64,
    id: [u8; 32],
    sequence: u64,
    roots: Vec<String>,
    compute: bool,
}
fn ingest(
    record: &kad::Record,
    mode: NetworkMode,
    allowed: &HashMap<PeerId, String>,
    bans: &HashSet<PeerId>,
    fresh: &mut HashMap<PeerId, Fresh>,
    journal: &mut Journal,
) -> Result<()> {
    let time = now()?;
    let verified = dainet_protocol::verify(&record.value, 1, time)?;
    let body = verified.body();
    let node = format!("ed25519:{}", hex::encode(&body.issuer));
    let peer = node_peer(&node)?;
    if !allowed.contains_key(&peer)
        || bans.contains(&peer)
        || record.key != record_key(&peer)
        || body.expires_at - body.issued_at > 60
    {
        bail!("unauthorized capability record");
    }
    let capability = Capability::decode(body.payload.as_slice())?;
    if capability.encode_to_vec() != body.payload
        || capability.node_id != node
        || capability.peer_id != peer.to_string()
        || capability.addresses.len() > 4
        || capability.model_roots.len() > 128
        || capability
            .model_roots
            .iter()
            .any(|r| dainet_store::manifest::validate_hash(r).is_err())
    {
        bail!("invalid capability body");
    }
    for address in &capability.addresses {
        network_address(mode, &address.parse()?, false)?;
    }
    if fresh
        .get(&peer)
        .is_none_or(|record| record.id != verified.id())
    {
        journal.accept(&verified, time)?;
    }
    for address in &capability.addresses {
        journal.remember_address(&peer.to_string(), address, time)?;
    }
    fresh.insert(
        peer,
        Fresh {
            expiry: body.expires_at,
            id: verified.id(),
            sequence: body.sequence,
            roots: capability.model_roots,
            compute: capability.sharing,
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_configuration_rejects_public_or_unbounded_networks() {
        let identity = Identity::generate();
        let mut settings = Settings {
            mode: NetworkMode::Private,
            serve_storage: false,
            serve_compute: false,
            listen: vec!["/ip4/127.0.0.1/tcp/0".into()],
            bootstrap: vec![],
            allowlist: vec![identity.node_id()],
        };
        settings.validate().unwrap();
        for bad in [
            "/ip4/8.8.8.8/tcp/1234",
            "/ip4/127.0.0.1",
            "/dns4/example.com/tcp/1234",
        ] {
            settings.listen = vec![bad.into()];
            assert!(settings.validate().is_err());
        }
        settings.listen = vec!["/ip4/127.0.0.1/udp/0/quic-v1".into()];
        settings.validate().unwrap();
        settings.allowlist.clear();
        assert!(settings.validate().is_err());
    }

    #[test]
    fn public_testnet_accepts_public_and_dns_bootstrap_but_remains_invited() {
        let identity = Identity::generate();
        let peer = node_peer(&identity.node_id()).unwrap();
        let mut settings = Settings {
            mode: NetworkMode::PublicTestnet,
            serve_storage: false,
            serve_compute: false,
            listen: vec!["/ip4/0.0.0.0/tcp/30333".into()],
            bootstrap: vec![format!("/dns4/bootstrap.example.com/tcp/30333/p2p/{peer}")],
            allowlist: vec![identity.node_id()],
        };
        settings.validate().unwrap();
        settings.allowlist.clear();
        assert!(settings.validate().is_err());
        settings.allowlist = vec![identity.node_id()];
        settings.bootstrap = vec![format!("/ip4/0.0.0.0/tcp/30333/p2p/{peer}")];
        assert!(settings.validate().is_err());
        settings.bootstrap.clear();
        settings.listen = vec!["/dns4/example.com/tcp/30333".into()];
        assert!(settings.validate().is_err());
    }
}
