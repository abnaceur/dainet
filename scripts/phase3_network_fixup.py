#!/usr/bin/env python3
from pathlib import Path


def replace_once(path: str, old: str, new: str) -> None:
    p = Path(path)
    text = p.read_text()
    if text.count(old) != 1:
        raise SystemExit(f"expected one fixup anchor in {path}, found {text.count(old)}")
    p.write_text(text.replace(old, new, 1))

p2p = "crates/p2p/src/lib.rs"

# Accept authenticated relay circuit addresses while keeping direct transport
# validation strict. A relay circuit must contain exactly one relay peer before
# /p2p-circuit and is never accepted in private mode.
replace_once(
    p2p,
    '''    if matches!(parts.last(), Some(Protocol::P2p(_))) {\n        parts.pop();\n    }\n    if !matches!(\n        parts.as_slice(),''',
    '''    if matches!(parts.last(), Some(Protocol::P2p(_))) {\n        parts.pop();\n    }\n    if matches!(parts.last(), Some(Protocol::P2pCircuit)) {\n        if mode == NetworkMode::Private {\n            bail!("private mode cannot use relay circuit addresses");\n        }\n        parts.pop();\n        if !matches!(parts.pop(), Some(Protocol::P2p(_))) {\n            bail!("relay circuit address must name its relay peer");\n        }\n    }\n    if !matches!(\n        parts.as_slice(),''',
)
replace_once(
    p2p,
    '''                | Protocol::QuicV1\n                | Protocol::P2p(_)''',
    '''                | Protocol::QuicV1\n                | Protocol::P2p(_)\n                | Protocol::P2pCircuit''',
)

# Resolve DNS around the complete direct transport so DNS TCP and DNS QUIC
# addresses both reach their authenticated underlying transport. Relay circuit
# addresses remain handled by relay_transport before Noise/Yamux.
replace_once(
    p2p,
    '''    let tcp = libp2p::dns::tokio::Transport::system(\n        tcp::tokio::Transport::new(tcp::Config::default().nodelay(true)),\n    )?;\n    let tcp = relay_transport\n        .or_transport(tcp)\n        .upgrade(libp2p::core::upgrade::Version::V1Lazy)\n        .authenticate(noise::Config::new(&key)?)\n        .multiplex(yamux::Config::default());\n    let quic = libp2p::quic::tokio::Transport::new(libp2p::quic::Config::new(&key));\n    let transport = tcp\n        .or_transport(quic)''',
    '''    let tcp = tcp::tokio::Transport::new(tcp::Config::default().nodelay(true));\n    let tcp = relay_transport\n        .or_transport(tcp)\n        .upgrade(libp2p::core::upgrade::Version::V1Lazy)\n        .authenticate(noise::Config::new(&key)?)\n        .multiplex(yamux::Config::default());\n    let quic = libp2p::quic::tokio::Transport::new(libp2p::quic::Config::new(&key));\n    let transport = libp2p::dns::tokio::Transport::system(tcp.or_transport(quic))?''',
)

# Do not advertise wildcard listener addresses as reachable capabilities; relay
# reservations and concrete direct addresses remain eligible.
replace_once(
    p2p,
    '''addresses:swarm.listeners().take(4).map(ToString::to_string).collect(),''',
    '''addresses:swarm.listeners().filter(|a|network_address(settings.mode,a,false).is_ok()).take(4).map(ToString::to_string).collect(),''',
)

# An unknown permissionless transport identity may connect for discovery, but it
# cannot consume storage/compute until it has published a fresh signed capability.
replace_once(
    p2p,
    '''if bans.contains(&peer) || workers.len()>=4 || rate_exceeded ||''',
    '''if bans.contains(&peer) || (settings.mode==NetworkMode::PermissionlessTestnet && !fresh.contains_key(&peer)) || workers.len()>=4 || rate_exceeded ||''',
)

# Every relay in the pinned profile is validated by start(). A relay operator
# skips only the client reservation to itself after validation, while still
# serving inbound relay reservations under the bounded relay behaviour.
replace_once(
    p2p,
    '''    for configured in &relays {\n        let address: Multiaddr = configured.parse()?;\n        let circuit = address.clone().with(Protocol::P2pCircuit);\n        let _ = swarm.dial(address);\n        swarm.listen_on(circuit)?;\n    }''',
    '''    for configured in &relays {\n        let address: Multiaddr = configured.parse()?;\n        if address.iter().last().is_some_and(|p| matches!(p,Protocol::P2p(peer) if peer==local)) { continue; }\n        let circuit = address.clone().with(Protocol::P2pCircuit);\n        let _ = swarm.dial(address);\n        swarm.listen_on(circuit)?;\n    }''',
)

