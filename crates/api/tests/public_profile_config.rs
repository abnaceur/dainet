use dainet_api::{public_profile::NetworkProfile, Config};
use dainet_identity::Identity;
use dainet_p2p::{node_peer, NetworkMode, Settings};
use dainet_registry::Policy as RegistryPolicy;

fn first_join_case(schema: u32) {
    use dainet_api::management::{revision, NetworkJoinEdit};
    let current = Config::system();
    let mut profile = public_config().network_profile.unwrap();
    profile.schema_version = schema;
    if schema >= 7 {
        profile.protocol = "/dainet/identify/7".into();
    }
    profile.kind = "permissionless-testnet".into();
    profile.finality_sources.clear();
    profile.finality_peers = (0..2).map(|_| Identity::generate().node_id()).collect();
    profile.bootstrap = profile
        .finality_peers
        .iter()
        .map(|node| {
            format!(
                "/ip4/203.0.113.10/tcp/30333/p2p/{}",
                node_peer(node).unwrap()
            )
        })
        .collect();
    let registry = if schema >= 4 {
        let policy = registry_policy(&profile.network_id);
        profile.registry_policy = Some(policy.id().unwrap());
        Some(policy)
    } else {
        None
    };
    let mut edit = NetworkJoinEdit {
        version: 1,
        expected_revision: revision(&current).unwrap(),
        expected_fingerprint: profile.fingerprint().unwrap(),
        profile,
        registry,
        accept_restart: false,
    };
    let next = edit.plan(&current).unwrap();
    assert_eq!(next.mode, "permissionless-testnet");
    assert!(!next.sharing && !next.production_enabled);
    let network = next.network.as_ref().unwrap();
    assert!(!network.serve_storage && !network.serve_compute && network.allowlist.is_empty());
    assert_eq!(next.data_dir, current.data_dir);
    assert_eq!(next.cache_dir, current.cache_dir);
    assert_eq!(next.socket_path, current.socket_path);
    assert_eq!(revision(&current).unwrap(), edit.expected_revision);
    assert!(edit.plan(&next).is_err());
    edit.expected_fingerprint = "ff".repeat(32);
    assert!(edit.plan(&current).is_err());
    edit.expected_fingerprint = edit.profile.fingerprint().unwrap();
    edit.profile.kind = "production".into();
    edit.expected_fingerprint = edit.profile.fingerprint().unwrap();
    let production = edit.plan(&current).unwrap();
    assert!(production.production_enabled && !production.sharing);
    assert_eq!(production.network.unwrap().mode, NetworkMode::Production);
    edit.profile.kind = "invited-testnet".into();
    edit.expected_fingerprint = edit.profile.fingerprint().unwrap();
    assert!(edit.plan(&current).is_err());
    edit.profile.invited_nodes = edit.profile.finality_peers.clone();
    assert!(edit.plan(&current).is_err());
    edit.expected_fingerprint = edit.profile.fingerprint().unwrap();
    let invited = edit.plan(&current).unwrap();
    assert_eq!(
        invited.network.unwrap().allowlist,
        edit.profile.invited_nodes
    );
    edit.profile.invited_nodes.clear();
    edit.profile.kind = "permissionless-testnet".into();
    edit.expected_fingerprint = edit.profile.fingerprint().unwrap();
    edit.registry = Some(registry_policy("dainet-other"));
    assert!(edit.plan(&current).is_err());
    edit.registry = None;
    let mut approved_registry = registry_policy(&edit.profile.network_id);
    approved_registry.allow_validation = true;
    edit.profile.registry_policy = Some(approved_registry.id().unwrap());
    edit.expected_fingerprint = edit.profile.fingerprint().unwrap();
    edit.registry = Some(approved_registry.clone());
    let joined = edit.plan(&current).unwrap();
    assert!(!joined.registry.as_ref().unwrap().allow_validation);
    assert_eq!(
        joined.registry.as_ref().unwrap().id().unwrap(),
        approved_registry.id().unwrap()
    );
    let mut configured = current.clone();
    configured.registry = Some(registry_policy("private"));
    edit.expected_revision = revision(&configured).unwrap();
    assert!(edit.plan(&configured).is_err());
    assert!(serde_json::from_value::<NetworkJoinEdit>(serde_json::json!({"version":1,"expected_revision":"x","profile":{},"expected_fingerprint":"x","registry":null,"production_enabled":true})).is_err());
}

#[test]
fn first_join_is_peer_only_pinned_atomic_and_preserves_local_identity_paths() {
    first_join_case(2);
}
#[test]
fn assignment_rotation_profile_first_join_keeps_pin_and_privilege_boundaries() {
    first_join_case(3);
}

