pub mod consensus;
pub mod management;
pub mod public_profile;
use anyhow::{bail, Context, Result};
use prost::Message;
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::Write,
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};

pub const CONTROL_VERSION: u32 = 10;
pub const MAX_FRAME: usize = 65536;
pub const TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gateway {
    pub listen: String,
    pub local_models: Vec<String>,
}
impl Gateway {
    pub fn validate(&self) -> Result<()> {
        let address: std::net::SocketAddr = self.listen.parse()?;
        if !address.ip().is_loopback() || self.local_models.len() > 128 {
            bail!("gateway must use loopback and at most 128 local models");
        }
        for root in &self.local_models {
            dainet_store::manifest::validate_hash(root)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Replication {
    pub enabled: bool,
    pub roots: Vec<String>,
    pub minimum: u32,
    pub archival_minimum: u32,
    pub minimum_domains: u32,
    pub maximum: u32,
    pub interval_seconds: u64,
    pub lease_seconds: u64,
    pub max_cycle_bytes: u64,
    pub domain: String,
}
impl Default for Replication {
    fn default() -> Self {
        Self {
            enabled: false,
            roots: vec![],
            minimum: 2,
            archival_minimum: 1,
            minimum_domains: 0,
            maximum: 3,
            interval_seconds: 15,
            lease_seconds: 120,
            max_cycle_bytes: 1048576,
            domain: "unknown".into(),
        }
    }
}
impl Replication {
    pub fn validate(&self) -> Result<()> {
        if self.roots.len() > 16
            || self.minimum_domains > self.maximum
            || self.archival_minimum < 1
            || self.archival_minimum > self.minimum
            || self.minimum < 1
            || self.maximum < self.minimum
            || self.maximum > 8
            || !(5..=300).contains(&self.interval_seconds)
            || !(60..=3600).contains(&self.lease_seconds)
            || self.max_cycle_bytes < 32768
            || self.max_cycle_bytes > 16777216
            || self.domain.is_empty()
            || self.domain.len() > 64
            || !self
                .domain
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            bail!("replication policy bounds");
        }
        for root in &self.roots {
            dainet_store::manifest::validate_hash(root)?;
        }
        Ok(())
    }
    pub fn target(&self, demand: usize) -> u32 {
        self.minimum
            + (u32::try_from(demand).unwrap_or(u32::MAX) / 2).min(self.maximum - self.minimum)
    }
}

fn default_quota() -> u64 {
    1024 * 1024 * 1024
}

/// Explicit owner prices for the one supported public reference workload.
/// Absence disables quotes; joining never opts the owner into paid execution.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PublicPricing {
    pub inference_numerator: u64,
    pub inference_denominator: u64,
    pub verification_numerator: u64,
    pub verification_denominator: u64,
}
impl PublicPricing {
    pub fn validate(&self) -> Result<()> {
        for (n, d) in [
            (self.inference_numerator, self.inference_denominator),
            (self.verification_numerator, self.verification_denominator),
        ] {
            if n == 0 || n > 1_000_000_000 || d == 0 || d > 1_000_000_000 {
                bail!("public prices must be positive bounded rational credit subunits");
            }
        }
        Ok(())
    }
    pub fn rate(&self, role: u32) -> Result<(u64, u64)> {
        self.validate()?;
        match role {
            1 => Ok((self.inference_numerator, self.inference_denominator)),
            2 | 3 => Ok((self.verification_numerator, self.verification_denominator)),
            _ => bail!("unsupported priced role"),
        }
    }
}

/// Optional owner prices for verified-byte delivery and its assigned reviewers.
/// Inference prices never imply consent to sell transfer services.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TransferPricing {
    pub byte_numerator: u64,
    pub byte_denominator: u64,
    pub verification_numerator: u64,
    pub verification_denominator: u64,
}
impl TransferPricing {
    pub fn validate(&self) -> Result<()> {
        for value in [
            self.byte_numerator,
            self.byte_denominator,
            self.verification_numerator,
            self.verification_denominator,
        ] {
            if !(1..=1_000_000_000).contains(&value) {
                bail!("transfer prices must be positive bounded rational credit subunits");
            }
        }
        Ok(())
    }
    pub fn rate(&self, role: u32) -> Result<(u64, u64)> {
        self.validate()?;
        match role {
            1 => Ok((self.byte_numerator, self.byte_denominator)),
            2 | 3 => Ok((self.verification_numerator, self.verification_denominator)),
            _ => bail!("unsupported transfer role"),
        }
    }
}

