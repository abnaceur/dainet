use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

const MAX_ENDPOINTS: usize = 8;
const MAX_RELAYS: usize = 4;
const MIN_FINALITY_SOURCES: usize = 2;
const MAX_FINALITY_SOURCES: usize = 8;
const MAX_NETWORK_ID: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkProfile {
    pub schema_version: u32,
    pub kind: String,
    pub network_id: String,
    pub genesis_hash: String,
    pub chain_id: String,
    pub checkpoint_height: u64,
    pub trusted_checkpoint: String,
    pub trust_period_seconds: u64,
    pub maximum_header_age_seconds: u64,
    /// Reservation-book genesis and governed work policy are spending trust
    /// parameters. Query sources cannot select either value.
    pub reservation_genesis: String,
    pub work_policy: String,
    pub protocol: String,
    pub bootstrap: Vec<String>,
    #[serde(default)]
    pub relays: Vec<String>,
    /// Authenticated consensus/header and application-proof query endpoints.
    /// These are never bootstrap peers and never supply a trust root.
    #[serde(default)]
    pub finality_sources: Vec<String>,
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
            "invited-testnet" | "permissionless-testnet" | "production"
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
        validate_hex32(&self.reservation_genesis, "reservation genesis")?;
        validate_hex32(&self.work_policy, "work policy")?;
        let expected_chain = format!("dainet-{}", &self.genesis_hash[..40]);
        if self.chain_id != expected_chain
            || !(2..i64::MAX as u64).contains(&self.checkpoint_height)
            || !(30..=2_592_000).contains(&self.trust_period_seconds)
            || !(1..=30).contains(&self.maximum_header_age_seconds)
        {
            bail!("invalid public finality trust parameters");
        }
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
            || !(MIN_FINALITY_SOURCES..=MAX_FINALITY_SOURCES).contains(&self.finality_sources.len())
        {
            bail!("public profile endpoint bounds");
        }
        for endpoint in self.bootstrap.iter().chain(self.relays.iter()) {
            if endpoint.is_empty() || endpoint.len() > 512 || !endpoint.starts_with('/') {
                bail!("invalid public profile endpoint");
            }
        }
        let mut unique_sources = std::collections::BTreeSet::new();
        for endpoint in &self.finality_sources {
            validate_finality_source(endpoint, self.kind == "production")?;
            if !unique_sources.insert(endpoint) {
                bail!("duplicate finality source");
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

fn validate_finality_source(value: &str, production: bool) -> Result<()> {
    if value.is_empty()
        || value.len() > 512
        || !value.is_ascii()
        || value.contains(['@', '#', '?'])
        || value.ends_with('/')
    {
        bail!("invalid finality source");
    }
    let authenticated = value
        .strip_prefix("https://")
        .is_some_and(|authority| !authority.is_empty() && !authority.starts_with('/'));
    let loopback_test = !production
        && value.strip_prefix("http://").is_some_and(|authority| {
            authority.starts_with("127.0.0.1:") || authority.starts_with("[::1]:")
        });
    if !authenticated && !loopback_test {
        bail!("finality source requires HTTPS (loopback HTTP is test-only)");
    }
    Ok(())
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
            chain_id: format!("dainet-{}", "11".repeat(20)),
            checkpoint_height: 10,
            trusted_checkpoint: "22".repeat(32),
            trust_period_seconds: 86_400,
            maximum_header_age_seconds: 15,
            reservation_genesis: "33".repeat(32),
            work_policy: "44".repeat(32),
            protocol: "/dainet/identify/6".into(),
            bootstrap: vec!["/ip4/203.0.113.10/tcp/30333/p2p/example".into()],
            relays: vec![],
            finality_sources: vec![
                "https://finality-a.example/v1".into(),
                "https://finality-b.example/v1".into(),
            ],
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

        let mut checkpoint = p.clone();
        checkpoint.checkpoint_height += 1;
        assert_ne!(checkpoint.fingerprint().unwrap(), a);

        let mut settlement = p.clone();
        settlement.reservation_genesis = "55".repeat(32);
        assert_ne!(settlement.fingerprint().unwrap(), a);
        settlement = p.clone();
        settlement.work_policy = "66".repeat(32);
        assert_ne!(settlement.fingerprint().unwrap(), a);
    }

    #[test]
    fn profile_rejects_unreviewed_shapes() {
        let mut p = profile();
        p.kind = "unsupported".into();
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
        p = profile();
        p.finality_sources = vec!["http://203.0.113.1:26657".into(); 2];
        assert!(p.validate().is_err());
        p = profile();
        p.chain_id = "dainet-foreign".into();
        assert!(p.validate().is_err());
        p = profile();
        p.maximum_header_age_seconds = 31;
        assert!(p.validate().is_err());
    }
}