#[test]
fn governed_registry_profile_first_join_requires_initial_policy_without_enabling_contribution() {
    first_join_case(4);
}

#[test]
fn epoch_capability_profile_first_join_is_explicit_and_cannot_repin() {
    first_join_case(7);
    first_join_case(8);
    first_join_case(9);
}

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
        invited_nodes: vec![],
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

#[test]
fn equivalent_quorum_profile_join_preserves_owner_state() {
    first_join_case(5);
}

#[test]
fn recovery_confirmation_is_revision_bound_and_cannot_select_other_authority() {
    use dainet_api::management::{revision, RecoveryEdit};
    let config = public_config();
    let mut edit = RecoveryEdit {
        version: 1,
        expected_revision: revision(&config).unwrap(),
        target_height: 100,
        target_hash: "12".repeat(32),
        origin_height: 0,
        origin_hash: String::new(),
        broker_origin_height: 0,
        broker_origin_hash: String::new(),
        accept_checkpoint: false,
    };
    edit.validate(&config, false).unwrap();
    assert!(edit.validate(&config, true).is_err());
    edit.origin_height = 10;
    edit.origin_hash = "13".repeat(32);
    edit.accept_checkpoint = true;
    edit.validate(&config, true).unwrap();
    let mut changed = config.clone();
    changed.sharing = !changed.sharing;
    assert!(edit.validate(&changed, true).is_err());
    edit.broker_origin_height = 9;
    assert!(edit.validate(&config, true).is_err());
    edit.broker_origin_hash = "14".repeat(32);
    edit.validate(&config, true).unwrap();
    let mut value = serde_json::to_value(&edit).unwrap();
    value["chain_id"] = serde_json::json!("other");
    assert!(serde_json::from_value::<RecoveryEdit>(value).is_err());
    edit.target_hash = "AA".repeat(32);
    assert!(edit.validate(&config, false).is_err());
}

#[test]
fn gpu_allocation_binds_uuid_full_capacity_and_configuration_revision() {
    use dainet_api::management::{revision, GpuEdit, GpuSelection};
    use dainet_resource_agent::inventory::{GpuDevice, Inventory, ProbeStatus};
    let mut config = Config::system();
    config.resources.enabled = true;
    config.resources.ram_bytes = 2 * 1024 * 1024 * 1024;
    let uuid = "GPU-00000000-1111-2222-3333-444444444444".to_string();
    let inventory = Inventory {
        version: 1,
        hardware: dainet_resource_agent::Hardware {
            logical_cpus: 4,
            available_ram_bytes: 8 * 1024 * 1024 * 1024,
            nvidia_observed: true,
            amd_observed: false,
            on_battery: false,
        },
        nvidia_status: ProbeStatus::Available,
        amd_status: ProbeStatus::NotDetected,
        nvidia_devices: vec![GpuDevice {
            index: 0,
            uuid: uuid.clone(),
            name: "signed allocation fixture; no hardware execution".into(),
            total_vram_bytes: 4 * 1024 * 1024 * 1024,
            free_vram_bytes: 3 * 1024 * 1024 * 1024,
            driver_version: "595.99.02".into(),
        }],
        gpu_allocation_available: true,
    };
    let mut edit = GpuEdit {
        version: 1,
        expected_revision: revision(&config).unwrap(),
        selected: Some(GpuSelection {
            index: 0,
            uuid: uuid.clone(),
            total_vram_bytes: 4 * 1024 * 1024 * 1024,
        }),
        accept_restart: false,
    };
    let next = edit.plan(&config, &inventory).unwrap();
    assert_eq!(next.resources.gpu_uuids["cuda:0"], uuid);
    assert!(!next.sharing);
    assert_eq!(next.mode, config.mode);
    assert!(edit.plan(&next, &inventory).is_err());
    edit.selected.as_mut().unwrap().total_vram_bytes /= 2;
    assert!(edit.plan(&config, &inventory).is_err());
    edit.selected.as_mut().unwrap().total_vram_bytes *= 2;
    edit.selected.as_mut().unwrap().uuid = "GPU-99999999-1111-2222-3333-444444444444".into();
    assert!(edit.plan(&config, &inventory).is_err());
    edit.selected = None;
    edit.expected_revision = revision(&next).unwrap();
    let disabled = edit.plan(&next, &inventory).unwrap();
    assert!(disabled.resources.gpu_devices.is_empty());
    assert!(disabled.resources.gpu_uuids.is_empty());
    assert_eq!(disabled.resources.gpu_vram_bytes, 0);
    let raw = serde_json::json!({"version":1,"expected_revision":edit.expected_revision,"selected":null,"accept_restart":true,"driver_install":true});
    assert!(serde_json::from_value::<GpuEdit>(raw).is_err());
}

