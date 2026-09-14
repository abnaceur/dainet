#!/usr/bin/env python3
from pathlib import Path


def replace_once(path: str, old: str, new: str) -> None:
    p = Path(path)
    text = p.read_text()
    if text.count(old) != 1:
        raise SystemExit(f"expected one anchor in {path}, found {text.count(old)}")
    p.write_text(text.replace(old, new, 1))

# Enable the reviewed libp2p transports/protocols used by the public network path.
replace_once(
    "Cargo.toml",
    'libp2p = { version = "=0.55.0", features = ["tokio", "tcp", "noise", "yamux", "quic", "kad", "identify", "ping", "macros", "autonat", "request-response"] }',
    'libp2p = { version = "=0.55.0", features = ["tokio", "tcp", "dns", "noise", "yamux", "quic", "kad", "identify", "ping", "macros", "autonat", "request-response", "relay", "dcutr"] }',
)

p2p = "crates/p2p/src/lib.rs"
replace_once(
    p2p,
    '''use libp2p::{\n    allow_block_list, autonat, connection_limits, identify,\n    kad::{\n        self,\n        store::{MemoryStore, MemoryStoreConfig, RecordStore},\n    },\n    multiaddr::Protocol,\n    noise, ping, request_response,\n    swarm::{dial_opts::DialOpts, NetworkBehaviour, SwarmEvent},\n    tcp, yamux, Multiaddr, PeerId, StreamProtocol, Transport,\n};''',
    '''use libp2p::{\n    allow_block_list, autonat, connection_limits, dcutr, identify,\n    kad::{\n        self,\n        store::{MemoryStore, MemoryStoreConfig, RecordStore},\n    },\n    multiaddr::Protocol,\n    noise, ping, relay, request_response,\n    swarm::{behaviour::toggle::Toggle, dial_opts::DialOpts, NetworkBehaviour, SwarmEvent},\n    tcp, yamux, Multiaddr, PeerId, StreamProtocol, Transport,\n};''',
)

start = Path(p2p).read_text().index("impl Settings {")
end = Path(p2p).read_text().index("pub fn node_peer")
text = Path(p2p).read_text()
new_settings = r'''impl Settings {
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
            NetworkMode::PermissionlessTestnet => {
                if !self.allowlist.is_empty() {
                    bail!("permissionless-testnet must not use a contributor allowlist");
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
            if self.mode != NetworkMode::PermissionlessTestnet && !allowed.contains(&peer) {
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
            NetworkMode::PublicTestnet | NetworkMode::PermissionlessTestnet
                if !ip.is_multicast()
                    && !ip.is_broadcast()
                    && (listener || !ip.is_unspecified()) => {}
            NetworkMode::PublicTestnet | NetworkMode::PermissionlessTestnet => {
                bail!("invalid public network IPv4 address")
            }
        },
        Some(Protocol::Ip6(ip)) => match mode {
            NetworkMode::Private
                if ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00 => {}
            NetworkMode::Private => {
                bail!("private mode only accepts explicit loopback or private IP addresses")
            }
            NetworkMode::PublicTestnet | NetworkMode::PermissionlessTestnet
                if !ip.is_multicast() && (listener || !ip.is_unspecified()) => {}
            NetworkMode::PublicTestnet | NetworkMode::PermissionlessTestnet => {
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
        )
    }) {
        bail!("unsupported transport address");
    }
    Ok(())
}

fn invited(mode: NetworkMode) -> bool {
    mode != NetworkMode::PermissionlessTestnet
}

fn peer_authorized(
    mode: NetworkMode,
    allowed: &HashMap<PeerId, String>,
    bans: &HashSet<PeerId>,
    peer: &PeerId,
) -> bool {
    !bans.contains(peer) && (!invited(mode) || allowed.contains_key(peer))
}

fn validate_relays(mode: NetworkMode, relays: &[String], allowed: &HashMap<PeerId, String>) -> Result<()> {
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
'''
Path(p2p).write_text(text[:start] + new_settings + text[end:])

replace_once(
    p2p,
    '''pub enum NetworkMode {\n    #[default]\n    Private,\n    PublicTestnet,\n}''',
    '''pub enum NetworkMode {\n    #[default]\n    Private,\n    PublicTestnet,\n    PermissionlessTestnet,\n}''',
)