# Keep the production relay set intentionally small and bounded independently
# from the bootstrap endpoint bound.
profile = "crates/api/src/public_profile.rs"
replace_once(
    profile,
    '''const MAX_ENDPOINTS: usize = 8;\nconst MAX_NETWORK_ID: usize = 64;''',
    '''const MAX_ENDPOINTS: usize = 8;\nconst MAX_RELAYS: usize = 4;\nconst MAX_NETWORK_ID: usize = 64;''',
)
replace_once(profile, '|| self.relays.len() > MAX_ENDPOINTS', '|| self.relays.len() > MAX_RELAYS')

# Relay authority comes only from the pinned profile; all profile relay endpoints
# are passed into p2p validation, including the local relay endpoint.
daemon = "crates/daemon/src/main.rs"
replace_once(
    daemon,
    '''        let relays=config.network_profile.as_ref().map(|p|p.relays.clone()).unwrap_or_default();\n        let serve_relay=relays.iter().any(|value| value.ends_with(&format!("/p2p/{local_peer}")));\n        let (handle, task) = dainet_p2p::start(\n            settings,\n            relays,''',
    '''        let relays=config.network_profile.as_ref().map(|p|p.relays.clone()).unwrap_or_default();\n        let serve_relay=relays.iter().any(|value| value.ends_with(&format!("/p2p/{local_peer}")));\n        let (handle, task) = dainet_p2p::start(\n            settings,\n            relays,''',
)

# Keep the public entry point and internal task below the workspace's strict
# Clippy argument-count ceiling. Transport deployment knobs travel as one typed
# object; the internal run loop receives one already-validated runtime bundle.
replace_once(
    p2p,
    '''pub fn start(\n    settings: Settings,\n    relays: Vec<String>,\n    serve_relay: bool,\n    identity: Identity,\n    database: &Path,\n    services: LocalServices,\n    ingress: u64,\n    egress: u64,\n) -> Result<(Handle, tokio::task::JoinHandle<Result<()>>)> {\n    settings.validate()?;''',
    '''#[derive(Clone, Debug)]\npub struct StartOptions {\n    pub relays: Vec<String>,\n    pub serve_relay: bool,\n    pub ingress: u64,\n    pub egress: u64,\n}\nstruct RuntimeConfig {\n    settings: Settings,\n    relays: Vec<String>,\n    serve_relay: bool,\n    limits: bandwidth::Limits,\n}\npub fn start(\n    settings: Settings,\n    options: StartOptions,\n    identity: Identity,\n    database: &Path,\n    services: LocalServices,\n) -> Result<(Handle, tokio::task::JoinHandle<Result<()>>)> {\n    let StartOptions { relays, serve_relay, ingress, egress } = options;\n    settings.validate()?;''',
)
replace_once(
    p2p,
    '''    let task = tokio::spawn(run(\n        settings, relays, serve_relay, identity, journal, receiver, state, services, limits,\n    ));''',
    '''    let runtime = RuntimeConfig { settings, relays, serve_relay, limits };\n    let task = tokio::spawn(run(runtime, identity, journal, receiver, state, services));''',
)
replace_once(
    p2p,
    '''async fn run(\n    settings: Settings,\n    relays: Vec<String>,\n    serve_relay: bool,\n    identity: Identity,\n    mut journal: Journal,\n    mut commands: mpsc::Receiver<Command>,\n    state: watch::Sender<Snapshot>,\n    services: LocalServices,\n    limits: bandwidth::Limits,\n) -> Result<()> {\n    let LocalServices {''',
    '''async fn run(\n    runtime: RuntimeConfig,\n    identity: Identity,\n    mut journal: Journal,\n    mut commands: mpsc::Receiver<Command>,\n    state: watch::Sender<Snapshot>,\n    services: LocalServices,\n) -> Result<()> {\n    let RuntimeConfig { settings, relays, serve_relay, limits } = runtime;\n    let LocalServices {''',
)
replace_once(
    daemon,
    '''            settings,\n            relays,\n            serve_relay,\n            network_identity,''',
    '''            settings,\n            dainet_p2p::StartOptions {\n                relays,\n                serve_relay,\n                ingress: config.resources.ingress_bytes_per_second,\n                egress: config.resources.egress_bytes_per_second,\n            },\n            network_identity,''',
)
replace_once(
    daemon,
    '''            },\n            config.resources.ingress_bytes_per_second,\n            config.resources.egress_bytes_per_second,\n        )?;''',
    '''            },\n        )?;''',
)
