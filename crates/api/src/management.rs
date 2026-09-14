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