/// Separate owner prices per completed validation suite and independent review.
/// Neither inference prices nor registry voting eligibility enables this service.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ValidationPricing {
    pub run_numerator: u64,
    pub run_denominator: u64,
    pub verification_numerator: u64,
    pub verification_denominator: u64,
}
impl ValidationPricing {
    pub fn validate(&self) -> Result<()> {
        for value in [
            self.run_numerator,
            self.run_denominator,
            self.verification_numerator,
            self.verification_denominator,
        ] {
            if !(1..=1_000_000_000).contains(&value) {
                bail!("validation prices must be positive bounded rational credit subunits");
            }
        }
        Ok(())
    }
    pub fn rate(&self, role: u32) -> Result<(u64, u64)> {
        self.validate()?;
        match role {
            1 => Ok((self.run_numerator, self.run_denominator)),
            2 | 3 => Ok((self.verification_numerator, self.verification_denominator)),
            _ => bail!("unsupported validation role"),
        }
    }
}

/// Separate owner prices per completed fixed pipeline stage and independent review.
/// Existing whole-inference prices do not enable this service.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PipelinePricing {
    pub stage_numerator: u64,
    pub stage_denominator: u64,
    pub verification_numerator: u64,
    pub verification_denominator: u64,
}
impl PipelinePricing {
    pub fn validate(&self) -> Result<()> {
        for value in [
            self.stage_numerator,
            self.stage_denominator,
            self.verification_numerator,
            self.verification_denominator,
        ] {
            if !(1..=1_000_000_000).contains(&value) {
                bail!("pipeline prices must be positive bounded rational credit subunits");
            }
        }
        Ok(())
    }
    pub fn rate(&self, role: u32) -> Result<(u64, u64)> {
        self.validate()?;
        match role {
            1 => Ok((self.stage_numerator, self.stage_denominator)),
            2 | 3 => Ok((self.verification_numerator, self.verification_denominator)),
            _ => bail!("unsupported pipeline role"),
        }
    }
}