#[test]
fn public_cache_and_storage_reviews_preserve_authority_and_require_owner_allocation() {
    use dainet_api::management::{revision, PublicCacheEdit, StorageSharingEdit};
    let mut config = public_config();
    let registry = registry_policy("dainet-alpha");
    let profile = config.network_profile.as_mut().unwrap();
    profile.schema_version = 7;
    profile.protocol = "/dainet/identify/7".into();
    profile.finality_sources.clear();
    profile.finality_peers = (0..2).map(|_| Identity::generate().node_id()).collect();
    profile.bootstrap = profile
        .finality_peers
        .iter()
        .map(|id| format!("/ip4/203.0.113.10/tcp/30333/p2p/{}", node_peer(id).unwrap()))
        .collect();
    config.network.as_mut().unwrap().bootstrap = profile.bootstrap.clone();
    config.network.as_mut().unwrap().allowlist = profile.finality_peers.clone();
    profile.registry_policy = Some(registry.id().unwrap());
    config.trusted_profile_fingerprint = Some(profile.fingerprint().unwrap());
    config.registry = Some(registry);
    config.validate().unwrap();
    let mut serving = StorageSharingEdit {
        version: 1,
        expected_revision: revision(&config).unwrap(),
        enabled: true,
        accept_restart: false,
    };
    let storage = serving.plan(&config).unwrap();
    assert!(storage.network.as_ref().unwrap().serve_storage);
    assert!(
        !storage.sharing
            && !storage.network.as_ref().unwrap().serve_compute
            && !storage.resources.enabled
    );
    assert_eq!(storage.network_profile, config.network_profile);
    assert_eq!(storage.registry, config.registry);
    assert!(serving.plan(&storage).is_err());
    let mut edit = PublicCacheEdit {
        version: 1,
        expected_revision: revision(&storage).unwrap(),
        enabled: true,
        roots: vec![format!("blake3:{}", "55".repeat(32))],
        max_cycle_bytes: 65540,
        interval_seconds: 5,
        accept_restart: false,
    };
    assert!(edit.plan(&storage).is_err());
    let mut allocated = storage;
    allocated.resources.enabled = true;
    allocated.sharing = true;
    allocated.network.as_mut().unwrap().serve_compute = true;
    edit.expected_revision = revision(&allocated).unwrap();
    let repaired = edit.plan(&allocated).unwrap();
    assert!(repaired.replication.enabled);
    assert_eq!(repaired.registry, config.registry);
    assert_eq!(
        repaired.trusted_profile_fingerprint,
        config.trusted_profile_fingerprint
    );
    assert!(edit.plan(&repaired).is_err());
    edit.roots.push(edit.roots[0].clone());
    assert!(edit.plan(&allocated).is_err());
    edit.roots.pop();
    edit.max_cycle_bytes = 65539;
    assert!(edit.plan(&allocated).is_err());
    serving.expected_revision = revision(&repaired).unwrap();
    serving.enabled = false;
    let disabled = serving.plan(&repaired).unwrap();
    assert!(!disabled.replication.enabled && !disabled.network.as_ref().unwrap().serve_storage);
    assert!(disabled.sharing && disabled.network.as_ref().unwrap().serve_compute);
}

