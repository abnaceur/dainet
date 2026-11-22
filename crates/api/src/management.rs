//! Versioned local management objects. These do not change signed network identities.
use crate::Config;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
pub const VERSION: u32 = 1;

pub fn revision(config: &Config) -> Result<String> {
    let mut hash = blake3::Hasher::new_derive_key("dainet/local-config-revision/v1");
    hash.update(&serde_json::to_vec(config)?);
    Ok(hash.finalize().to_hex().to_string())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceEdit {
    pub version: u32,
    pub expected_revision: String,
    pub resources: dainet_resource_agent::Policy,
    pub storage_quota: u64,
    #[serde(default)]
    pub accept_restart: bool,
}
#[derive(Serialize)]
pub struct ResourcePlan {
    pub version: u32,
    pub revision: String,
    pub updated_revision: String,
    pub restart_required: bool,
    pub resources: dainet_resource_agent::Policy,
    pub storage_quota: u64,
}
/// Contribution opt-in is separate from ordinary resource edits. It cannot
/// install a trust profile, change registry authority or grant any credits.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharingEdit {
    pub version: u32,
    pub expected_revision: String,
    pub enabled: bool,
    #[serde(default)]
    pub accept_restart: bool,
}
/// Read-only content serving is separate from compute and automatic repair.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageSharingEdit {
    pub version: u32,
    pub expected_revision: String,
    pub enabled: bool,
    #[serde(default)]
    pub accept_restart: bool,
}
impl StorageSharingEdit {
    pub fn plan(&self, current: &Config) -> Result<Config> {
        if self.version != VERSION || self.expected_revision != revision(current)? {
            bail!("configuration_changed");
        }
        let mut next = current.clone();
        next.network
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("join a configured network first"))?
            .serve_storage = self.enabled;
        if !self.enabled {
            next.replication.enabled = false;
        }
        next.validate()?;
        Ok(next)
    }
}
/// Public cache selection cannot enable sharing, change authority or spend.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicCacheEdit {
    pub version: u32,
    pub expected_revision: String,
    pub enabled: bool,
    pub roots: Vec<String>,
    pub max_cycle_bytes: u64,
    pub interval_seconds: u64,
    #[serde(default)]
    pub accept_restart: bool,
}
impl PublicCacheEdit {
    pub fn plan(&self, current: &Config) -> Result<Config> {
        if self.version != VERSION || self.expected_revision != revision(current)? {
            bail!("configuration_changed");
        }
        if current.mode == "private"
            || !current
                .network_profile
                .as_ref()
                .is_some_and(|p| p.reference_rules().is_ok_and(|r| r >= 5))
        {
            bail!("public cache repair requires a governed public profile");
        }
        if self.enabled
            && (!current.sharing
                || !current.resources.enabled
                || !current.network.as_ref().is_some_and(|n| n.serve_storage)
                || self.roots.is_empty())
        {
            bail!("enable contribution, resources and storage serving, then select a model");
        }
        if self.roots.len() > 16
            || self.max_cycle_bytes < 65_540
            || self.max_cycle_bytes > 16_777_216
            || !(5..=300).contains(&self.interval_seconds)
        {
            bail!("public cache repair limits");
        }
        let mut roots = self.roots.clone();
        roots.sort();
        roots.dedup();
        if roots.len() != self.roots.len() {
            bail!("duplicate cache root");
        }
        for root in &roots {
            dainet_store::manifest::validate_hash(root)?;
        }
        let mut next = current.clone();
        next.replication.enabled = self.enabled;
        next.replication.roots = roots;
        next.replication.max_cycle_bytes = self.max_cycle_bytes;
        next.replication.interval_seconds = self.interval_seconds;
        next.validate()?;
        Ok(next)
    }
}
/// Prices are an explicit owner choice and never enable contribution.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicPricingEdit {
    pub version: u32,
    pub expected_revision: String,
    pub pricing: Option<crate::PublicPricing>,
    #[serde(default)]
    pub accept_restart: bool,
}
impl PublicPricingEdit {
    pub fn plan(&self, current: &Config) -> Result<Config> {
        if self.version != VERSION || self.expected_revision != revision(current)? {
            bail!("configuration_changed");
        }
        let mut next = current.clone();
        next.public_pricing = self.pricing.clone();
        next.validate()?;
        Ok(next)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferPricingEdit {
    pub version: u32,
    pub expected_revision: String,
    pub pricing: Option<crate::TransferPricing>,
    #[serde(default)]
    pub accept_restart: bool,
}
impl TransferPricingEdit {
    pub fn plan(&self, current: &Config) -> Result<Config> {
        if self.version != VERSION || self.expected_revision != revision(current)? {
            bail!("configuration_changed");
        }
        let mut next = current.clone();
        next.public_transfer_pricing = self.pricing.clone();
        next.validate()?;
        Ok(next)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustodyPricingEdit {
    pub version: u32,
    pub expected_revision: String,
    pub pricing: Option<crate::CustodyPricing>,
    #[serde(default)]
    pub accept_restart: bool,
}
impl CustodyPricingEdit {
    pub fn plan(&self, current: &Config) -> Result<Config> {
        if self.version != VERSION || self.expected_revision != revision(current)? {
            bail!("configuration_changed");
        }
        let mut next = current.clone();
        next.public_custody_pricing = self.pricing.clone();
        next.validate()?;
        Ok(next)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidationPricingEdit {
    pub version: u32,
    pub expected_revision: String,
    pub pricing: Option<crate::ValidationPricing>,
    #[serde(default)]
    pub accept_restart: bool,
}
impl ValidationPricingEdit {
    pub fn plan(&self, current: &Config) -> Result<Config> {
        if self.version != VERSION || self.expected_revision != revision(current)? {
            bail!("configuration_changed");
        }
        let mut next = current.clone();
        next.public_validation_pricing = self.pricing.clone();
        next.validate()?;
        Ok(next)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelinePricingEdit {
    pub version: u32,
    pub expected_revision: String,
    pub pricing: Option<crate::PipelinePricing>,
    #[serde(default)]
    pub accept_restart: bool,
}
impl PipelinePricingEdit {
    pub fn plan(&self, current: &Config) -> Result<Config> {
        if self.version != VERSION || self.expected_revision != revision(current)? {
            bail!("configuration_changed");
        }
        let mut next = current.clone();
        next.public_pipeline_pricing = self.pricing.clone();
        next.validate()?;
        Ok(next)
    }
}
/// Owner consent for fixed proposed-model execution; grants no registry votes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidationConsentEdit {
    pub version: u32,
    pub expected_revision: String,
    pub enabled: bool,
    #[serde(default)]
    pub accept_restart: bool,
}
impl ValidationConsentEdit {
    pub fn plan(&self, current: &Config) -> Result<Config> {
        if self.version != VERSION || self.expected_revision != revision(current)? {
            bail!("configuration_changed");
        }
        if self.enabled
            && (current.mode == "private"
                || !current
                    .network_profile
                    .as_ref()
                    .is_some_and(|p| p.reference_rules().is_ok_and(|r| r == 8)))
        {
            bail!("paid validation requires a governed rules-8 profile");
        }
        let mut next = current.clone();
        next.registry
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("governed registry missing"))?
            .allow_validation = self.enabled;
        next.validate()?;
        Ok(next)
    }
}
/// A first join explicitly pins a peer-supplied profile. Connectivity does not
/// confer consensus authority; the user must compare the pin independently.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkJoinEdit {
    pub version: u32,
    pub expected_revision: String,
    pub profile: crate::public_profile::NetworkProfile,
    pub expected_fingerprint: String,
    pub registry: Option<dainet_registry::Policy>,
    #[serde(default)]
    pub accept_restart: bool,
}
impl NetworkJoinEdit {
    pub fn plan(&self, current: &Config) -> Result<Config> {
        if self.version != VERSION || self.expected_revision != revision(current)? {
            bail!("configuration_changed");
        }
        if current.mode != "private"
            || current.network.is_some()
            || current.registry.is_some()
            || current.network_profile.is_some()
            || current.trusted_profile_fingerprint.is_some()
            || current.sharing
            || current.production_enabled
            || current.consensus_rpc.is_some()
        {
            bail!("first join requires an unconfigured private node; existing trust cannot be replaced");
        }
        if self.profile.schema_version < 2 {
            bail!("first join requires a peer-only profile");
        }
        self.profile.verify_pin(&self.expected_fingerprint)?;
        use dainet_p2p::NetworkMode;
        let (mode, transport) = match self.profile.kind.as_str() {
            "production" => ("production", NetworkMode::Production),
            "permissionless-testnet" => {
                ("permissionless-testnet", NetworkMode::PermissionlessTestnet)
            }
            "invited-testnet" if !self.profile.invited_nodes.is_empty() => {
                ("public-testnet", NetworkMode::PublicTestnet)
            }
            _ => bail!("invited first join requires a pinned roster"),
        };
        let mut next = current.clone();
        next.mode = mode.into();
        next.production_enabled = transport == NetworkMode::Production;
        next.network = Some(dainet_p2p::Settings {
            mode: transport,
            serve_storage: false,
            serve_compute: false,
            listen: vec![
                "/ip4/0.0.0.0/tcp/0".into(),
                "/ip4/0.0.0.0/udp/0/quic-v1".into(),
            ],
            bootstrap: self.profile.bootstrap.clone(),
            allowlist: self.profile.invited_nodes.clone(),
        });
        next.network_profile = Some(self.profile.clone());
        next.trusted_profile_fingerprint = Some(self.expected_fingerprint.clone());
        next.registry = self.registry.clone();
        if let Some(policy) = &mut next.registry {
            // This is a local execution opt-in, excluded from the policy ID.
            // A peer-supplied join bundle cannot enable validation execution.
            policy.allow_validation = false;
        }
        next.validate()?;
        if toml::to_string_pretty(&next)?.len() > 16384 {
            bail!("joined configuration exceeds 16 KiB");
        }
        Ok(next)
    }
}
impl SharingEdit {
    pub fn plan(&self, current: &Config) -> Result<Config> {
        if self.version != VERSION || self.expected_revision != revision(current)? {
            bail!("configuration_changed");
        }
        let mut next = current.clone();
        let network = next.network.as_mut().ok_or_else(|| {
            anyhow::anyhow!("join a configured network before enabling contribution")
        })?;
        network.serve_compute = self.enabled;
        next.sharing = self.enabled;
        next.validate()?;
        Ok(next)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalModelEdit {
    pub version: u32,
    pub expected_revision: String,
    pub root: String,
    pub accept_restart: bool,
}
impl LocalModelEdit {
    pub fn plan(&self, current: &Config) -> Result<Config> {
        if self.version != VERSION || self.expected_revision != revision(current)? {
            bail!("configuration_changed");
        }
        if !self.accept_restart {
            bail!("restart_confirmation_required");
        }
        dainet_store::manifest::validate_hash(&self.root)?;
        if current.registry.is_some() || current.sharing {
            bail!("local onboarding cannot change a community or registry profile");
        }
        if !current.resources.enabled || current.resources.ram_bytes < 2 * 1024 * 1024 * 1024 {
            bail!("enable local CPU execution with at least 2 GiB RAM in Resources first");
        }
        let mut next = current.clone();
        let gateway = next.gateway.get_or_insert(crate::Gateway {
            listen: "127.0.0.1:8123".into(),
            local_models: vec![],
        });
        if !gateway.local_models.contains(&self.root) {
            gateway.local_models.push(self.root.clone());
        }
        next.validate()?;
        Ok(next)
    }
}
impl ResourceEdit {
    pub fn plan(&self, current: &Config) -> Result<(Config, ResourcePlan)> {
        let old = revision(current)?;
        if self.version != VERSION {
            bail!("unsupported_management_version");
        }
        if self.expected_revision != old {
            bail!("configuration_changed");
        }
        let mut updated = current.clone();
        updated.resources = self.resources.clone();
        updated.storage_quota = self.storage_quota;
        updated.validate()?;
        let new = revision(&updated)?;
        let plan = ResourcePlan {
            version: VERSION,
            restart_required: old != new,
            revision: old,
            updated_revision: new,
            resources: updated.resources.clone(),
            storage_quota: updated.storage_quota,
        };
        Ok((updated, plan))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contribution_opt_in_requires_existing_authority_and_preserves_it() {
        let mut config = Config::system();
        let mut edit = SharingEdit {
            version: VERSION,
            expected_revision: revision(&config).unwrap(),
            enabled: true,
            accept_restart: false,
        };
        assert!(edit.plan(&config).is_err());
        let first = dainet_identity::Identity::generate().node_id();
        let second = dainet_identity::Identity::generate().node_id();
        config.network = Some(dainet_p2p::Settings {
            mode: dainet_p2p::NetworkMode::Private,
            serve_storage: false,
            serve_compute: false,
            listen: vec!["/ip4/127.0.0.1/tcp/30333".into()],
            bootstrap: vec![],
            allowlist: vec![first.clone(), second.clone()],
        });
        config.registry = Some(dainet_registry::Policy {
            network: "sharing-unit".into(),
            proposers: vec![first.clone()],
            validators: vec![first, second],
            quorum: 2,
            allow_validation: false,
        });
        edit.expected_revision = revision(&config).unwrap();
        assert!(edit.plan(&config).is_err()); // Owner resource execution still off.
        config.resources.enabled = true;
        edit.expected_revision = revision(&config).unwrap();
        let next = edit.plan(&config).unwrap();
        assert!(next.sharing && next.network.as_ref().unwrap().serve_compute);
        assert_eq!(next.registry, config.registry);
        assert_eq!(next.network_profile, config.network_profile);
        assert_eq!(
            next.trusted_profile_fingerprint,
            config.trusted_profile_fingerprint
        );
        assert!(!config.sharing); // Preview never changes configuration.
        assert!(edit.plan(&next).is_err()); // Stale confirmation rejects.
        edit.expected_revision = revision(&next).unwrap();
        edit.enabled = false;
        assert!(!edit.plan(&next).unwrap().sharing);
        assert!(serde_json::from_value::<SharingEdit>(serde_json::json!({"version":1,"expected_revision":"x","enabled":true,"production_enabled":true})).is_err());
    }
    #[test]
    fn edit_rejects_stale_invalid_and_authority_fields() {
        let config = Config::system();
        let mut edit = ResourceEdit {
            version: VERSION,
            expected_revision: revision(&config).unwrap(),
            resources: config.resources.clone(),
            storage_quota: config.storage_quota,
            accept_restart: false,
        };
        edit.resources.cores = 2;
        let (next, plan) = edit.plan(&config).unwrap();
        assert!(plan.restart_required);
        assert_eq!(next.sharing, config.sharing);
        assert_eq!(next.data_dir, config.data_dir);
        assert!(edit.plan(&next).is_err());
        edit.resources.cores = 0;
        assert!(edit.plan(&config).is_err());
        let bad = serde_json::json!({"version":1,"expected_revision":"x","resources":{},"storage_quota":1,"sharing":true});
        assert!(serde_json::from_value::<ResourceEdit>(bad).is_err());
    }
    #[test]
    fn local_onboarding_preserves_authority_and_requires_owner_limits() {
        let mut config = Config::system();
        let mut edit = LocalModelEdit {
            version: VERSION,
            expected_revision: revision(&config).unwrap(),
            root: format!("blake3:{}", "a".repeat(64)),
            accept_restart: true,
        };
        assert!(edit.plan(&config).is_err());
        config.resources.enabled = true;
        config.resources.ram_bytes = 2 * 1024 * 1024 * 1024;
        edit.expected_revision = revision(&config).unwrap();
        let next = edit.plan(&config).unwrap();
        assert!(!next.sharing);
        assert!(next.registry.is_none());
        assert_eq!(next.data_dir, config.data_dir);
        assert_eq!(next.gateway.unwrap().local_models, [edit.root.clone()]);
        config.sharing = true;
        edit.expected_revision = revision(&config).unwrap();
        assert!(edit.plan(&config).is_err());
        config.sharing = false;
        assert!(edit.plan(&config).is_err()); // stale revision
        edit.expected_revision = revision(&config).unwrap();
        edit.accept_restart = false;
        assert!(edit.plan(&config).is_err());
    }
}

/// An externally authenticated checkpoint, confirmed against the local preview.
/// This never changes the original profile or clears a conflict latch.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryEdit {
    pub version: u32,
    pub expected_revision: String,
    pub target_height: u64,
    pub target_hash: String,
    #[serde(default)]
    pub origin_height: u64,
    #[serde(default)]
    pub origin_hash: String,
    #[serde(default)]
    pub broker_origin_height: u64,
    #[serde(default)]
    pub broker_origin_hash: String,
    #[serde(default)]
    pub accept_checkpoint: bool,
}
impl RecoveryEdit {
    pub fn validate(&self, config: &Config, apply: bool) -> Result<()> {
        use anyhow::ensure;
        ensure!(
            self.version == VERSION && self.expected_revision == revision(config)?,
            "configuration_changed"
        );
        ensure!(
            config.mode != "private" && config.network_profile.is_some(),
            "public profile required"
        );
        let hash = |s: &str| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        ensure!(
            self.target_height > 0 && hash(&self.target_hash),
            "invalid recovery checkpoint"
        );
        if apply {
            ensure!(
                self.accept_checkpoint && self.origin_height > 0 && hash(&self.origin_hash),
                "explicit checkpoint confirmation required"
            );
        }
        ensure!(
            (self.broker_origin_height == 0 && self.broker_origin_hash.is_empty())
                || (self.broker_origin_height > 0 && hash(&self.broker_origin_hash)),
            "invalid broker recovery origin"
        );
        Ok(())
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GpuSelection {
    pub index: u32,
    pub uuid: String,
    pub total_vram_bytes: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GpuEdit {
    pub version: u32,
    pub expected_revision: String,
    pub selected: Option<GpuSelection>,
    #[serde(default)]
    pub accept_restart: bool,
}
impl GpuEdit {
    pub fn plan(
        &self,
        current: &Config,
        inventory: &dainet_resource_agent::inventory::Inventory,
    ) -> Result<Config> {
        use anyhow::{ensure, Context};
        ensure!(
            self.version == VERSION && self.expected_revision == revision(current)?,
            "configuration_changed"
        );
        let mut next = current.clone();
        next.resources.gpu_devices.clear();
        next.resources.gpu_uuids.clear();
        next.resources.gpu_vram_bytes = 0;
        if let Some(selected) = &self.selected {
            ensure!(
                current.resources.enabled && current.resources.ram_bytes >= 2 * 1024 * 1024 * 1024,
                "enable local execution with 2 GiB system RAM before allocating a GPU"
            );
            let actual = inventory
                .nvidia_devices
                .iter()
                .find(|d| d.index == selected.index)
                .context("selected NVIDIA device is unavailable")?;
            ensure!(
                actual.uuid == selected.uuid
                    && actual.total_vram_bytes == selected.total_vram_bytes
                    && actual.total_vram_bytes >= 2 * 1024 * 1024 * 1024,
                "GPU identity or capacity changed; inspect hardware again"
            );
            let device = format!("cuda:{}", actual.index);
            next.resources.gpu_devices.push(device.clone());
            next.resources.gpu_uuids.insert(device, actual.uuid.clone());
            next.resources.gpu_vram_bytes = actual.total_vram_bytes;
        }
        next.validate()?;
        Ok(next)
    }
}
