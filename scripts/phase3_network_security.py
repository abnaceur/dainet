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
    '''fn relay_config() -> relay::Config {\n    let mut config = relay::Config::default();\n    config.max_reservations = 32;\n    config.max_reservations_per_peer = 1;\n    config.reservation_duration = Duration::from_secs(30 * 60);\n    config.max_circuits = 8;\n    config.max_circuits_per_peer = 2;\n    config.max_circuit_duration = Duration::from_secs(60);\n    config.max_circuit_bytes = 64 * 1024;\n    config\n}\n\npub fn node_peer(node: &str) -> Result<PeerId> {''',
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