replace_once(
    p2p,
    '''#[derive(NetworkBehaviour)]\nstruct Behaviour {\n    transfer: request_response::Behaviour<transfer::Codec>,\n    kad: kad::Behaviour<MemoryStore>,\n    identify: identify::Behaviour,\n    ping: ping::Behaviour,\n    autonat: autonat::Behaviour,\n    limits: connection_limits::Behaviour,\n    allowed: allow_block_list::Behaviour<allow_block_list::AllowedPeers>,\n}''',
    '''#[derive(NetworkBehaviour)]\nstruct Behaviour {\n    transfer: request_response::Behaviour<transfer::Codec>,\n    kad: kad::Behaviour<MemoryStore>,\n    identify: identify::Behaviour,\n    ping: ping::Behaviour,\n    autonat: autonat::Behaviour,\n    limits: connection_limits::Behaviour,\n    allowed: Toggle<allow_block_list::Behaviour<allow_block_list::AllowedPeers>>,\n    blocked: allow_block_list::Behaviour<allow_block_list::BlockedPeers>,\n    relay_client: Toggle<relay::client::Behaviour>,\n    relay_server: Toggle<relay::Behaviour>,\n    dcutr: Toggle<dcutr::Behaviour>,\n}''',
)

replace_once(
    p2p,
    '''pub fn start(\n    settings: Settings,\n    identity: Identity,''',
    '''pub fn start(\n    settings: Settings,\n    relays: Vec<String>,\n    serve_relay: bool,\n    identity: Identity,''',
)
replace_once(
    p2p,
    '''    let task = tokio::spawn(run(\n        settings, identity, journal, receiver, state, services, limits,\n    ));''',
    '''    let allowed = settings\n        .allowlist\n        .iter()\n        .map(|s| Ok((node_peer(s)?, s.clone())))\n        .collect::<Result<HashMap<_, _>>>()?;\n    validate_relays(settings.mode, &relays, &allowed)?;\n    if settings.mode == NetworkMode::Private && serve_relay {\n        bail!("private mode cannot serve as a public relay");\n    }\n    let task = tokio::spawn(run(\n        settings, relays, serve_relay, identity, journal, receiver, state, services, limits,\n    ));''',
)
replace_once(
    p2p,
    '''async fn run(\n    settings: Settings,\n    identity: Identity,''',
    '''async fn run(\n    settings: Settings,\n    relays: Vec<String>,\n    serve_relay: bool,\n    identity: Identity,''',
)

