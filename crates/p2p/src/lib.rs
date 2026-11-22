mod bandwidth;
pub mod finality;
pub mod submission;
mod transfer;
use anyhow::{bail, Context, Result};
use dainet_accounting::Journal;
use dainet_identity::Identity;
use futures::StreamExt;
use libp2p::{
    allow_block_list, autonat, connection_limits, dcutr, identify,
    kad::{
        self,
        store::{MemoryStore, MemoryStoreConfig, RecordStore},
    },
    multiaddr::Protocol,
    noise, ping, relay, request_response,
    swarm::{
        behaviour::toggle::Toggle, dial_opts::DialOpts, ConnectionId, NetworkBehaviour, SwarmEvent,
    },
    tcp, upnp, yamux, Multiaddr, PeerId, StreamProtocol, Transport,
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
    PermissionlessTestnet,
    Production,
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
        if self.listen.is_empty() || self.listen.len() > 4 || self.bootstrap.len() > 8 {
            bail!("network requires 1–4 listeners and at most 8 bootstrap addresses");
        }
        match self.mode {
            NetworkMode::Private | NetworkMode::PublicTestnet => {
                if self.allowlist.is_empty() || self.allowlist.len() > 64 {
                    bail!("private and invited public-testnet modes require 1–64 allowed nodes");
                }
            }
            NetworkMode::PermissionlessTestnet | NetworkMode::Production => {
                if !self.allowlist.is_empty() {
                    bail!(
                        "permissionless and production modes must not use a contributor allowlist"
                    );
                }
            }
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
            if matches!(self.mode, NetworkMode::Private | NetworkMode::PublicTestnet)
                && !allowed.contains(&peer)
            {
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
    if matches!(parts.last(), Some(Protocol::P2pCircuit)) {
        if mode == NetworkMode::Private {
            bail!("private mode cannot use relay circuit addresses");
        }
        parts.pop();
        if !matches!(parts.pop(), Some(Protocol::P2p(_))) {
            bail!("relay circuit address must name its relay peer");
        }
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
            | NetworkMode::PermissionlessTestnet
            | NetworkMode::Production
                if !ip.is_multicast()
                    && !ip.is_broadcast()
                    && (listener || !ip.is_unspecified()) => {}
            NetworkMode::PublicTestnet
            | NetworkMode::PermissionlessTestnet
            | NetworkMode::Production => {
                bail!("invalid public network IPv4 address")
            }
        },
        Some(Protocol::Ip6(ip)) => match mode {
            NetworkMode::Private if ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00 => {}
            NetworkMode::Private => {
                bail!("private mode only accepts explicit loopback or private IP addresses")
            }
            NetworkMode::PublicTestnet
            | NetworkMode::PermissionlessTestnet
            | NetworkMode::Production
                if !ip.is_multicast() && (listener || !ip.is_unspecified()) => {}
            NetworkMode::PublicTestnet
            | NetworkMode::PermissionlessTestnet
            | NetworkMode::Production => {
                bail!("invalid public network IPv6 address")
            }
        },
        Some(Protocol::Dns4(name)) | Some(Protocol::Dns6(name)) => {
            if mode == NetworkMode::Private || listener || name.is_empty() || name.len() > 253 {
                bail!("DNS addresses are dial-only and public-network-only");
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
                | Protocol::P2pCircuit
        )
    }) {
        bail!("unsupported transport address");
    }
    Ok(())
}

fn invited(mode: NetworkMode) -> bool {
    matches!(mode, NetworkMode::Private | NetworkMode::PublicTestnet)
}

fn permissionless(mode: NetworkMode) -> bool {
    matches!(
        mode,
        NetworkMode::PermissionlessTestnet | NetworkMode::Production
    )
}

fn peer_authorized(
    mode: NetworkMode,
    allowed: &HashMap<PeerId, String>,
    bans: &HashSet<PeerId>,
    peer: &PeerId,
) -> bool {
    !bans.contains(peer) && (!invited(mode) || allowed.contains_key(peer))
}

fn validate_relays(
    mode: NetworkMode,
    relays: &[String],
    allowed: &HashMap<PeerId, String>,
) -> Result<()> {
    if mode == NetworkMode::Private && !relays.is_empty() {
        bail!("private mode cannot configure public relays");
    }
    if relays.len() > 4 {
        bail!("at most four relays may be configured");
    }
    for value in relays {
        let address: Multiaddr = value.parse()?;
        network_address(mode, &address, false)?;
        let Some(Protocol::P2p(peer)) = address.iter().last() else {
            bail!("relay address must end in /p2p/PEER_ID");
        };
        if invited(mode) && !allowed.contains_key(&peer) {
            bail!("relay peer is not allowlisted");
        }
    }
    Ok(())
}
fn relay_config() -> relay::Config {
    relay::Config {
        max_reservations: 32,
        max_reservations_per_peer: 1,
        reservation_duration: Duration::from_secs(30 * 60),
        max_circuits: 8,
        max_circuits_per_peer: 2,
        max_circuit_duration: Duration::from_secs(60),
        max_circuit_bytes: 64 * 1024,
        ..relay::Config::default()
    }
}

fn is_relay_address(address: &Multiaddr) -> bool {
    address.iter().any(|part| part == Protocol::P2pCircuit)
}

/// Select bounded addresses for signed capability publication. Confirmed direct
/// addresses and active relay reservations take precedence over interface-local
/// listeners. Keeping room for both paths lets peers race a direct dial while
/// retaining a relay fallback after a VPN or NAT change.
fn advertised_addresses(
    mode: NetworkMode,
    external: Vec<Multiaddr>,
    listeners: Vec<Multiaddr>,
) -> Vec<String> {
    let mut direct = Vec::new();
    let mut relayed = Vec::new();
    let mut local = Vec::new();
    let mut seen = HashSet::new();
    for address in external.into_iter().chain(listeners) {
        if network_address(mode, &address, false).is_err() {
            continue;
        }
        let text = address.to_string();
        if !seen.insert(text.clone()) {
            continue;
        }
        if is_relay_address(&address) {
            relayed.push(text);
        } else if address.iter().next().is_some_and(|part| {
            matches!(part, Protocol::Ip4(ip) if !ip.is_private() && !ip.is_loopback())
                || matches!(part, Protocol::Ip6(ip) if !ip.is_loopback() && (ip.segments()[0] & 0xfe00) != 0xfc00)
        }) {
            direct.push(text);
        } else {
            local.push(text);
        }
    }
    direct.sort();
    relayed.sort();
    local.sort();

    let mut selected = Vec::with_capacity(4);
    selected.extend(direct.iter().take(2).cloned());
    selected.extend(relayed.iter().take(2).cloned());
    for address in direct
        .into_iter()
        .skip(2)
        .chain(relayed.into_iter().skip(2))
        .chain(local)
    {
        if selected.len() == 4 {
            break;
        }
        selected.push(address);
    }
    selected
}

fn peer_path(connections: Option<&HashMap<ConnectionId, bool>>) -> &'static str {
    let Some(connections) = connections else {
        return "disconnected";
    };
    let relayed = connections.values().filter(|relayed| **relayed).count();
    match (connections.len().saturating_sub(relayed), relayed) {
        (0, 0) => "disconnected",
        (0, _) => "relay",
        (_, 0) => "direct",
        _ => "mixed",
    }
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

pub fn address_peer(address: &str) -> Result<PeerId> {
    let address: Multiaddr = address.parse()?;
    let Some(Protocol::P2p(peer)) = address.iter().last() else {
        bail!("peer address must end in /p2p/PEER_ID");
    };
    Ok(peer)
}
#[derive(Clone, PartialEq, Message, Serialize)]
pub struct PeerStatus {
    #[prost(bool, tag = "9")]
    pub compute: bool,
    /// `direct`, `relay`, `mixed`, or `disconnected`.
    #[prost(string, tag = "10")]
    pub path: String,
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
    /// AutoNAT's current assessment: `unknown`, `private`, or `public`.
    #[prost(string, tag = "4")]
    pub reachability: String,
    /// Confirmed direct addresses learned through AutoNAT or UPnP.
    #[prost(string, repeated, tag = "5")]
    pub external_addresses: Vec<String>,
    /// Active Circuit Relay listener addresses.
    #[prost(string, repeated, tag = "6")]
    pub relay_addresses: Vec<String>,
    /// `disabled`, `searching`, `mapped`, `unavailable`, `non-routable`, or `expired`.
    #[prost(string, tag = "7")]
    pub upnp: String,
    /// `not-configured`, `connecting`, or `reserved`.
    #[prost(string, tag = "8")]
    pub relay: String,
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
    finality: request_response::Behaviour<finality::Codec>,
    submission: request_response::Behaviour<submission::Codec>,
    kad: kad::Behaviour<MemoryStore>,
    identify: identify::Behaviour,
    ping: ping::Behaviour,
    autonat: autonat::Behaviour,
    limits: connection_limits::Behaviour,
    allowed: Toggle<allow_block_list::Behaviour<allow_block_list::AllowedPeers>>,
    blocked: allow_block_list::Behaviour<allow_block_list::BlockedPeers>,
    relay_client: Toggle<relay::client::Behaviour>,
    relay_server: Toggle<relay::Behaviour>,
    dcutr: Toggle<dcutr::Behaviour>,
    upnp: Toggle<upnp::tokio::Behaviour>,
}
enum Command {
    Transfer(
        transfer::Request,
        oneshot::Sender<Result<transfer::Response, String>>,
    ),
    Finality(
        PeerId,
        finality::Query,
        oneshot::Sender<Result<finality::Reply, String>>,
    ),
    Submission(
        PeerId,
        submission::Request,
        oneshot::Sender<Result<submission::Reply, String>>,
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
    pub async fn finality(&self, peer: PeerId, query: finality::Query) -> Result<finality::Reply> {
        if !finality::validate_query(&query) {
            bail!("invalid finality query");
        }
        let (sender, receiver) = oneshot::channel();
        self.commands
            .try_send(Command::Finality(peer, query, sender))
            .map_err(|_| anyhow::anyhow!("finality queue full"))?;
        tokio::time::timeout(Duration::from_secs(8), receiver)
            .await??
            .map_err(anyhow::Error::msg)
    }
    pub async fn submit(
        &self,
        peer: PeerId,
        request: submission::Request,
    ) -> Result<submission::Reply> {
        if !submission::validate_request(&request) {
            bail!("invalid submission request");
        }
        let (sender, receiver) = oneshot::channel();
        self.commands
            .try_send(Command::Submission(peer, request, sender))
            .map_err(|_| anyhow::anyhow!("submission queue full"))?;
        tokio::time::timeout(Duration::from_secs(8), receiver)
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
fn record_key(peer: &PeerId, epoch_capabilities: bool) -> kad::RecordKey {
    let version = if epoch_capabilities { 7 } else { 6 };
    kad::RecordKey::new(&format!("/dainet/cap/v{version}/{peer}"))
}

#[derive(Clone, Debug)]
pub struct StartOptions {
    pub epoch_capabilities: bool,
    pub relays: Vec<String>,
    pub serve_relay: bool,
    pub ingress: u64,
    pub egress: u64,
}
struct RuntimeConfig {
    capability_journal: Option<dainet_accounting::capability::Journal>,
    settings: Settings,
    relays: Vec<String>,
    serve_relay: bool,
    limits: bandwidth::Limits,
}
pub fn start(
    settings: Settings,
    options: StartOptions,
    identity: Identity,
    database: &Path,
    services: LocalServices,
) -> Result<(Handle, tokio::task::JoinHandle<Result<()>>)> {
    let StartOptions {
        epoch_capabilities,
        relays,
        serve_relay,
        ingress,
        egress,
    } = options;
    settings.validate()?;
    if epoch_capabilities && settings.mode == NetworkMode::Private {
        bail!("epoch capabilities require an explicitly pinned public profile");
    }
    let capability_journal = if epoch_capabilities {
        Some(dainet_accounting::capability::Journal::open(
            &database.with_extension("capabilities.sqlite3"),
            &identity,
        )?)
    } else {
        None
    };
    if ingress == 0 || egress == 0 || ingress > 1073741824 || egress > 1073741824 {
        bail!("invalid bandwidth limits");
    }
    let limits = bandwidth::Limits::new(ingress, egress);
    let journal = Journal::open(database)?;
    let (commands, receiver) = mpsc::channel(16);
    let (state, snapshot) = watch::channel(Snapshot::default());
    let allowed = settings
        .allowlist
        .iter()
        .map(|s| Ok((node_peer(s)?, s.clone())))
        .collect::<Result<HashMap<_, _>>>()?;
    validate_relays(settings.mode, &relays, &allowed)?;
    if settings.mode == NetworkMode::Private && serve_relay {
        bail!("private mode cannot serve as a public relay");
    }
    let runtime = RuntimeConfig {
        capability_journal,
        settings,
        relays,
        serve_relay,
        limits,
    };
    let task = tokio::spawn(run(runtime, identity, journal, receiver, state, services));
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
    pub finality: mpsc::Sender<FinalityRequest>,
    pub submission: mpsc::Sender<SubmissionRequest>,
}
pub struct ExecutionRequest {
    pub peer: String,
    pub request: transfer::Request,
    pub reply: oneshot::Sender<transfer::Response>,
}
pub struct FinalityRequest {
    pub peer: String,
    pub query: finality::Query,
    pub reply: oneshot::Sender<finality::Reply>,
}
pub struct SubmissionRequest {
    pub peer: String,
    pub request: submission::Request,
    pub reply: oneshot::Sender<submission::Reply>,
}
async fn run(
    runtime: RuntimeConfig,
    identity: Identity,
    mut journal: Journal,
    mut commands: mpsc::Receiver<Command>,
    state: watch::Sender<Snapshot>,
    services: LocalServices,
) -> Result<()> {
    let RuntimeConfig {
        mut capability_journal,
        settings,
        relays,
        serve_relay,
        limits,
    } = runtime;
    let epoch_capabilities = capability_journal.is_some();
    let LocalServices {
        store,
        registry,
        execution,
        finality: finality_service,
        submission: submission_service,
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
    let mut config = kad::Config::new(StreamProtocol::new(if epoch_capabilities {
        "/dainet/kad/7"
    } else {
        "/dainet/kad/6"
    }));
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
    let mut blocked = allow_block_list::Behaviour::<allow_block_list::BlockedPeers>::default();
    for peer in &bans {
        blocked.block_peer(*peer);
    }
    let public = settings.mode != NetworkMode::Private;
    let (relay_transport, relay_client) = relay::client::new(local);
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
        finality: request_response::Behaviour::with_codec(
            finality::Codec,
            [(
                StreamProtocol::new("/dainet/finality/1"),
                request_response::ProtocolSupport::Full,
            )],
            request_response::Config::default()
                .with_request_timeout(Duration::from_secs(8))
                .with_max_concurrent_streams(8),
        ),
        submission: request_response::Behaviour::with_codec(
            submission::Codec,
            [(
                StreamProtocol::new("/dainet/submission/1"),
                request_response::ProtocolSupport::Full,
            )],
            request_response::Config::default()
                .with_request_timeout(Duration::from_secs(8))
                .with_max_concurrent_streams(8),
        ),
        kad,
        identify: identify::Behaviour::new(identify::Config::new(
            if epoch_capabilities {
                "/dainet/identify/7"
            } else {
                "/dainet/identify/6"
            }
            .into(),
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
        allowed: Toggle::from(invited(settings.mode).then_some(allow)),
        blocked,
        relay_client: Toggle::from(public.then_some(relay_client)),
        relay_server: Toggle::from(
            serve_relay.then(|| relay::Behaviour::new(local, relay_config())),
        ),
        dcutr: Toggle::from(public.then(|| dcutr::Behaviour::new(local))),
        // Public networking is already an explicit opt-in. UPnP is limited to
        // those modes and maps only the configured bounded libp2p listeners.
        upnp: Toggle::from(public.then(upnp::tokio::Behaviour::default)),
    };
    let tcp = tcp::tokio::Transport::new(tcp::Config::default().nodelay(true));
    let tcp = relay_transport
        .or_transport(tcp)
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
    for configured in &settings.bootstrap {
        let mut address: Multiaddr = configured.parse()?;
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
    let mut relay_targets = Vec::new();
    let mut relay_listeners = HashMap::new();
    for configured in &relays {
        let address: Multiaddr = configured.parse()?;
        if address
            .iter()
            .last()
            .is_some_and(|p| matches!(p,Protocol::P2p(peer) if peer==local))
        {
            continue;
        }
        let circuit = address.clone().with(Protocol::P2pCircuit);
        let _ = swarm.dial(address.clone());
        let listener = swarm.listen_on(circuit.clone())?;
        relay_listeners.insert(listener, relay_targets.len());
        relay_targets.push((address, circuit));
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
    type PendingFinality = oneshot::Sender<Result<finality::Reply, String>>;
    let mut finality_queries: HashMap<request_response::OutboundRequestId, PendingFinality> =
        HashMap::new();
    let mut submissions: HashMap<
        request_response::OutboundRequestId,
        oneshot::Sender<Result<submission::Reply, String>>,
    > = HashMap::new();
    let mut submission_workers: tokio::task::JoinSet<(
        request_response::ResponseChannel<submission::Reply>,
        submission::Reply,
    )> = tokio::task::JoinSet::new();
    let mut workers: tokio::task::JoinSet<(
        request_response::ResponseChannel<transfer::Response>,
        transfer::Response,
        transfer::Request,
    )> = tokio::task::JoinSet::new();
    let mut finality_workers: tokio::task::JoinSet<(
        request_response::ResponseChannel<finality::Reply>,
        finality::Reply,
    )> = tokio::task::JoinSet::new();
    let mut rates: HashMap<PeerId, (Instant, u32)> = HashMap::new();
    let mut reachability = "unknown".to_string();
    let mut upnp_status = if public { "searching" } else { "disabled" }.to_string();
    let mut connections: HashMap<PeerId, HashMap<ConnectionId, bool>> = HashMap::new();
    let mut tick = tokio::time::interval(Duration::from_secs(5));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            command=commands.recv()=>match command {
                Some(Command::Stop)|None=>break,
                Some(Command::Transfer(mut request,reply))=>{
                    let parsed=request.peer.parse::<PeerId>();
                    if let Ok(peer)=parsed {
                        if peer_authorized(settings.mode,&allowed,&bans,&peer) && transfers.len()<8 && (request.operation<=4 || (30..=34).contains(&request.operation) || ((40..=42).contains(&request.operation) || (50..=52).contains(&request.operation) || (60..=72).contains(&request.operation))) {
                            request.peer.clear();
                            let request_copy=request.clone();
                            let id=swarm.behaviour_mut().transfer.send_request(&peer,request);
                            transfers.insert(id,(request_copy,peer,reply));
                        } else { let _=reply.send(Err("peer unavailable or transfer capacity exceeded".into())); }
                    } else { let _=reply.send(Err("invalid peer ID".into())); }
                },
                Some(Command::Finality(peer,query,reply))=>{
                    if peer_authorized(settings.mode,&allowed,&bans,&peer) && finality_queries.len()<8 && finality::validate_query(&query) {
                        let id=swarm.behaviour_mut().finality.send_request(&peer,query);
                        finality_queries.insert(id,reply);
                    } else { let _=reply.send(Err("peer unavailable or finality capacity exceeded".into())); }
                },
                Some(Command::Submission(peer,request,reply))=>{
                    if peer_authorized(settings.mode,&allowed,&bans,&peer) && submissions.len()<8 && submission::validate_request(&request) {
                        let id=swarm.behaviour_mut().submission.send_request(&peer,request);
                        submissions.insert(id,reply);
                    } else {let _=reply.send(Err("peer unavailable or submission capacity exceeded".into()));}
                },
                Some(Command::Ban(text,banned,reply))=>{
                    let result=(|| -> Result<()> {
                        let peer:PeerId=text.parse()?;
                        if invited(settings.mode) && !allowed.contains_key(&peer) { bail!("peer is not in this invited network"); }
                        journal.set_ban(&text,banned)?;
                        if banned { bans.insert(peer); fresh.remove(&peer); swarm.behaviour_mut().blocked.block_peer(peer); if let Some(allow)=swarm.behaviour_mut().allowed.as_mut(){allow.disallow_peer(peer);} swarm.behaviour_mut().kad.remove_peer(&peer); swarm.behaviour_mut().kad.store_mut().remove(&record_key(&peer,epoch_capabilities)); let _=swarm.disconnect_peer_id(peer); }
                        else { bans.remove(&peer); swarm.behaviour_mut().blocked.unblock_peer(peer); if let Some(allow)=swarm.behaviour_mut().allowed.as_mut(){if allowed.contains_key(&peer){allow.allow_peer(peer);}}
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
            Some(result)=finality_workers.join_next(), if !finality_workers.is_empty()=>{
                if let Ok((channel,response))=result {
                    let _=swarm.behaviour_mut().finality.send_response(channel,response);
                }
            },
            Some(result)=submission_workers.join_next(), if !submission_workers.is_empty()=>{
                if let Ok((channel,response))=result {let _=swarm.behaviour_mut().submission.send_response(channel,response);}
            },
            _=tick.tick()=>{
                let time=now()?;
                fresh.retain(|_,record|record.expiry>time);
                // A timed-out or cancelled caller no longer needs a reply. Free
                // its slot even if the underlying stream has not closed yet.
                finality_queries.retain(|_, reply| !reply.is_closed());
                dialed.retain(|_,last|last.elapsed()<Duration::from_secs(60));
                latency.retain(|peer,_| (invited(settings.mode) && allowed.contains_key(peer)) || fresh.contains_key(peer));
                rates.retain(|_,(started,_)| started.elapsed()<Duration::from_secs(60));
                // A failed dial need not generate a new RoutingUpdated event.
                // Retry bounded, authenticated/configured addresses explicitly.
                let mut retries: HashMap<PeerId, Vec<Multiaddr>> = HashMap::new();
                for (peer,address) in journal.known_addresses()? {
                    let peer:PeerId=peer.parse()?;
                    if peer==local || !peer_authorized(settings.mode,&allowed,&bans,&peer) || swarm.is_connected(&peer) || dialed.get(&peer).is_some_and(|last|last.elapsed()<Duration::from_secs(5)) {continue;}
                    let address:Multiaddr=address.parse()?;
                    if network_address(settings.mode,&address,false).is_ok() {let list=retries.entry(peer).or_default();if list.len()<4 {list.push(address);}}
                }
                for (peer,addresses) in retries {
                    dialed.insert(peer,Instant::now());
                    for address in &addresses {swarm.behaviour_mut().kad.add_address(&peer,address.clone());}
                    let _=swarm.dial(DialOpts::peer_id(peer).addresses(addresses).build());
                }
                // A relay reservation listener closes when its connection or
                // reservation is lost. Recreate only missing listeners on the
                // bounded tick so VPN/Wi-Fi changes recover without a restart.
                let active_relays:HashSet<_>=relay_listeners.values().copied().collect();
                for (index,(address,circuit)) in relay_targets.iter().enumerate() {
                    if active_relays.contains(&index) {continue;}
                    let _=swarm.dial(address.clone());
                    if let Ok(listener)=swarm.listen_on(circuit.clone()) {relay_listeners.insert(listener,index);}
                }
                if swarm.listeners().next().is_some() {
                    let addresses=advertised_addresses(settings.mode,swarm.external_addresses().cloned().collect(),swarm.listeners().cloned().collect());
                    let payload=Capability {node_id:identity.node_id(),peer_id:local.to_string(),addresses,sharing:settings.serve_compute,model_roots:if settings.serve_storage { store.lock().map_err(|_|anyhow::anyhow!("store lock"))?.list()? } else {vec![]}}.encode_to_vec();
                    let sequence=journal.next_sequence(1)?;
                    let value=if epoch_capabilities {dainet_protocol::sign_capability(&identity,sequence,time,payload)?} else {dainet_protocol::sign(&identity,1,sequence,time,time+60,payload)?};
                    let record=kad::Record {key:record_key(&local,epoch_capabilities),value,publisher:Some(local),expires:Some(Instant::now()+Duration::from_secs(60))};
                    if queries.len()<64 { if let Ok(query)=swarm.behaviour_mut().kad.put_record(record,kad::Quorum::One) { queries.insert(query); } }
                    // An open network has no roster to poll. Bootstrap peers may already
                    // be connected when Kademlia first reports a routing update.
                    // Rotate the batch so silent peers cannot occupy all lookup slots.
                    let offset = (time / 5 * 8) as usize % connections.len().max(1);
                    let connected_to_refresh = connections.keys().cycle().skip(offset).take(connections.len()).filter(|peer| {
                        permissionless(settings.mode)
                            && fresh.get(peer).is_none_or(|record| record.expiry <= time + 15)
                    }).take(8);
                    for peer in allowed.keys().chain(connected_to_refresh).filter(|p|**p!=local && !bans.contains(p)) {
                        if queries.len()>=64 { break; }
                        queries.insert(swarm.behaviour_mut().kad.get_record(record_key(peer,epoch_capabilities)));
                    }
                }
            },
            event=swarm.select_next_some()=>match event {
                SwarmEvent::ConnectionEstablished {peer_id,connection_id,endpoint,..}=>{
                    connections.entry(peer_id).or_default().insert(connection_id,endpoint.is_relayed());
                }
                SwarmEvent::ConnectionClosed {peer_id,connection_id,..}=>{
                    if let Some(paths)=connections.get_mut(&peer_id) {
                        paths.remove(&connection_id);
                        if paths.is_empty() {connections.remove(&peer_id);}
                    }
                }
                SwarmEvent::ListenerClosed {listener_id,..}=>{
                    relay_listeners.remove(&listener_id);
                }
                SwarmEvent::Behaviour(BehaviourEvent::Autonat(autonat::Event::StatusChanged {new,..}))=>{
                    reachability=match new {autonat::NatStatus::Public(_)=>"public",autonat::NatStatus::Private=>"private",autonat::NatStatus::Unknown=>"unknown"}.into();
                }
                SwarmEvent::Behaviour(BehaviourEvent::Upnp(event))=>{
                    upnp_status=match event {upnp::Event::NewExternalAddr(_)=>"mapped",upnp::Event::ExpiredExternalAddr(_)=>"expired",upnp::Event::GatewayNotFound=>"unavailable",upnp::Event::NonRoutableGateway=>"non-routable"}.into();
                }
                SwarmEvent::Behaviour(BehaviourEvent::Transfer(request_response::Event::Message {peer,message,..}))=>match message {
                    request_response::Message::Request {request,channel,..}=>{
                        let rate_table_full=!rates.contains_key(&peer) && rates.len()>=256;
                        let rate_exceeded=if rate_table_full {true}else{let rate=rates.entry(peer).or_insert((Instant::now(),0));if rate.0.elapsed()>=Duration::from_secs(1){*rate=(Instant::now(),0);}rate.1=rate.1.saturating_add(1);rate.1>if permissionless(settings.mode){16}else{32}};
                        if bans.contains(&peer) || (permissionless(settings.mode) && !fresh.contains_key(&peer)) || workers.len()>=4 || rate_exceeded || (request.operation<=4 && !settings.serve_storage) || ((30..=34).contains(&request.operation) && !settings.serve_compute) {
                            let _=swarm.behaviour_mut().transfer.send_response(channel,transfer::Response {error:"storage_disabled_or_rate_limited".into(),..Default::default()});
                        } else if (30..=34).contains(&request.operation) || ((40..=42).contains(&request.operation) || (50..=52).contains(&request.operation) || (60..=72).contains(&request.operation)) {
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
                                let result=if request.operation==4 && matches!(request.data.len(),0|32) && request.path.is_empty() && request.peer.is_empty() {registry.as_ref().ok_or_else(||anyhow::anyhow!("registry disabled")).and_then(|r|r.lock().map_err(|_|anyhow::anyhow!("registry lock"))?.page_for_policy(&request.id,request.offset,&request.data))}else{store.lock().map_err(|_|anyhow::anyhow!("store unavailable")).and_then(|mut store|dainet_store::rpc::execute(&mut store,&request,false))};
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
                SwarmEvent::Behaviour(BehaviourEvent::Finality(request_response::Event::Message {peer,message,..}))=>match message {
                    request_response::Message::Request {request,channel,..}=>{
                        let rate_table_full=!rates.contains_key(&peer) && rates.len()>=256;
                        let rate_exceeded=if rate_table_full {true}else{let rate=rates.entry(peer).or_insert((Instant::now(),0));if rate.0.elapsed()>=Duration::from_secs(1){*rate=(Instant::now(),0);}rate.1=rate.1.saturating_add(1);rate.1>if permissionless(settings.mode){16}else{32}};
                        if bans.contains(&peer) || finality_workers.len()>=4 || rate_exceeded || !finality::validate_query(&request) {
                            let _=swarm.behaviour_mut().finality.send_response(channel,finality::Reply{bundle:vec![],error:"finality_disabled_or_rate_limited".into()});
                        } else {
                            let service=finality_service.clone();
                            finality_workers.spawn(async move {
                                let (reply,wait)=oneshot::channel();
                                let work=FinalityRequest{peer:peer.to_string(),query:request,reply};
                                let response=if service.try_send(work).is_ok() {tokio::time::timeout(Duration::from_secs(7),wait).await.ok().and_then(Result::ok).unwrap_or(finality::Reply{bundle:vec![],error:"finality_timeout".into()})}else{finality::Reply{bundle:vec![],error:"finality_queue_full".into()}};
                                (channel,response)
                            });
                        }
                    },
                    request_response::Message::Response {request_id,response}=>{if let Some(reply)=finality_queries.remove(&request_id){let result=if response.error.is_empty() && response.bundle.len()<=finality::MAX_BUNDLE {Ok(response)} else {Err(if response.error.is_empty(){"invalid_finality_response".into()}else{response.error})};let _=reply.send(result);}},
                },
                SwarmEvent::Behaviour(BehaviourEvent::Finality(request_response::Event::OutboundFailure {request_id,..}))=>{if let Some(reply)=finality_queries.remove(&request_id){let _=reply.send(Err("peer_finality_failed".into()));}},
                SwarmEvent::Behaviour(BehaviourEvent::Submission(request_response::Event::Message {peer,message,..}))=>match message {
                    request_response::Message::Request {request,channel,..}=>{
                        let full=!rates.contains_key(&peer) && rates.len()>=256;
                        let limited=if full {true}else{let rate=rates.entry(peer).or_insert((Instant::now(),0));if rate.0.elapsed()>=Duration::from_secs(1){*rate=(Instant::now(),0);}rate.1=rate.1.saturating_add(1);rate.1>if permissionless(settings.mode){16}else{32}};
                        if !peer_authorized(settings.mode,&allowed,&bans,&peer) || submission_workers.len()>=4 || limited || !submission::validate_request(&request) {
                            let _=swarm.behaviour_mut().submission.send_response(channel,submission::Reply{transaction_hash:String::new(),error:"submission_disabled_or_rate_limited".into()});
                        } else {
                            let service=submission_service.clone();
                            submission_workers.spawn(async move {
                                let (reply,wait)=oneshot::channel();
                                let work=SubmissionRequest{peer:peer.to_string(),request,reply};
                                let response=if service.try_send(work).is_ok() {tokio::time::timeout(Duration::from_secs(7),wait).await.ok().and_then(Result::ok).unwrap_or(submission::Reply{transaction_hash:String::new(),error:"submission_timeout".into()})}else{submission::Reply{transaction_hash:String::new(),error:"submission_queue_full".into()}};
                                (channel,response)
                            });
                        }
                    },
                    request_response::Message::Response {request_id,response}=>{if let Some(reply)=submissions.remove(&request_id){let valid=response.error.is_empty() && response.transaction_hash.len()==64 && response.transaction_hash.bytes().all(|byte|byte.is_ascii_hexdigit());let _=reply.send(if valid {Ok(response)}else{Err("peer_submission_rejected".into())});}},
                },
                SwarmEvent::Behaviour(BehaviourEvent::Submission(request_response::Event::OutboundFailure {request_id,..}))=>{if let Some(reply)=submissions.remove(&request_id){let _=reply.send(Err("peer_submission_failed".into()));}},
                SwarmEvent::Behaviour(BehaviourEvent::Identify(identify::Event::Received {peer_id,info,..}))=>{
                    if peer_authorized(settings.mode,&allowed,&bans,&peer_id) && (!permissionless(settings.mode) || fresh.contains_key(&peer_id)) {
                        for address in info.listen_addrs.into_iter().take(4).filter(|a|network_address(settings.mode,a,false).is_ok()) { let _=journal.remember_address(&peer_id.to_string(),&address.to_string(),now()?); swarm.behaviour_mut().kad.add_address(&peer_id,address); }
                    }
                }
                SwarmEvent::Behaviour(BehaviourEvent::Ping(ping::Event {peer,result:Ok(rtt),..}))=>{ if peer_authorized(settings.mode,&allowed,&bans,&peer) && (!permissionless(settings.mode) || fresh.contains_key(&peer)) { latency.insert(peer,rtt.as_millis() as u64); } }
                SwarmEvent::Behaviour(BehaviourEvent::Kad(kad::Event::RoutingUpdated {peer,addresses,..}))=>{
                    if peer!=local && peer_authorized(settings.mode,&allowed,&bans,&peer) && !swarm.is_connected(&peer) && dialed.len()<256 && dialed.get(&peer).is_none_or(|t|t.elapsed()>Duration::from_secs(5)) {
                        let addresses:Vec<_>=addresses.iter().filter(|a|network_address(settings.mode,a,false).is_ok()).take(4).cloned().collect();
                        dialed.insert(peer,Instant::now());
                        if !addresses.is_empty() { let _=swarm.dial(DialOpts::peer_id(peer).addresses(addresses).build()); }
                        if permissionless(settings.mode) && queries.len()<64 { queries.insert(swarm.behaviour_mut().kad.get_record(record_key(&peer,epoch_capabilities))); }
                    }
                }
                SwarmEvent::Behaviour(BehaviourEvent::Kad(kad::Event::InboundRequest {request:kad::InboundRequest::PutRecord {record:Some(record),..}}))=>{
                    if ingest(&record,settings.mode,&allowed,&bans,&mut fresh,(&mut journal,capability_journal.as_mut(),&identity)).is_ok() { let _=swarm.behaviour_mut().kad.store_mut().put(record); }
                }
                SwarmEvent::Behaviour(BehaviourEvent::Kad(kad::Event::OutboundQueryProgressed {id,result,step,..}))=>{
                    if step.last { queries.remove(&id); }
                    if let kad::QueryResult::GetRecord(Ok(kad::GetRecordOk::FoundRecord(found)))=result { let _=ingest(&found.record,settings.mode,&allowed,&bans,&mut fresh,(&mut journal,capability_journal.as_mut(),&identity)); }
                }
                _=>{}
            }
        }
        let time = now()?;
        let mut peer_nodes = allowed.clone();
        if permissionless(settings.mode) {
            for (peer, record) in &fresh {
                if record.expiry > time {
                    peer_nodes.insert(*peer, record.node.clone());
                }
            }
        }
        let mut peers: Vec<_> = peer_nodes
            .iter()
            .filter(|(peer, _)| **peer != local)
            .map(|(peer, node)| PeerStatus {
                path: peer_path(connections.get(peer)).into(),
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
        let external_addresses: Vec<_> = swarm
            .external_addresses()
            .filter(|address| network_address(settings.mode, address, false).is_ok())
            .take(4)
            .map(ToString::to_string)
            .collect();
        let relay_addresses: Vec<_> = swarm
            .listeners()
            .filter(|address| is_relay_address(address))
            .take(4)
            .map(ToString::to_string)
            .collect();
        let relay = if relay_targets.is_empty() {
            "not-configured"
        } else if relay_addresses.is_empty() {
            "connecting"
        } else {
            "reserved"
        };
        state.send_replace(Snapshot {
            peer_id: local.to_string(),
            listeners: swarm.listeners().take(4).map(ToString::to_string).collect(),
            peers,
            reachability: reachability.clone(),
            external_addresses,
            relay_addresses,
            upnp: upnp_status.clone(),
            relay: relay.into(),
        });
    }
    Ok(())
}
struct Fresh {
    expiry: u64,
    id: [u8; 32],
    sequence: u64,
    node: String,
    roots: Vec<String>,
    compute: bool,
}
fn ingest(
    record: &kad::Record,
    mode: NetworkMode,
    allowed: &HashMap<PeerId, String>,
    bans: &HashSet<PeerId>,
    fresh: &mut HashMap<PeerId, Fresh>,
    replay: (
        &mut Journal,
        Option<&mut dainet_accounting::capability::Journal>,
        &Identity,
    ),
) -> Result<()> {
    let (journal, capability_journal, identity) = replay;
    let epoch_capabilities = capability_journal.is_some();
    let time = now()?;
    let verified = dainet_protocol::verify(&record.value, 1, time)?;
    let body = verified.body();
    let node = format!("ed25519:{}", hex::encode(&body.issuer));
    let peer = node_peer(&node)?;
    if (invited(mode) && !allowed.contains_key(&peer))
        || bans.contains(&peer)
        || record.key != record_key(&peer, epoch_capabilities)
        || body.version != if epoch_capabilities { 2 } else { 1 }
        || body.expires_at - body.issued_at > 60
    {
        bail!("unauthorized capability record");
    }
    if permissionless(mode) && !fresh.contains_key(&peer) && fresh.len() >= 256 {
        bail!("permissionless capability cache full");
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
    if let Some(journal) = capability_journal.as_ref() {
        journal.check_clock(identity, time)?;
    }
    if fresh
        .get(&peer)
        .is_none_or(|record| record.id != verified.id())
    {
        if let Some(epoch_journal) = capability_journal {
            epoch_journal.accept(identity, &verified, time)?;
        } else {
            journal.accept(&verified, time)?;
        }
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
            node,
            roots: capability.model_roots,
            compute: capability.sharing,
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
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
    fn public_relay_quotas_are_bounded() {
        let config = relay_config();
        assert_eq!(config.max_reservations, 32);
        assert_eq!(config.max_reservations_per_peer, 1);
        assert_eq!(config.max_circuits, 8);
        assert_eq!(config.max_circuits_per_peer, 2);
        assert_eq!(config.max_circuit_duration, Duration::from_secs(60));
        assert_eq!(config.max_circuit_bytes, 64 * 1024);
    }

    #[test]
    fn capability_addresses_keep_direct_and_relay_fallbacks() {
        let relay_peer = node_peer(&Identity::generate().node_id()).unwrap();
        let direct_tcp: Multiaddr = "/ip4/8.8.8.8/tcp/30333".parse().unwrap();
        let direct_quic: Multiaddr = "/ip4/8.8.4.4/udp/30333/quic-v1".parse().unwrap();
        let relay: Multiaddr = format!("/ip4/203.0.113.10/tcp/30333/p2p/{relay_peer}/p2p-circuit")
            .parse()
            .unwrap();
        let local: Multiaddr = "/ip4/192.168.1.20/tcp/30333".parse().unwrap();
        let wildcard: Multiaddr = "/ip4/0.0.0.0/tcp/30333".parse().unwrap();
        let selected = advertised_addresses(
            NetworkMode::Production,
            vec![direct_tcp.clone(), direct_quic.clone(), direct_tcp],
            vec![wildcard, local.clone(), relay.clone()],
        );
        assert_eq!(selected.len(), 4);
        assert!(selected.contains(&direct_quic.to_string()));
        assert!(selected.contains(&relay.to_string()));
        assert!(selected.contains(&local.to_string()));
        assert!(!selected.iter().any(|address| address.contains("0.0.0.0")));
    }

    #[test]
    fn connection_path_reports_direct_relay_and_upgrade_states() {
        assert_eq!(peer_path(None), "disconnected");
        let first = ConnectionId::new_unchecked(1);
        let second = ConnectionId::new_unchecked(2);
        let mut paths = HashMap::from([(first, true)]);
        assert_eq!(peer_path(Some(&paths)), "relay");
        paths.insert(second, false);
        assert_eq!(peer_path(Some(&paths)), "mixed");
        paths.remove(&first);
        assert_eq!(peer_path(Some(&paths)), "direct");
    }

    #[test]
    fn permissionless_testnet_has_no_contributor_allowlist_and_accepts_dns_bootstrap() {
        let identity = Identity::generate();
        let peer = node_peer(&identity.node_id()).unwrap();
        let settings = Settings {
            mode: NetworkMode::PermissionlessTestnet,
            serve_storage: false,
            serve_compute: false,
            listen: vec!["/ip4/0.0.0.0/tcp/30333".into()],
            bootstrap: vec![format!("/dns4/bootstrap.example.org/tcp/30333/p2p/{peer}")],
            allowlist: vec![],
        };
        settings.validate().unwrap();
        let mut invalid = settings.clone();
        invalid.allowlist.push(identity.node_id());
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn public_testnet_accepts_explicit_public_ip_but_remains_invited() {
        let identity = Identity::generate();
        let peer = node_peer(&identity.node_id()).unwrap();
        let mut settings = Settings {
            mode: NetworkMode::PublicTestnet,
            serve_storage: false,
            serve_compute: false,
            listen: vec!["/ip4/0.0.0.0/tcp/30333".into()],
            bootstrap: vec![format!("/ip4/8.8.8.8/tcp/30333/p2p/{peer}")],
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

    #[tokio::test]
    async fn authenticated_peers_exchange_bounded_finality_queries() {
        let server_identity = Identity::generate();
        let client_identity = Identity::generate();
        let server_node = server_identity.node_id();
        let client_node = client_identity.node_id();
        let dispatch = dainet_protocol::settlement::ProviderDispatch {
            version: 1,
            network_id: "transport-test".into(),
            profile_fingerprint: "11".repeat(32),
            execution: Some(dainet_protocol::settlement::ProviderExecution {
                payer: client_identity.public_key().to_vec(),
                intent: vec![3; 32],
                prompt: "encrypted prompt".into(),
                maximum_output_tokens: 2,
            }),
        };
        let at = now().unwrap();
        let signed_dispatch = dainet_protocol::sign(
            &client_identity,
            20,
            1,
            at,
            at + 60,
            dispatch.encode_to_vec(),
        )
        .unwrap();
        let server_peer = node_peer(&server_node).unwrap();
        let root = std::env::temp_dir().join(format!(
            "dainet-p2p-finality-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();

        let services = |name: &str| {
            let store = Arc::new(Mutex::new(
                dainet_store::Store::open(&root.join(name), 1_048_576).unwrap(),
            ));
            let (execution, execution_rx) = mpsc::channel(1);
            let (finality, finality_rx) = mpsc::channel(1);
            let (submission, submission_rx) = mpsc::channel(1);
            (
                LocalServices {
                    store,
                    registry: None,
                    execution,
                    finality,
                    submission,
                },
                execution_rx,
                finality_rx,
                submission_rx,
            )
        };
        let settings = |bootstrap| Settings {
            mode: NetworkMode::Private,
            serve_storage: false,
            serve_compute: false,
            listen: vec!["/ip4/127.0.0.1/tcp/0".into()],
            bootstrap,
            allowlist: vec![server_node.clone(), client_node.clone()],
        };
        let options = StartOptions {
            epoch_capabilities: false,
            relays: vec![],
            serve_relay: false,
            ingress: 1_048_576,
            egress: 1_048_576,
        };
        let (server_services, mut server_execution, mut server_finality, mut server_submission) =
            services("server-cache");
        let (server, server_task) = start(
            settings(vec![]),
            options.clone(),
            server_identity,
            &root.join("server.sqlite3"),
            server_services,
        )
        .unwrap();
        let listener = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if let Some(listener) = server.snapshot().listeners.first() {
                    break listener.clone();
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let (client_services, _client_execution, _client_finality, _client_submission) =
            services("client-cache");
        let (client, client_task) = start(
            settings(vec![format!("{listener}/p2p/{server_peer}")]),
            options,
            client_identity,
            &root.join("client.sqlite3"),
            client_services,
        )
        .unwrap();
        let responder = tokio::spawn(async move {
            let request = server_finality.recv().await.unwrap();
            request
                .reply
                .send(finality::Reply {
                    bundle: br#"{"schema_version":1}"#.to_vec(),
                    error: String::new(),
                })
                .unwrap();
        });
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if client
                    .snapshot()
                    .peers
                    .iter()
                    .any(|peer| peer.peer_id == server_peer.to_string() && peer.connected)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let query = finality::Query {
            account: vec![1; 32],
            height: 3,
            policy: vec![2; 32],
            watches: vec![finality::Watch {
                payer: vec![3; 32],
                intent: vec![4; 32],
            }],
            maximum_headers: 1,
            headers_only: false,
            catalog_genesis: vec![],
            catalog_policies: vec![],
        };
        let reply = client.finality(server_peer, query).await.unwrap();
        assert_eq!(reply.bundle, br#"{"schema_version":1}"#);
        responder.await.unwrap();
        let responder = tokio::spawn(async move {
            let request = server_submission.recv().await.unwrap();
            assert_eq!(request.peer, node_peer(&client_node).unwrap().to_string());
            assert_eq!(request.request.transaction, b"bounded signed transaction");
            request
                .reply
                .send(submission::Reply {
                    transaction_hash: "ab".repeat(32),
                    error: String::new(),
                })
                .unwrap();
        });
        assert!(client
            .submit(
                server_peer,
                submission::Request {
                    transaction: vec![]
                }
            )
            .await
            .is_err());
        let response = client
            .submit(
                server_peer,
                submission::Request {
                    transaction: b"bounded signed transaction".to_vec(),
                },
            )
            .await
            .unwrap();
        assert_eq!(response.transaction_hash, "ab".repeat(32));
        responder.await.unwrap();
        // Exercise the new route over a real authenticated encrypted connection.
        // The handler validates transport only; daemon admission is tested separately.
        let responder = tokio::spawn(async move {
            let incoming = server_execution.recv().await.unwrap();
            assert_eq!(incoming.request.operation, 67);
            let verified =
                dainet_protocol::verify(&incoming.request.data, 20, now().unwrap()).unwrap();
            assert_eq!(
                incoming.peer,
                node_peer(&format!("ed25519:{}", hex::encode(&verified.body().issuer)))
                    .unwrap()
                    .to_string()
            );
            assert_eq!(verified.body().payload, dispatch.encode_to_vec());
            incoming
                .reply
                .send(transfer::Response {
                    data: b"transport-only".to_vec(),
                    ..Default::default()
                })
                .unwrap();
        });
        let reply = client
            .transfer(transfer::Request {
                operation: 67,
                id: hex::encode([3; 32]),
                data: signed_dispatch,
                peer: server_peer.to_string(),
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(reply.error.is_empty());
        assert_eq!(reply.data, b"transport-only");
        responder.await.unwrap();
        client.ban(server_peer.to_string(), true).await.unwrap();
        assert!(client
            .submit(
                server_peer,
                submission::Request {
                    transaction: vec![1]
                }
            )
            .await
            .is_err());
        client.stop().await;
        server.stop().await;
        client_task.await.unwrap().unwrap();
        server_task.await.unwrap().unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod epoch_transport_tests {
    use super::*;
    async fn discovery(listen: &str) {
        let identities = [
            Identity::generate(),
            Identity::generate(),
            Identity::generate(),
        ];
        let nodes = identities.iter().map(Identity::node_id).collect::<Vec<_>>();
        let peers = identities
            .iter()
            .map(|i| node_peer(&i.node_id()).unwrap())
            .collect::<Vec<_>>();
        let root = std::env::temp_dir().join(format!(
            "dainet-capability-transport-{}",
            hex::encode(identities[0].public_key())
        ));
        std::fs::create_dir(&root).unwrap();
        let mut handles = Vec::new();
        let mut tasks = Vec::new();
        let mut receivers = Vec::new();
        let mut bootstrap = Vec::new();
        for (index, identity) in identities.into_iter().enumerate() {
            let (execution, execution_rx) = mpsc::channel(1);
            let (finality, finality_rx) = mpsc::channel(1);
            let (submission, submission_rx) = mpsc::channel(1);
            receivers.push((execution_rx, finality_rx, submission_rx));
            let services = LocalServices {
                store: Arc::new(Mutex::new(
                    dainet_store::Store::open(&root.join(format!("cache-{index}")), 1_048_576)
                        .unwrap(),
                )),
                registry: None,
                execution,
                finality,
                submission,
            };
            let (handle, task) = start(
                Settings {
                    mode: NetworkMode::PublicTestnet,
                    serve_storage: false,
                    serve_compute: false,
                    listen: vec![listen.into()],
                    bootstrap: bootstrap.clone(),
                    allowlist: nodes.clone(),
                },
                StartOptions {
                    epoch_capabilities: index < 2,
                    relays: vec![],
                    serve_relay: false,
                    ingress: 1_048_576,
                    egress: 1_048_576,
                },
                identity,
                &root.join(format!("node-{index}.sqlite3")),
                services,
            )
            .unwrap();
            if index == 0 {
                let address = tokio::time::timeout(Duration::from_secs(5), async {
                    loop {
                        if let Some(value) = handle.snapshot().listeners.first() {
                            break value.clone();
                        }
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                })
                .await
                .unwrap();
                bootstrap.push(format!("{address}/p2p/{}", peers[0]));
            }
            handles.push(handle);
            tasks.push(task);
        }
        tokio::time::timeout(Duration::from_secs(25), async {
            loop {
                let fresh = |i: usize, j: usize| {
                    handles[i].snapshot().peers.iter().any(|p| {
                        p.peer_id == peers[j].to_string() && p.connected && p.signed_record_fresh
                    })
                };
                if fresh(0, 1) && fresh(1, 0) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap();
        assert!(handles[0]
            .snapshot()
            .peers
            .iter()
            .find(|p| p.peer_id == peers[2].to_string())
            .is_some_and(|p| !p.signed_record_fresh));
        assert!(root.join("node-0.capabilities.sqlite3").is_file());
        assert!(root.join("node-1.capabilities.sqlite3").is_file());
        assert!(!root.join("node-2.capabilities.sqlite3").exists());
        for handle in handles {
            handle.stop().await;
        }
        for task in tasks {
            tokio::time::timeout(Duration::from_secs(3), task)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
        }
        std::fs::remove_dir_all(root).unwrap();
    }
    // Run in a network-disabled development container: peers communicate over
    // real loopback sockets while AutoNAT/UPnP cannot reach an outside gateway.
    #[tokio::test]
    #[ignore = "requires a network-disabled container"]
    async fn epoch_capabilities_real_tcp_and_legacy_separation() {
        discovery("/ip4/127.0.0.1/tcp/0").await;
    }
    #[tokio::test]
    #[ignore = "requires a network-disabled container"]
    async fn epoch_capabilities_real_quic_and_legacy_separation() {
        discovery("/ip4/127.0.0.1/udp/0/quic-v1").await;
    }
}
