#!/usr/bin/env python3
from pathlib import Path


def replace_once(path: str, old: str, new: str) -> None:
    p = Path(path)
    text = p.read_text()
    if text.count(old) != 1:
        raise SystemExit(f"expected one security anchor in {path}, found {text.count(old)}")
    p.write_text(text.replace(old, new, 1))

p2p = "crates/p2p/src/lib.rs"
replace_once(
    p2p,
    '''pub fn node_peer(node: &str) -> Result<PeerId> {''',
    '''fn relay_config() -> relay::Config {\n    relay::Config {\n        max_reservations: 32,\n        max_reservations_per_peer: 1,\n        reservation_duration: Duration::from_secs(30 * 60),\n        max_circuits: 8,\n        max_circuits_per_peer: 2,\n        max_circuit_duration: Duration::from_secs(60),\n        max_circuit_bytes: 64 * 1024,\n        ..relay::Config::default()\n    }\n}\n\npub fn node_peer(node: &str) -> Result<PeerId> {''',
)
replace_once(
    p2p,
    '''relay_server: Toggle::from(serve_relay.then(|| relay::Behaviour::new(local, relay::Config::default()))),''',
    '''relay_server: Toggle::from(serve_relay.then(|| relay::Behaviour::new(local, relay_config()))),''',
)

# Keep an executable regression on DAINet's relay exposure budget.
marker = '''    #[test]\n    fn permissionless_testnet_has_no_contributor_allowlist_and_accepts_dns_bootstrap() {'''
text = Path(p2p).read_text()
if text.count(marker) != 1:
    raise SystemExit("relay quota test insertion anchor missing")
test = r'''    #[test]
    fn public_relay_quotas_are_bounded() {
        let config = relay_config();
        assert_eq!(config.max_reservations, 32);
        assert_eq!(config.max_reservations_per_peer, 1);
        assert_eq!(config.max_circuits, 8);
        assert_eq!(config.max_circuits_per_peer, 2);
        assert_eq!(config.max_circuit_duration, Duration::from_secs(60));
        assert_eq!(config.max_circuit_bytes, 64 * 1024);
    }

'''
Path(p2p).write_text(text.replace(marker, test + marker, 1))

# Permissionless peers are transport-authenticated immediately, but persistent
# address state is admitted only after their signed short-lived capability record.
replace_once(
    p2p,
    '''if peer_authorized(settings.mode,&allowed,&bans,&peer_id) {''',
    '''if peer_authorized(settings.mode,&allowed,&bans,&peer_id) && (settings.mode!=NetworkMode::PermissionlessTestnet || fresh.contains_key(&peer_id)) {''',
)
replace_once(
    p2p,
    '''if peer_authorized(settings.mode,&allowed,&bans,&peer) { latency.insert(peer,rtt.as_millis() as u64); }''',
    '''if peer_authorized(settings.mode,&allowed,&bans,&peer) && (settings.mode!=NetworkMode::PermissionlessTestnet || fresh.contains_key(&peer)) { latency.insert(peer,rtt.as_millis() as u64); }''',
)

# The private allowlist used to make these maps implicitly finite. In open mode,
# expire transient observations and cap simultaneous dial-backoff identities.
replace_once(
    p2p,
    '''                let time=now()?;\n                rates.retain(|_,(started,_)| started.elapsed()<Duration::from_secs(60));\n                // A failed dial''',
    '''                let time=now()?;\n                fresh.retain(|_,record|record.expiry>time);\n                dialed.retain(|_,last|last.elapsed()<Duration::from_secs(60));\n                latency.retain(|peer,_| (invited(settings.mode) && allowed.contains_key(peer)) || fresh.contains_key(peer));\n                rates.retain(|_,(started,_)| started.elapsed()<Duration::from_secs(60));\n                // A failed dial''',
)
replace_once(
    p2p,
    '''if peer!=local && peer_authorized(settings.mode,&allowed,&bans,&peer) && !swarm.is_connected(&peer) && dialed.get(&peer).is_none_or(|t|t.elapsed()>Duration::from_secs(5)) {''',
    '''if peer!=local && peer_authorized(settings.mode,&allowed,&bans,&peer) && !swarm.is_connected(&peer) && dialed.len()<256 && dialed.get(&peer).is_none_or(|t|t.elapsed()>Duration::from_secs(5)) {''',
)