old_setup = '''    let mut kad = kad::Behaviour::with_config(local, dht_store, config);\n    kad.set_mode(Some(kad::Mode::Server));\n    let mut allow = allow_block_list::Behaviour::<allow_block_list::AllowedPeers>::default();\n    for peer in allowed.keys().filter(|p| !bans.contains(p)) {\n        allow.allow_peer(*peer);\n    }\n    let behaviour = Behaviour {\n        transfer: request_response::Behaviour::with_codec(\n            transfer::Codec,\n            [(\n                StreamProtocol::new("/dainet/store/1"),\n                request_response::ProtocolSupport::Full,\n            )],\n            request_response::Config::default()\n                .with_request_timeout(Duration::from_secs(2))\n                .with_max_concurrent_streams(8),\n        ),\n        kad,\n        identify: identify::Behaviour::new(identify::Config::new(\n            "/dainet/identify/6".into(),\n            key.public(),\n        )),\n        ping: ping::Behaviour::new(ping::Config::new().with_interval(Duration::from_secs(5))),\n        autonat: autonat::Behaviour::new(local, Default::default()),\n        limits: connection_limits::Behaviour::new(\n            connection_limits::ConnectionLimits::default()\n                .with_max_pending_incoming(Some(8))\n                .with_max_pending_outgoing(Some(8))\n                .with_max_established(Some(64))\n                .with_max_established_per_peer(Some(2)),\n        ),\n        allowed: allow,\n    };\n    let tcp = tcp::tokio::Transport::new(tcp::Config::default().nodelay(true))\n        .upgrade(libp2p::core::upgrade::Version::V1Lazy)\n        .authenticate(noise::Config::new(&key)?)\n        .multiplex(yamux::Config::default());\n    let quic = libp2p::quic::tokio::Transport::new(libp2p::quic::Config::new(&key));\n    let transport = tcp\n        .or_transport(quic)'''
new_setup = '''    let mut kad = kad::Behaviour::with_config(local, dht_store, config);\n    kad.set_mode(Some(kad::Mode::Server));\n    let mut allow = allow_block_list::Behaviour::<allow_block_list::AllowedPeers>::default();\n    for peer in allowed.keys().filter(|p| !bans.contains(p)) {\n        allow.allow_peer(*peer);\n    }\n    let mut blocked = allow_block_list::Behaviour::<allow_block_list::BlockedPeers>::default();\n    for peer in &bans {\n        blocked.block_peer(*peer);\n    }\n    let public = settings.mode != NetworkMode::Private;\n    let (relay_transport, relay_client) = relay::client::new(local);\n    let behaviour = Behaviour {\n        transfer: request_response::Behaviour::with_codec(\n            transfer::Codec,\n            [(\n                StreamProtocol::new("/dainet/store/1"),\n                request_response::ProtocolSupport::Full,\n            )],\n            request_response::Config::default()\n                .with_request_timeout(Duration::from_secs(2))\n                .with_max_concurrent_streams(8),\n        ),\n        kad,\n        identify: identify::Behaviour::new(identify::Config::new(\n            "/dainet/identify/6".into(),\n            key.public(),\n        )),\n        ping: ping::Behaviour::new(ping::Config::new().with_interval(Duration::from_secs(5))),\n        autonat: autonat::Behaviour::new(local, Default::default()),\n        limits: connection_limits::Behaviour::new(\n            connection_limits::ConnectionLimits::default()\n                .with_max_pending_incoming(Some(8))\n                .with_max_pending_outgoing(Some(8))\n                .with_max_established(Some(64))\n                .with_max_established_per_peer(Some(2)),\n        ),\n        allowed: Toggle::from(invited(settings.mode).then_some(allow)),\n        blocked,\n        relay_client: Toggle::from(public.then_some(relay_client)),\n        relay_server: Toggle::from(serve_relay.then(|| relay::Behaviour::new(local, relay::Config::default()))),\n        dcutr: Toggle::from(public.then(|| dcutr::Behaviour::new(local))),\n    };\n    let tcp = libp2p::dns::tokio::Transport::system(\n        tcp::tokio::Transport::new(tcp::Config::default().nodelay(true)),\n    )?;\n    let tcp = relay_transport\n        .or_transport(tcp)\n        .upgrade(libp2p::core::upgrade::Version::V1Lazy)\n        .authenticate(noise::Config::new(&key)?)\n        .multiplex(yamux::Config::default());\n    let quic = libp2p::quic::tokio::Transport::new(libp2p::quic::Config::new(&key));\n    let transport = tcp\n        .or_transport(quic)'''
replace_once(p2p, old_setup, new_setup)

replace_once(
    p2p,
    '''    for address in &settings.bootstrap {\n        let mut address: Multiaddr = address.parse()?;\n        let Some(Protocol::P2p(peer)) = address.pop() else {\n            unreachable!()\n        };\n        if !bans.contains(&peer) {\n            journal.remember_address(&peer.to_string(), &address.to_string(), now()?)?;\n            swarm\n                .behaviour_mut()\n                .kad\n                .add_address(&peer, address.clone());\n            let _ = swarm.dial(DialOpts::peer_id(peer).addresses(vec![address]).build());\n        }\n    }''',
    '''    for configured in &settings.bootstrap {\n        let mut address: Multiaddr = configured.parse()?;\n        let Some(Protocol::P2p(peer)) = address.pop() else {\n            unreachable!()\n        };\n        if !bans.contains(&peer) {\n            journal.remember_address(&peer.to_string(), &address.to_string(), now()?)?;\n            swarm.behaviour_mut().kad.add_address(&peer, address.clone());\n            let _ = swarm.dial(DialOpts::peer_id(peer).addresses(vec![address]).build());\n        }\n    }\n    for configured in &relays {\n        let address: Multiaddr = configured.parse()?;\n        let circuit = address.clone().with(Protocol::P2pCircuit);\n        let _ = swarm.dial(address);\n        swarm.listen_on(circuit)?;\n    }''',
)

