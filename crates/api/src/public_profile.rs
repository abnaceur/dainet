use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

const MAX_ENDPOINTS: usize = 8;
const MAX_RELAYS: usize = 4;
const MAX_NETWORK_ID: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkProfile {
    pub schema_version: u32,
    pub kind: String,
    pub network_id: String,
    pub genesis_hash: String,
    pub trusted_checkpoint: String,
    pub protocol: String,
    pub bootstrap: Vec<String>,
    #[serde(default)]
    pub relays: Vec<String>,
    /// Exact model-registry policy ID expected by this signed/pinned profile.
    /// None is valid only for a public network that does not configure a registry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registry_policy: Option<String>,
}

impl NetworkProfile {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != 1 {
            bail!("unsupported public network profile schema");
        }
        if !matches!(
            self.kind.as_str(),
            "invited-testnet" | "permissionless-testnet"
        ) {
            bail!("unsupported public network profile kind");
        }
        if self.network_id.is_empty()
            || self.network_id.len() > MAX_NETWORK_ID
            || !self
                .network_id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_".contains(&b))
        {
            bail!("invalid public network id");
        }
        validate_hex32(&self.genesis_hash, "genesis hash")?;
        validate_hex32(&self.trusted_checkpoint, "trusted checkpoint")?;
        if let Some(policy) = &self.registry_policy {
            let digest = policy
                .strip_prefix("blake3:")
                .ok_or_else(|| anyhow::anyhow!("invalid registry policy id"))?;
            validate_hex32(digest, "registry policy id")?;
        }
        if self.protocol != "/dainet/identify/6" {
            bail!("unsupported public network protocol");
        }
        if self.bootstrap.is_empty()
            || self.bootstrap.len() > MAX_ENDPOINTS
            || self.relays.len() > MAX_RELAYS
        {
            bail!("public profile endpoint bounds");
        }
        for endpoint in self.bootstrap.iter().chain(self.relays.iter()) {
            if endpoint.is_empty() || endpoint.len() > 512 || !endpoint.starts_with('/') {
                bail!("invalid public profile endpoint");
            }
        }
        Ok(())
    }

    pub fn fingerprint(&self) -> Result<String> {
        self.validate()?;
        let canonical = serde_json::to_vec(self)?;
        Ok(blake3::hash(&canonical).to_hex().to_string())
    }

    pub fn verify_pin(&self, expected: &str) -> Result<()> {
        validate_hex32(expected, "profile fingerprint")?;
        let actual = self.fingerprint()?;
        if actual != expected {
            bail!("public network profile fingerprint mismatch");
        }
        Ok(())
    }
}

fn validate_hex32(value: &str, label: &str) -> Result<()> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        bail!("invalid {label}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> NetworkProfile {
        NetworkProfile {
            schema_version: 1,
            kind: "invited-testnet".into(),
            network_id: "dainet-alpha".into(),
            genesis_hash: "11".repeat(32),
            trusted_checkpoint: "22".repeat(32),
            protocol: "/dainet/identify/6".into(),
            bootstrap: vec!["/ip4/203.0.113.10/tcp/30333/p2p/example".into()],
            relays: vec![],
            registry_policy: None,
        }
    }

    #[test]
    fn fingerprint_is_stable_and_binds_profile_fields() {
        let p = profile();
        let a = p.fingerprint().unwrap();
        let b = p.fingerprint().unwrap();
        assert_eq!(a, b);
        p.verify_pin(&a).unwrap();

        let mut changed = p.clone();
        changed.network_id = "dainet-beta".into();
        assert_ne!(changed.fingerprint().unwrap(), a);
        assert!(changed.verify_pin(&a).is_err());

        let mut registry = p.clone();
        registry.registry_policy = Some(format!("blake3:{}", "33".repeat(32)));
        assert_ne!(registry.fingerprint().unwrap(), a);
        assert!(registry.verify_pin(&a).is_err());
    }

    #[test]
    fn profile_rejects_unreviewed_shapes() {
        let mut p = profile();
        p.kind = "production".into();
        assert!(p.validate().is_err());
        p = profile();
        p.genesis_hash = "AA".repeat(32);
        assert!(p.validate().is_err());
        p = profile();
        p.bootstrap.clear();
        assert!(p.validate().is_err());
        p = profile();
        p.registry_policy = Some("blake3:not-a-digest".into());
        assert!(p.validate().is_err());
    }
}