#[test]
fn validation_consent_and_prices_are_separate_revision_bound_owner_choices() {
    use dainet_api::management::{revision, ValidationConsentEdit, ValidationPricingEdit};
    let mut config = public_config();
    let profile = config.network_profile.as_mut().unwrap();
    profile.schema_version = 8;
    profile.protocol = "/dainet/identify/7".into();
    profile.finality_sources.clear();
    profile.finality_peers = (0..2).map(|_| Identity::generate().node_id()).collect();
    profile.bootstrap = profile
        .finality_peers
        .iter()
        .map(|id| format!("/ip4/203.0.113.10/tcp/30333/p2p/{}", node_peer(id).unwrap()))
        .collect();
    config.network.as_mut().unwrap().bootstrap = profile.bootstrap.clone();
    config.network.as_mut().unwrap().allowlist = profile.finality_peers.clone();
    let registry = registry_policy(&profile.network_id);
    profile.registry_policy = Some(registry.id().unwrap());
    config.trusted_profile_fingerprint = Some(profile.fingerprint().unwrap());
    config.registry = Some(registry.clone());
    config.validate().unwrap();
    let mut consent = ValidationConsentEdit {
        version: 1,
        expected_revision: revision(&config).unwrap(),
        enabled: true,
        accept_restart: false,
    };
    let next = consent.plan(&config).unwrap();
    assert!(next.registry.as_ref().unwrap().allow_validation);
    assert_eq!(
        next.registry.as_ref().unwrap().id().unwrap(),
        registry.id().unwrap()
    );
    assert!(!next.sharing && !next.resources.enabled && !next.production_enabled);
    assert!(next.public_validation_pricing.is_none());
    assert_eq!(next.network_profile, config.network_profile);
    assert_eq!(
        next.trusted_profile_fingerprint,
        config.trusted_profile_fingerprint
    );
    assert!(!config.registry.as_ref().unwrap().allow_validation);
    assert!(consent.plan(&next).is_err());
    consent.expected_revision = revision(&next).unwrap();
    consent.enabled = false;
    assert_eq!(
        revision(&consent.plan(&next).unwrap()).unwrap(),
        revision(&config).unwrap()
    );
    consent.expected_revision = revision(&Config::system()).unwrap();
    consent.enabled = true;
    assert!(consent.plan(&Config::system()).is_err());
    let mut edit = ValidationPricingEdit {
        version: 1,
        expected_revision: revision(&config).unwrap(),
        accept_restart: false,
        pricing: Some(dainet_api::ValidationPricing {
            run_numerator: 3,
            run_denominator: 1,
            verification_numerator: 1,
            verification_denominator: 1,
        }),
    };
    let priced = edit.plan(&config).unwrap();
    assert_eq!(priced.registry, config.registry);
    assert!(!priced.sharing && !priced.resources.enabled);
    assert_eq!(priced.public_pricing, config.public_pricing);
    assert!(edit.plan(&priced).is_err());
    edit.pricing.as_mut().unwrap().run_denominator = 0;
    assert!(edit.plan(&config).is_err());
    for value in [
        serde_json::json!({"version":1,"expected_revision":"x","enabled":true,"sharing":true}),
        serde_json::json!({"version":1,"expected_revision":"x","enabled":true,"validators":[]}),
    ] {
        assert!(serde_json::from_value::<ValidationConsentEdit>(value).is_err());
    }
    assert!(serde_json::from_value::<ValidationPricingEdit>(serde_json::json!({"version":1,"expected_revision":"x","pricing":null,"allow_validation":true})).is_err());
}

#[test]
fn pipeline_prices_require_explicit_revision_bound_owner_choice() {
    use dainet_api::management::{revision, PipelinePricingEdit};
    let config = Config::system();
    assert!(config.public_pipeline_pricing.is_none());
    let mut edit = PipelinePricingEdit {
        version: 1,
        expected_revision: revision(&config).unwrap(),
        accept_restart: false,
        pricing: Some(dainet_api::PipelinePricing {
            stage_numerator: 3,
            stage_denominator: 1,
            verification_numerator: 1,
            verification_denominator: 1,
        }),
    };
    let next = edit.plan(&config).unwrap();
    assert!(!next.sharing && !next.resources.enabled && !next.production_enabled);
    assert_eq!(next.network_profile, config.network_profile);
    assert_eq!(next.registry, config.registry);
    assert_eq!(next.public_pricing, config.public_pricing);
    assert_eq!(
        next.public_validation_pricing,
        config.public_validation_pricing
    );
    assert!(edit.plan(&next).is_err());
    assert_eq!(
        next.public_pipeline_pricing
            .as_ref()
            .unwrap()
            .rate(1)
            .unwrap(),
        (3, 1)
    );
    assert_eq!(
        next.public_pipeline_pricing
            .as_ref()
            .unwrap()
            .rate(3)
            .unwrap(),
        (1, 1)
    );
    assert!(next
        .public_pipeline_pricing
        .as_ref()
        .unwrap()
        .rate(0)
        .is_err());
    edit.expected_revision = revision(&next).unwrap();
    edit.pricing = None;
    assert_eq!(
        revision(&edit.plan(&next).unwrap()).unwrap(),
        revision(&config).unwrap()
    );
    edit.expected_revision = revision(&config).unwrap();
    edit.pricing = next.public_pipeline_pricing;
    edit.pricing.as_mut().unwrap().stage_denominator = 0;
    assert!(edit.plan(&config).is_err());
    assert!(serde_json::from_value::<PipelinePricingEdit>(
        serde_json::json!({"version":1,"expected_revision":"x","pricing":null,"sharing":true})
    )
    .is_err());
}