/// Separate owner consent for bounded sampled custody, priced in byte-seconds.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CustodyPricing {
    pub byte_second_numerator: u64,
    pub byte_second_denominator: u64,
    pub verification_numerator: u64,
    pub verification_denominator: u64,
}
impl CustodyPricing {
    pub fn validate(&self) -> Result<()> {
        for value in [
            self.byte_second_numerator,
            self.byte_second_denominator,
            self.verification_numerator,
            self.verification_denominator,
        ] {
            if !(1..=1_000_000_000).contains(&value) {
                bail!("custody prices must be positive bounded rational credit subunits");
            }
        }
        Ok(())
    }
    pub fn rate(&self, role: u32) -> Result<(u64, u64)> {
        self.validate()?;
        match role {
            1 => Ok((self.byte_second_numerator, self.byte_second_denominator)),
            2 | 3 => Ok((self.verification_numerator, self.verification_denominator)),
            _ => bail!("unsupported custody role"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_pipeline_pricing: Option<PipelinePricing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_validation_pricing: Option<ValidationPricing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_custody_pricing: Option<CustodyPricing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_transfer_pricing: Option<TransferPricing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_pricing: Option<PublicPricing>,
    #[serde(default)]
    pub replication: Replication,
    #[serde(default)]
    pub reputation: dainet_reputation::Policy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registry: Option<dainet_registry::Policy>,
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway: Option<Gateway>,
    #[serde(default)]
    pub resources: dainet_resource_agent::Policy,
    #[serde(default = "default_quota")]
    pub storage_quota: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<dainet_p2p::Settings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_profile: Option<public_profile::NetworkProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trusted_profile_fingerprint: Option<String>,
    #[serde(default)]
    pub production_enabled: bool,
    /// Optional local transaction bridge. It is never a finality or trust source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consensus_rpc: Option<String>,
    pub mode: String,
    pub sharing: bool,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub socket_path: PathBuf,
}
impl Config {
    pub fn system() -> Self {
        Self {
            public_transfer_pricing: None,
            public_custody_pricing: None,
            public_validation_pricing: None,
            public_pipeline_pricing: None,
            public_pricing: None,
            replication: Default::default(),
            reputation: Default::default(),
            schema_version: 1,
            registry: None,
            gateway: None,
            resources: Default::default(),
            storage_quota: default_quota(),
            network: None,
            network_profile: None,
            trusted_profile_fingerprint: None,
            production_enabled: false,
            consensus_rpc: None,
            mode: "private".into(),
            sharing: false,
            data_dir: "/var/lib/dainet".into(),
            cache_dir: "/var/cache/dainet/models".into(),
            socket_path: "/run/dainet/control.sock".into(),
        }
    }
    pub fn user() -> Result<Self> {
        let home = env::var_os("HOME").context("HOME is required for user mode")?;
        let home = PathBuf::from(home);
        let data = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or(home.join(".local/share"))
            .join("dainet");
        let cache = env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .unwrap_or(home.join(".cache"))
            .join("dainet/models");
        let runtime = env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or(data.clone())
            .join("dainet");
        Ok(Self {
            data_dir: data,
            cache_dir: cache,
            socket_path: runtime.join("control.sock"),
            ..Self::system()
        })
    }
    pub fn validate(&self) -> Result<()> {
        if let Some(pricing) = &self.public_transfer_pricing {
            pricing.validate()?;
        }
        if let Some(pricing) = &self.public_pipeline_pricing {
            pricing.validate()?;
        }
        if let Some(pricing) = &self.public_validation_pricing {
            pricing.validate()?;
        }
        if let Some(pricing) = &self.public_custody_pricing {
            pricing.validate()?;
        }
        if let Some(pricing) = &self.public_pricing {
            pricing.validate()?;
        }
        if let Some(policy) = &self.registry {
            policy.validate()?;
        }
        self.resources.validate()?;
        self.reputation.validate()?;
        self.replication.validate()?;
        if self.replication.enabled
            && (self.registry.is_none() || !self.network.as_ref().is_some_and(|n| n.serve_storage))
        {
            bail!("replication requires registry and storage sharing");
        }
        if let Some(gateway) = &self.gateway {
            gateway.validate()?;
        }
        if let Some(network) = &self.network {
            network.validate()?;
        }
        if let Some(profile) = &self.network_profile {
            profile.validate()?;
        }
        if self.storage_quota == 0 || self.storage_quota > i64::MAX as u64 {
            bail!("invalid storage quota");
        }
        if self.schema_version != 1 {
            bail!("unsupported configuration schema");
        }
        match self.mode.as_str() {
            "private" => {
                if self
                    .network
                    .as_ref()
                    .is_some_and(|n| n.mode != dainet_p2p::NetworkMode::Private)
                {
                    bail!("private configuration cannot enable public-testnet networking");
                }
                if self.network_profile.is_some() || self.trusted_profile_fingerprint.is_some() {
                    bail!("private configuration cannot install a public network trust profile");
                }
                if self.production_enabled {
                    bail!("private configuration cannot enable production mode");
                }
                if self.consensus_rpc.is_some() {
                    bail!("private configuration cannot enable public consensus submission");
                }
            }
            "public-testnet" | "permissionless-testnet" | "production" => {
                let permissionless = self.mode == "permissionless-testnet";
                let production = self.mode == "production";
                if self.production_enabled != production {
                    bail!("production mode requires an explicit production_enabled boundary");
                }
                let network = self
                    .network
                    .as_ref()
                    .context("public network mode requires explicit network settings")?;
                let expected_mode = if production {
                    dainet_p2p::NetworkMode::Production
                } else if permissionless {
                    dainet_p2p::NetworkMode::PermissionlessTestnet
                } else {
                    dainet_p2p::NetworkMode::PublicTestnet
                };
                if network.mode != expected_mode {
                    bail!("top-level public mode and network.mode must match");
                }
                let profile = self
                    .network_profile
                    .as_ref()
                    .context("public network mode requires a network profile")?;
                let expected_kind = if production {
                    "production"
                } else if permissionless {
                    "permissionless-testnet"
                } else {
                    "invited-testnet"
                };
                if profile.kind != expected_kind {
                    bail!("public network profile kind does not match configured mode");
                }
                if !profile.invited_nodes.is_empty() && network.allowlist != profile.invited_nodes {
                    bail!("invited configuration differs from pinned roster");
                }
                let fingerprint = self
                    .trusted_profile_fingerprint
                    .as_deref()
                    .context("public network mode requires a pinned profile fingerprint")?;
                profile.verify_pin(fingerprint)?;
                if let Some(address) = &self.consensus_rpc {
                    consensus::validate_loopback(address)?;
                }
                if network.bootstrap != profile.bootstrap {
                    bail!(
                        "configured bootstrap addresses do not match the trusted network profile"
                    );
                }
                match (&self.registry, &profile.registry_policy) {
                    (Some(registry), Some(expected_policy)) => {
                        if registry.network != profile.network_id
                            || registry.id()? != *expected_policy
                        {
                            bail!("configured registry does not match the trusted network profile");
                        }
                    }
                    (None, None) => {}
                    _ => {
                        bail!("public registry configuration and profile pin must both be present")
                    }
                }
            }
            _ => bail!("supported modes are private, public-testnet, permissionless-testnet and production"),
        }
        if self.sharing != self.network.as_ref().is_some_and(|n| n.serve_compute)
            || self.sharing && (!self.resources.enabled || self.registry.is_none())
        {
            bail!("compute sharing requires explicit serve_compute, resources and registry policy");
        }
        for p in [&self.data_dir, &self.cache_dir, &self.socket_path] {
            if !p.is_absolute()
                || p.components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
                || p == Path::new("/")
            {
                bail!("configuration paths must be absolute, non-root and without '..'");
            }
        }
        if self.socket_path.as_os_str().len() > 100 {
            bail!("socket path exceeds 100 bytes");
        }
        if self.data_dir == self.cache_dir
            || self.socket_path == self.data_dir
            || self.socket_path == self.cache_dir
        {
            bail!("configuration paths must be distinct");
        }
        Ok(())
    }
    pub fn load(path: &Path) -> Result<Self> {
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(path)?;
        if file.metadata()?.len() > 16384 {
            bail!("configuration exceeds 16 KiB");
        }
        let mut text = String::new();
        use std::io::Read;
        file.take(16385).read_to_string(&mut text)?;
        if text.len() > 16384 {
            bail!("configuration exceeds 16 KiB");
        }
        let value: Self = toml::from_str(&text).context("invalid configuration")?;
        value.validate()?;
        Ok(value)
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        self.save_inner(path, None)
    }
    pub fn save_if_current(&self, path: &Path, revision: &str) -> Result<()> {
        self.save_inner(path, Some(revision))
    }
    fn save_inner(&self, path: &Path, revision: Option<&str>) -> Result<()> {
        self.validate()?;
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_file() || metadata.uid() != uid() {
            bail!("configuration update requires its owner");
        }
        let parent = path.parent().context("configuration parent")?;
        for ancestor in path.ancestors() {
            if fs::symlink_metadata(ancestor)?.file_type().is_symlink() {
                bail!("configuration symlink forbidden");
            }
        }
        let update_lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(parent.join(".dainet-config.lock"))?;
        let lock_meta = update_lock.metadata()?;
        if !lock_meta.is_file()
            || lock_meta.uid() != uid()
            || lock_meta.mode() & 0o077 != 0
            || lock_meta.nlink() != 1
        {
            bail!("invalid configuration lock");
        }
        lock_exclusive(&update_lock).context("configuration_busy")?;
        if let Some(expected) = revision {
            if management::revision(&Self::load(path)?)? != expected {
                bail!("configuration_changed");
            }
        }
        let temporary = parent.join(format!(".dainet-update-{}", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(metadata.mode() & 0o777)
            .open(&temporary)?;
        let result = (|| -> Result<()> {
            file.write_all(toml::to_string_pretty(self)?.as_bytes())?;
            file.sync_all()?;
            fs::rename(&temporary, path)?;
            fs::File::open(parent)?.sync_all()?;
            Ok(())
        })();
        if temporary.exists() {
            fs::remove_file(temporary)?;
        }
        result
    }
    pub fn create(&self, path: &Path) -> Result<()> {
        self.validate()?;
        let parent = path.parent().context("configuration parent missing")?;
        secure_dir(parent)?;
        // Exclusive creation never overwrites an operator's existing configuration.
        let temporary = parent.join(format!(".config-{}.tmp", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        let result = (|| -> Result<()> {
            file.write_all(toml::to_string_pretty(self)?.as_bytes())?;
            file.sync_all()?;
            fs::hard_link(&temporary, path)
                .context("configuration already exists or cannot be created")?;
            fs::File::open(parent)?.sync_all()?;
            Ok(())
        })();
        fs::remove_file(temporary)?;
        result
    }
}

pub fn secure_dir(path: &Path) -> Result<()> {
    for ancestor in path.ancestors() {
        if let Ok(meta) = fs::symlink_metadata(ancestor) {
            if meta.file_type().is_symlink() {
                bail!("symlink in configured path");
            }
        }
    }
    if !path.exists() {
        let mut builder = fs::DirBuilder::new();
        use std::os::unix::fs::DirBuilderExt;
        builder.recursive(true).mode(0o700).create(path)?;
    }
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir()
        || meta.uid() != rustix::process::getuid().as_raw()
        || meta.mode() & 0o077 != 0
    {
        bail!(
            "directory must be owned by the current user with mode 0700: {}",
            path.display()
        );
    }
    // Ancestor symlinks are rejected so configured paths cannot escape through one.
    for ancestor in path.ancestors() {
        if fs::symlink_metadata(ancestor)?.file_type().is_symlink() {
            bail!("symlink in configured path");
        }
    }
    Ok(())
}

// Field numbers are defined in proto/control-v1.proto; never silently reuse them.
#[derive(Clone, PartialEq, Message)]
pub struct ControlRequest {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(string, tag = "2")]
    pub command: String,
    #[prost(message, optional, tag = "3")]
    pub store: Option<dainet_store::rpc::Request>,
    #[prost(message, optional, tag = "4")]
    pub runtime: Option<dainet_protocol::runtime::Request>,
}
#[derive(Clone, PartialEq, Message, Serialize)]
pub struct ControlResponse {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(bool, tag = "2")]
    pub healthy: bool,
    #[prost(string, tag = "3")]
    pub software_version: String,
    #[prost(string, tag = "4")]
    pub maturity: String,
    #[prost(bool, tag = "5")]
    pub sharing: bool,
    #[prost(uint64, tag = "6")]
    pub uptime_seconds: u64,
    #[prost(string, tag = "7")]
    pub error: String,
    #[prost(message, optional, tag = "8")]
    pub network: Option<dainet_p2p::Snapshot>,
    #[prost(message, optional, tag = "9")]
    pub store: Option<dainet_store::rpc::Response>,
}

pub async fn read_message<M: Message + Default>(stream: &mut UnixStream) -> Result<M> {
    read_message_timeout(stream, TIMEOUT).await
}
pub async fn read_message_timeout<M: Message + Default>(
    stream: &mut UnixStream,
    timeout: Duration,
) -> Result<M> {
    tokio::time::timeout(timeout, async {
        let size = stream.read_u32().await? as usize;
        if size == 0 || size > MAX_FRAME {
            bail!("invalid control frame length");
        }
        let mut bytes = vec![0; size];
        stream.read_exact(&mut bytes).await?;
        let message = M::decode(bytes.as_slice())?;
        // Reject unknown fields, duplicates and alternate encodings in control v1.
        if message.encode_to_vec() != bytes {
            bail!("noncanonical control frame");
        }
        Ok(message)
    })
    .await
    .context("control read timeout")?
}
pub async fn write_message<M: Message>(stream: &mut UnixStream, value: &M) -> Result<()> {
    let bytes = value.encode_to_vec();
    if bytes.is_empty() || bytes.len() > MAX_FRAME {
        bail!("invalid control frame length");
    }
    tokio::time::timeout(TIMEOUT, async {
        stream.write_u32(bytes.len() as u32).await?;
        stream.write_all(&bytes).await?;
        anyhow::Ok(())
    })
    .await
    .context("control write timeout")?
}
pub async fn request(config: &Config, command: &str) -> Result<ControlResponse> {
    let mut stream =
        tokio::time::timeout(TIMEOUT, UnixStream::connect(&config.socket_path)).await??;
    write_message(
        &mut stream,
        &ControlRequest {
            version: CONTROL_VERSION,
            command: command.into(),
            store: None,
            runtime: None,
        },
    )
    .await?;
    let reply: ControlResponse = read_message(&mut stream).await?;
    if reply.version != CONTROL_VERSION || !reply.error.is_empty() || !reply.healthy {
        bail!("daemon returned an unhealthy or incompatible response");
    }
    Ok(reply)
}
pub fn restrict_socket(path: &Path) -> Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(())
}

pub fn uid() -> u32 {
    rustix::process::getuid().as_raw()
}
pub fn is_root() -> bool {
    uid() == 0
}
pub fn lock_exclusive(file: &fs::File) -> Result<()> {
    rustix::fs::flock(file, rustix::fs::FlockOperation::NonBlockingLockExclusive)
        .context("daemon already running or state lock unavailable")?;
    Ok(())
}

pub async fn status(config: &Config) -> Result<ControlResponse> {
    request(config, "status").await
}

pub async fn store_request(
    config: &Config,
    request: dainet_store::rpc::Request,
) -> Result<dainet_store::rpc::Response> {
    local_store_request(config, "store", request).await
}

pub async fn local_store_request(
    config: &Config,
    command: &str,
    request: dainet_store::rpc::Request,
) -> Result<dainet_store::rpc::Response> {
    local_store_request_timeout(config, command, request, TIMEOUT).await
}

pub async fn local_store_request_timeout(
    config: &Config,
    command: &str,
    request: dainet_store::rpc::Request,
    timeout: Duration,
) -> Result<dainet_store::rpc::Response> {
    let mut stream =
        tokio::time::timeout(TIMEOUT, UnixStream::connect(&config.socket_path)).await??;
    write_message(
        &mut stream,
        &ControlRequest {
            version: CONTROL_VERSION,
            command: command.into(),
            store: Some(request),
            runtime: None,
        },
    )
    .await?;
    let reply: ControlResponse = read_message_timeout(&mut stream, timeout).await?;
    if reply.version != CONTROL_VERSION || !reply.error.is_empty() {
        bail!("local request failed: {}", reply.error);
    }
    let value = reply.store.context("missing store response")?;
    if !value.error.is_empty() {
        bail!("local request failed: {}", value.error);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replication_targets_remain_bounded_and_policy_requires_storage() {
        let p = Replication::default();
        let targets: Vec<_> = [0, 1, 2, 100, usize::MAX]
            .into_iter()
            .map(|v| p.target(v))
            .collect();
        assert!(targets.windows(2).all(|v| v[0] <= v[1]));
        assert!(targets.iter().all(|v| *v >= p.minimum && *v <= p.maximum));
        let mut c = Config::system();
        c.replication.enabled = true;
        assert!(c.validate().is_err());
        let mut p = p;
        p.archival_minimum = p.minimum + 1;
        assert!(p.validate().is_err());
    }
    #[test]
    fn strict_config_rejects_unsafe_or_unsupported_values() {
        let c = Config::system();
        c.validate().unwrap();
        let text = toml::to_string(&c).unwrap();
        assert!(toml::from_str::<Config>(&(text.clone() + "unknown=true\n")).is_err());
        assert!(toml::from_str::<Config>(&(text + "schema_version=1\n")).is_err());
        for field in 0..6 {
            let mut bad = c.clone();
            match field {
                0 => bad.schema_version = 2,
                1 => bad.sharing = true,
                2 => bad.mode = "open-experimental".into(),
                3 => bad.data_dir = "/".into(),
                4 => bad.cache_dir = "/tmp/../x".into(),
                _ => bad.socket_path = "relative".into(),
            }
            assert!(bad.validate().is_err());
        }
    }

    #[test]
    fn public_testnet_requires_matching_network_mode() {
        let mut c = Config::system();
        c.mode = "public-testnet".into();
        assert!(c.validate().is_err());
    }
}
