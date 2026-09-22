use dainet_api::{public_profile::NetworkProfile, Config};
use dainet_identity::Identity;
use dainet_p2p::{node_peer, NetworkMode, Settings};
use dainet_registry::Policy as RegistryPolicy;

fn public_config() -> Config {
    let identity = Identity::generate();
    let peer = node_peer(&identity.node_id()).expect("peer id");
    let bootstrap = format!("/ip4/203.0.113.10/tcp/30333/p2p/{peer}");
    let profile = NetworkProfile {
        schema_version: 1,
        kind: "invited-testnet".into(),
        network_id: "dainet-alpha".into(),
        genesis_hash: "11".repeat(32),
        chain_id: format!("dainet-{}", "11".repeat(20)),
        checkpoint_height: 10,
        trusted_checkpoint: "22".repeat(32),
        trust_period_seconds: 86_400,
        maximum_header_age_seconds: 15,
        reservation_genesis: "33".repeat(32),
        work_policy: "44".repeat(32),
        protocol: "/dainet/identify/6".into(),
        bootstrap: vec![bootstrap.clone()],
        relays: vec![],
        finality_sources: vec![
            "https://finality-a.example/v1".into(),
            "https://finality-b.example/v1".into(),
        ],
        finality_peers: vec![],
        registry_policy: None,
    };
    let fingerprint = profile.fingerprint().expect("fingerprint");

    let mut config = Config::system();
    config.mode = "public-testnet".into();
    config.network = Some(Settings {
        mode: NetworkMode::PublicTestnet,
        serve_storage: false,
        serve_compute: false,
        listen: vec!["/ip4/0.0.0.0/tcp/30333".into()],
        bootstrap: vec![bootstrap],
        allowlist: vec![identity.node_id()],
    });
    config.network_profile = Some(profile);
    config.trusted_profile_fingerprint = Some(fingerprint);
    config
}

fn registry_policy(network: &str) -> RegistryPolicy {
    let proposer = Identity::generate();
    let validator_a = Identity::generate();
    let validator_b = Identity::generate();
    RegistryPolicy {
        network: network.into(),
        proposers: vec![proposer.node_id()],
        validators: vec![validator_a.node_id(), validator_b.node_id()],
        quorum: 2,
        allow_validation: false,
    }
}

#[test]
fn pinned_public_testnet_config_accepts_exact_profile() {
    public_config().validate().expect("valid public testnet");
}

#[test]
fn public_testnet_rejects_bootstrap_or_profile_tampering() {
    let mut changed_bootstrap = public_config();
    let original = changed_bootstrap
        .network
        .as_ref()
        .expect("network")
        .bootstrap[0]
        .clone();
    changed_bootstrap
        .network
        .as_mut()
        .expect("network")
        .bootstrap[0] = original.replace("203.0.113.10", "203.0.113.11");
    assert!(changed_bootstrap.validate().is_err());

    let mut changed_profile = public_config();
    changed_profile
        .network_profile
        .as_mut()
        .expect("profile")
        .network_id = "dainet-other".into();
    assert!(changed_profile.validate().is_err());
}

#[test]
fn public_registry_is_bound_to_the_pinned_profile() {
    let mut config = public_config();
    let policy = registry_policy("dainet-alpha");
    let policy_id = policy.id().expect("registry policy id");
    config.registry = Some(policy.clone());
    let profile = config.network_profile.as_mut().expect("profile");
    profile.registry_policy = Some(policy_id);
    config.trusted_profile_fingerprint = Some(profile.fingerprint().expect("fingerprint"));
    config.validate().expect("exact pinned registry policy");

    let mut substituted = config.clone();
    substituted.registry = Some(registry_policy("dainet-alpha"));
    assert!(substituted.validate().is_err());

    let mut wrong_network = config.clone();
    let mut policy = policy;
    policy.network = "dainet-other".into();
    wrong_network.registry = Some(policy);
    assert!(wrong_network.validate().is_err());

    let mut missing_pin = config.clone();
    missing_pin
        .network_profile
        .as_mut()
        .expect("profile")
        .registry_policy = None;
    let profile = missing_pin.network_profile.as_ref().expect("profile");
    missing_pin.trusted_profile_fingerprint = Some(profile.fingerprint().expect("fingerprint"));
    assert!(missing_pin.validate().is_err());
}

#[test]
fn private_mode_rejects_public_profile_fields() {
    let public = public_config();
    let mut private = Config::system();
    private.network_profile = public.network_profile;
    private.trusted_profile_fingerprint = public.trusted_profile_fingerprint;
    assert!(private.validate().is_err());
}

#[test]
fn consensus_submission_requires_public_mode_and_numeric_loopback() {
    let mut public = public_config();
    public.consensus_rpc = Some("127.0.0.1:26657".into());
    public.validate().expect("loopback public consensus RPC");

    public.consensus_rpc = Some("203.0.113.10:26657".into());
    assert!(public.validate().is_err());

    let mut private = Config::system();
    private.consensus_rpc = Some("127.0.0.1:26657".into());
    assert!(private.validate().is_err());
}

#[test]
fn permissionless_profile_requires_empty_contributor_allowlist() {
    let mut config = public_config();
    config.mode = "permissionless-testnet".into();
    let profile = config.network_profile.as_mut().expect("profile");
    profile.kind = "permissionless-testnet".into();
    config.trusted_profile_fingerprint = Some(profile.fingerprint().expect("fingerprint"));
    let network = config.network.as_mut().expect("network");
    network.mode = NetworkMode::PermissionlessTestnet;
    network.allowlist.clear();
    config.validate().expect("permissionless profile");
}

#[test]
fn production_requires_distinct_mode_explicit_enable_and_peer_finality() {
    let mut config = public_config();
    config.mode = "production".into();
    let profile = config.network_profile.as_mut().expect("profile");
    let first = Identity::generate();
    let second = Identity::generate();
    profile.schema_version = 2;
    profile.kind = "production".into();
    profile.finality_sources.clear();
    profile.finality_peers = vec![first.node_id(), second.node_id()];
    profile.bootstrap = profile
        .finality_peers
        .iter()
        .enumerate()
        .map(|(index, node)| {
            let peer = node_peer(node).expect("finality peer id");
            format!("/ip4/203.0.113.{}/tcp/30333/p2p/{peer}", index + 20)
        })
        .collect();
    let production_bootstrap = profile.bootstrap.clone();
    config.trusted_profile_fingerprint = Some(profile.fingerprint().expect("fingerprint"));
    let network = config.network.as_mut().expect("network");
    network.mode = NetworkMode::Production;
    network.allowlist.clear();
    network.bootstrap = production_bootstrap;

    assert!(config.validate().is_err());
    config.production_enabled = true;
    config.validate().expect("explicit production profile");

    let mut masquerading = config.clone();
    masquerading.network.as_mut().expect("network").mode = NetworkMode::PermissionlessTestnet;
    assert!(masquerading.validate().is_err());

    let mut insecure = config;
    let profile = insecure.network_profile.as_mut().expect("profile");
    profile
        .finality_sources
        .push("https://central.example".into());
    insecure.trusted_profile_fingerprint = Some("00".repeat(32));
    assert!(insecure.validate().is_err());
}