# Convert the allow-list checks into role-aware contributor admission and hard bans.
replace_once(p2p, 'if allowed.contains_key(&peer) && !bans.contains(&peer) && transfers.len()<8', 'if peer_authorized(settings.mode,&allowed,&bans,&peer) && transfers.len()<8')
replace_once(p2p, 'if !allowed.contains_key(&peer) { bail!("peer is not in this invited network"); }', 'if invited(settings.mode) && !allowed.contains_key(&peer) { bail!("peer is not in this invited network"); }')
replace_once(p2p, 'if banned { bans.insert(peer); fresh.remove(&peer); swarm.behaviour_mut().allowed.disallow_peer(peer); swarm.behaviour_mut().kad.remove_peer(&peer); swarm.behaviour_mut().kad.store_mut().remove(&record_key(&peer)); let _=swarm.disconnect_peer_id(peer); }\n                        else { bans.remove(&peer); swarm.behaviour_mut().allowed.allow_peer(peer);', 'if banned { bans.insert(peer); fresh.remove(&peer); swarm.behaviour_mut().blocked.block_peer(peer); if let Some(allow)=swarm.behaviour_mut().allowed.as_mut(){allow.disallow_peer(peer);} swarm.behaviour_mut().kad.remove_peer(&peer); swarm.behaviour_mut().kad.store_mut().remove(&record_key(&peer)); let _=swarm.disconnect_peer_id(peer); }\n                        else { bans.remove(&peer); swarm.behaviour_mut().blocked.unblock_peer(peer); if let Some(allow)=swarm.behaviour_mut().allowed.as_mut(){if allowed.contains_key(&peer){allow.allow_peer(peer);}}')
replace_once(p2p, 'if peer==local || !allowed.contains_key(&peer) || bans.contains(&peer) || swarm.is_connected(&peer)', 'if peer==local || !peer_authorized(settings.mode,&allowed,&bans,&peer) || swarm.is_connected(&peer)')
replace_once(p2p, 'if allowed.contains_key(&peer_id) && !bans.contains(&peer_id) {', 'if peer_authorized(settings.mode,&allowed,&bans,&peer_id) {')
replace_once(p2p, 'if allowed.contains_key(&peer) { latency.insert(peer,rtt.as_millis() as u64); }', 'if peer_authorized(settings.mode,&allowed,&bans,&peer) { latency.insert(peer,rtt.as_millis() as u64); }')
replace_once(p2p, 'if peer!=local && allowed.contains_key(&peer) && !bans.contains(&peer) && !swarm.is_connected(&peer)', 'if peer!=local && peer_authorized(settings.mode,&allowed,&bans,&peer) && !swarm.is_connected(&peer)')

replace_once(
    p2p,
    '''                        let rate=rates.entry(peer).or_insert((Instant::now(),0));\n                        if rate.0.elapsed()>=Duration::from_secs(1) { *rate=(Instant::now(),0); }\n                        rate.1=rate.1.saturating_add(1);\n                        if bans.contains(&peer) || workers.len()>=4 || rate.1>32''',
    '''                        let rate_table_full=!rates.contains_key(&peer) && rates.len()>=256;\n                        let rate_exceeded=if rate_table_full {true}else{let rate=rates.entry(peer).or_insert((Instant::now(),0));if rate.0.elapsed()>=Duration::from_secs(1){*rate=(Instant::now(),0);}rate.1=rate.1.saturating_add(1);rate.1>if settings.mode==NetworkMode::PermissionlessTestnet{16}else{32}};\n                        if bans.contains(&peer) || workers.len()>=4 || rate_exceeded''',
)
replace_once(p2p, '                let time=now()?;\n                // A failed dial', '                let time=now()?;\n                rates.retain(|_,(started,_)| started.elapsed()<Duration::from_secs(60));\n                // A failed dial')

