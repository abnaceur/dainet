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

# Keep the production relay set intentionally small and bounded independently
# from the bootstrap endpoint bound.
profile = "crates/api/src/public_profile.rs"
replace_once(
    profile,
    '''const MAX_ENDPOINTS: usize = 8;\nconst MAX_NETWORK_ID: usize = 64;''',
    '''const MAX_ENDPOINTS: usize = 8;\nconst MAX_RELAYS: usize = 4;\nconst MAX_NETWORK_ID: usize = 64;''',
)
replace_once(profile, '|| self.relays.len() > MAX_ENDPOINTS', '|| self.relays.len() > MAX_RELAYS')

# A relay operator must not reserve a relay circuit through itself. The profile
# still pins its endpoint; only the local client relay list excludes that entry.
daemon = "crates/daemon/src/main.rs"
replace_once(
    daemon,
    '''        let relays=config.network_profile.as_ref().map(|p|p.relays.clone()).unwrap_or_default();\n        let serve_relay=relays.iter().any(|value| value.ends_with(&format!("/p2p/{local_peer}")));\n        let (handle, task) = dainet_p2p::start(\n            settings,\n            relays,''',
    '''        let profile_relays=config.network_profile.as_ref().map(|p|p.relays.clone()).unwrap_or_default();\n        let suffix=format!("/p2p/{local_peer}");\n        let serve_relay=profile_relays.iter().any(|value| value.ends_with(&suffix));\n        let relays=profile_relays.into_iter().filter(|value|!value.ends_with(&suffix)).collect();\n        let (handle, task) = dainet_p2p::start(\n            settings,\n            relays,''',
)