# Permissionless discovery queries signed capability records for newly routed peer IDs.
replace_once(
    p2p,
    '''                        if !addresses.is_empty() { let _=swarm.dial(DialOpts::peer_id(peer).addresses(addresses).build()); }\n                    }\n                }\n                SwarmEvent::Behaviour(BehaviourEvent::Kad(kad::Event::InboundRequest''',
    '''                        if !addresses.is_empty() { let _=swarm.dial(DialOpts::peer_id(peer).addresses(addresses).build()); }\n                        if settings.mode==NetworkMode::PermissionlessTestnet && queries.len()<64 { queries.insert(swarm.behaviour_mut().kad.get_record(record_key(&peer))); }\n                    }\n                }\n                SwarmEvent::Behaviour(BehaviourEvent::Kad(kad::Event::InboundRequest''',
)

# Bound the permissionless capability cache and retain the authenticated node ID for snapshots.
replace_once(
    p2p,
    '''struct Fresh {\n    expiry: u64,\n    id: [u8; 32],\n    sequence: u64,\n    roots: Vec<String>,\n    compute: bool,\n}''',
    '''struct Fresh {\n    expiry: u64,\n    id: [u8; 32],\n    sequence: u64,\n    node: String,\n    roots: Vec<String>,\n    compute: bool,\n}''',
)
replace_once(p2p, 'if !allowed.contains_key(&peer)\n        || bans.contains(&peer)', 'if (invited(mode) && !allowed.contains_key(&peer))\n        || bans.contains(&peer)')
replace_once(p2p, '    let capability = Capability::decode(body.payload.as_slice())?;', '    if mode==NetworkMode::PermissionlessTestnet && !fresh.contains_key(&peer) && fresh.len()>=256 { bail!("permissionless capability cache full"); }\n    let capability = Capability::decode(body.payload.as_slice())?;')
replace_once(p2p, '            sequence: body.sequence,\n            roots: capability.model_roots,', '            sequence: body.sequence,\n            node,\n            roots: capability.model_roots,')

old_snapshot = '''        let time = now()?;\n        let mut peers: Vec<_> = allowed\n            .iter()\n            .filter(|(peer, _)| **peer != local)\n            .map(|(peer, node)| PeerStatus {'''
new_snapshot = '''        let time = now()?;\n        let mut peer_nodes=allowed.clone();\n        if settings.mode==NetworkMode::PermissionlessTestnet { for (peer,record) in &fresh { if record.expiry>time { peer_nodes.insert(*peer,record.node.clone()); } } }\n        let mut peers: Vec<_> = peer_nodes\n            .iter()\n            .filter(|(peer, _)| **peer != local)\n            .map(|(peer, node)| PeerStatus {'''
replace_once(p2p, old_snapshot, new_snapshot)

# Add focused permissionless and DNS policy tests without changing the existing private test.
marker = '''    #[test]\n    fn public_testnet_accepts_explicit_public_ip_but_remains_invited() {'''
idx = Path(p2p).read_text().index(marker)
insert = r'''    #[test]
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
        let mut invalid=settings.clone();
        invalid.allowlist.push(identity.node_id());
        assert!(invalid.validate().is_err());
    }

'''
text = Path(p2p).read_text()
Path(p2p).write_text(text[:idx] + insert + text[idx:])

# Public profiles may now describe invited or permissionless testnets and bounded relay operators.
profile = "crates/api/src/public_profile.rs"
replace_once(profile, 'if self.kind != "invited-testnet" {\n            bail!("only invited-testnet profiles are currently enabled");\n        }', 'if !matches!(self.kind.as_str(), "invited-testnet" | "permissionless-testnet") {\n            bail!("unsupported public network profile kind");\n        }')

api = "crates/api/src/lib.rs"
old_public = '''            "public-testnet" => {\n                let network = self\n                    .network\n                    .as_ref()\n                    .context("public-testnet mode requires explicit network settings")?;\n                if network.mode != dainet_p2p::NetworkMode::PublicTestnet {\n                    bail!("public-testnet configuration requires network.mode=public-testnet");\n                }\n                let profile = self\n                    .network_profile\n                    .as_ref()\n                    .context("public-testnet mode requires a network profile")?;\n                let fingerprint = self\n                    .trusted_profile_fingerprint\n                    .as_deref()\n                    .context("public-testnet mode requires a pinned profile fingerprint")?;\n                profile.verify_pin(fingerprint)?;\n                if network.bootstrap != profile.bootstrap {\n                    bail!("configured bootstrap addresses do not match the trusted network profile");\n                }\n                if !profile.relays.is_empty() {\n                    bail!("profile declares relays but relay transport is not integrated yet");\n                }\n            }\n            _ => bail!("supported modes are private and public-testnet"),'''
new_public = '''            "public-testnet" | "permissionless-testnet" => {\n                let permissionless=self.mode=="permissionless-testnet";\n                let network = self\n                    .network\n                    .as_ref()\n                    .context("public network mode requires explicit network settings")?;\n                let expected_mode=if permissionless { dainet_p2p::NetworkMode::PermissionlessTestnet } else { dainet_p2p::NetworkMode::PublicTestnet };\n                if network.mode != expected_mode {\n                    bail!("top-level public mode and network.mode must match");\n                }\n                let profile = self\n                    .network_profile\n                    .as_ref()\n                    .context("public network mode requires a network profile")?;\n                let expected_kind=if permissionless {"permissionless-testnet"}else{"invited-testnet"};\n                if profile.kind!=expected_kind { bail!("public network profile kind does not match configured mode"); }\n                let fingerprint = self\n                    .trusted_profile_fingerprint\n                    .as_deref()\n                    .context("public network mode requires a pinned profile fingerprint")?;\n                profile.verify_pin(fingerprint)?;\n                if network.bootstrap != profile.bootstrap {\n                    bail!("configured bootstrap addresses do not match the trusted network profile");\n                }\n            }\n            _ => bail!("supported modes are private, public-testnet and permissionless-testnet"),'''
replace_once(api, old_public, new_public)

# Daemon derives relay service authority from the pinned profile: only listed relay peer IDs serve.
daemon = "crates/daemon/src/main.rs"
replace_once(
    daemon,
    '''    let (network, mut network_task) = if let Some(settings) = config.network.clone() {\n        let (handle, task) = dainet_p2p::start(\n            settings,\n            dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?,''',
    '''    let (network, mut network_task) = if let Some(settings) = config.network.clone() {\n        let network_identity=dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?;\n        let local_peer=dainet_p2p::node_peer(&network_identity.node_id())?.to_string();\n        let relays=config.network_profile.as_ref().map(|p|p.relays.clone()).unwrap_or_default();\n        let serve_relay=relays.iter().any(|value| value.ends_with(&format!("/p2p/{local_peer}")));\n        let (handle, task) = dainet_p2p::start(\n            settings,\n            relays,\n            serve_relay,\n            network_identity,''',
)

# Extend the profile/config integration test with the permissionless mode.
test = "crates/api/tests/public_profile_config.rs"
append = r'''

#[test]
fn permissionless_profile_requires_empty_contributor_allowlist() {
    let mut config=public_config();
    config.mode="permissionless-testnet".into();
    let profile=config.network_profile.as_mut().expect("profile");
    profile.kind="permissionless-testnet".into();
    config.trusted_profile_fingerprint=Some(profile.fingerprint().expect("fingerprint"));
    let network=config.network.as_mut().expect("network");
    network.mode=NetworkMode::PermissionlessTestnet;
    network.allowlist.clear();
    config.validate().expect("permissionless profile");
}
'''
Path(test).write_text(Path(test).read_text()+append)

# Update status/runbook wording to reflect code-side P07/P09 progress without claiming external acceptance.
tracker = Path("docs/public/PUBLIC_NETWORK_READINESS_TRACKER.md")
tracker.write_text(tracker.read_text()+'''\n## Phase 3 source boundary\n\nPhase 3 adds DNS bootstrap resolution under the pinned profile, Circuit Relay v2 client/server plumbing, DCUtR direct-upgrade behaviour, hard block-list enforcement, and a permissionless contributor transport mode with bounded capability/rate tables. These are source capabilities only. P07/P08 still require real NAT/relay/hostile-traffic evidence; P09 still requires adversarial identity-farming/collusion evidence before acceptance.\n''')
