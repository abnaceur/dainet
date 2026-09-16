//! Experimental local bridge, not a public job ingress or settlement service.
//! Every execution uses existing daemon capacity, pause, leases and systemd broker.
use anyhow::{ensure, Context, Result};
use dainet_api::{Config, ControlRequest};
use dainet_finality_verifier::{
    reference_start::GovernedAdmittedWork,
    work::{AdmittedWork, ReferenceJob, WorkPolicy},
};
use dainet_protocol::{
    reference_result::{Collector, ReferenceResult},
    runtime::{Event, Request},
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::Duration,
};
use tendermint::Time;
use tokio::net::UnixStream;

const FILES: &[(&str, &[u8])] = &[
    (
        "worker.py",
        include_bytes!("../../../runtime/python/worker.py"),
    ),
    ("wire.py", include_bytes!("../../../runtime/python/wire.py")),
    (
        "smollm.py",
        include_bytes!("../../../runtime/python/smollm.py"),
    ),
    (
        "requirements.lock",
        include_bytes!("../../../runtime/python/requirements.lock"),
    ),
];
const RAM: u64 = 2 * 1024 * 1024 * 1024;
/// Binds the exact fixed adapter/wire sources and CPU dependency lock. This is
/// neither a TEE attestation nor a complete reproducible native runtime image.
pub fn runtime_root() -> [u8; 32] {
    let mut h = blake3::Hasher::new_derive_key("dainet/reference-cpu-runtime/v1");
    for (name, data) in FILES {
        h.update(&(name.len() as u32).to_be_bytes());
        h.update(name.as_bytes());
        h.update(&(data.len() as u64).to_be_bytes());
        h.update(data);
    }
    *h.finalize().as_bytes()
}
pub fn suite_root() -> [u8; 32] {
    blake3::derive_key(
        "dainet/reference-suite/v1",
        include_bytes!("../../protocol/src/reference_result.rs"),
    )
}

fn now() -> Result<Time> {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    Ok(Time::from_unix_timestamp(
        n.as_secs().try_into()?,
        n.subsec_nanos(),
    )?)
}
fn safe_directory(path: &Path, uid: u32) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_dir() && meta.uid() == uid && meta.mode() & 0o022 == 0,
        "unsafe runtime directory"
    );
    Ok(())
}
fn exact_file(path: &Path, expected: &[u8]) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)?;
    let m = file.metadata()?;
    ensure!(
        m.is_file() && m.uid() == 0 && m.mode() & 0o022 == 0 && m.len() == expected.len() as u64,
        "unsafe or mismatched runtime file"
    );
    let mut bytes = Vec::new();
    file.by_ref()
        .take(expected.len() as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes == expected,
        "runtime bytes differ from approved build"
    );
    Ok(())
}
fn approved_generation(version: &str) -> bool {
    ["(3, 10)", "(3, 11)", "(3, 12)"].iter().any(|python| {
        let mut hash = Sha256::new();
        hash.update(FILES[3].1);
        hash.update(python.as_bytes());
        hex::encode(hash.finalize())[..24] == *version
    })
}
fn installed_runtime() -> Result<PathBuf> {
    for parent in [
        "/usr",
        "/usr/lib",
        "/usr/lib/dainet",
        "/usr/lib/dainet/runtime",
        "/opt",
        "/opt/dainet",
        "/opt/dainet/runtime",
        "/opt/dainet/runtime/versions",
    ] {
        safe_directory(Path::new(parent), 0)?;
    }
    for (name, data) in FILES {
        exact_file(&Path::new("/usr/lib/dainet/runtime").join(name), data)?;
    }
    let active = fs::canonicalize("/opt/dainet/runtime/venv")?;
    let release = active.parent().context("runtime release")?;
    ensure!(
        active.file_name().is_some_and(|s| s == "venv")
            && release.parent() == Some(Path::new("/opt/dainet/runtime/versions")),
        "unmanaged runtime environment"
    );
    let version = release
        .file_name()
        .and_then(|s| s.to_str())
        .context("runtime version")?;
    ensure!(
        version.len() == 24
            && version
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "runtime version shape"
    );
    safe_directory(release, 0)?;
    safe_directory(&active, 0)?;
    // Installer snapshots are intentionally root-only. Bind the managed release
    // name to the compiled CPU lock and supported Python version, then inspect
    // root-owned markers without requesting access to their private contents.
    ensure!(
        approved_generation(version),
        "runtime generation does not bind approved CPU lock"
    );
    for (name, length) in [("requirements.lock", FILES[3].1.len()), ("complete", 25)] {
        let marker = fs::symlink_metadata(release.join(name))?;
        ensure!(
            marker.is_file()
                && marker.uid() == 0
                && marker.mode() & 0o077 == 0
                && marker.len() == length as u64,
            "unsafe runtime installation marker"
        );
    }
    Ok(active)
}
fn configuration(p: &WorkPolicy, job: &ReferenceJob, provider: bool) -> Result<(Config, PathBuf)> {
    ensure!(
        p.runtime == runtime_root() && p.suite == suite_root(),
        "unsupported executable suite/runtime"
    );
    ensure!(
        (1..=32).contains(&job.maximum_output_tokens()),
        "reference token bound"
    );
    job.ensure_policy(p)?;
    let generation = installed_runtime()?;
    let config = Config::load(Path::new("/etc/dainet/config.toml"))?;
    ensure!(
        config.socket_path == Path::new("/run/dainet/control.sock")
            && config.data_dir == Path::new("/var/lib/dainet")
            && config.cache_dir == Path::new("/var/cache/dainet/models"),
        "system node paths required"
    );
    let identity = dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?;
    ensure!(
        !provider || identity.public_key().as_slice() == p.provider,
        "admission belongs to another local provider"
    );
    // Do not let an approved runtime digest authorize a different architecture.
    let root = format!("blake3:{}", hex::encode(&p.model));
    let mut bytes = Vec::new();
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(
            config
                .cache_dir
                .join("manifests")
                .join(hex::encode(&p.model)),
        )?
        .take(dainet_store::manifest::MAX_MANIFEST as u64 + 129)
        .read_to_end(&mut bytes)?;
    let m = dainet_store::manifest::verify(&bytes)?;
    ensure!(
        m.id()? == root && m.runtime == "smollm2-135m-instruct-v1",
        "unsupported reference model"
    );
    ensure!(
        config.resources.enabled && config.resources.ram_bytes >= RAM,
        "owner resources insufficient or disabled"
    );
    Ok((config, generation))
}
/// Actual completed local run, bound to the complete admitted context. It is not
/// a settlement receipt; no public reward is issued by this module.
pub struct ExecutedWork {
    admission: AdmittedWork,
    result: ReferenceResult,
}
impl ExecutedWork {
    pub fn admission(&self) -> &AdmittedWork {
        &self.admission
    }
    pub fn result(&self) -> &ReferenceResult {
        &self.result
    }
}

/// Actual completed local run under the governed rules-v3 admission path. The
/// result is still only runtime evidence: payment requires independent review,
/// finalized decision certificates and the reservation state machine.
pub struct ExecutedGovernedWork {
    admission: GovernedAdmittedWork,
    result: ReferenceResult,
}
impl ExecutedGovernedWork {
    pub fn admission(&self) -> &GovernedAdmittedWork {
        &self.admission
    }
    pub fn result(&self) -> &ReferenceResult {
        &self.result
    }
}

#[derive(Clone, Copy)]
enum RuntimeAdmission<'a> {
    Legacy(&'a AdmittedWork),
    Governed(&'a GovernedAdmittedWork),
}
impl RuntimeAdmission<'_> {
    fn ensure_fresh(self, now: Time) -> Result<()> {
        match self {
            Self::Legacy(admission) => admission.ensure_fresh(now),
            Self::Governed(admission) => admission.ensure_fresh(now),
        }
    }
}

/// Consumes the only admitted-work value. Capacity/permission failures retain
/// its durable tombstone; they do not authorize automatic retries or a refund.
pub async fn execute(admission: AdmittedWork) -> Result<ExecutedWork> {
    admission.ensure_fresh(now()?)?;
    let (config, generation) = configuration(admission.policy(), admission.job(), true)?;
    let mut scope = admission.policy().application_genesis.to_vec();
    scope.extend_from_slice(&admission.offer().work_id);
    let job_id = hex::encode(&blake3::derive_key("dainet/admitted-runtime-job/v1", &scope)[..16]);
    let result = run(
        &config,
        admission.policy(),
        admission.job(),
        &job_id,
        Some(RuntimeAdmission::Legacy(&admission)),
    )
    .await?;
    ensure!(
        installed_runtime()? == generation,
        "runtime generation changed during execution"
    );
    Ok(ExecutedWork { admission, result })
}

/// Execute one finalized governed provider start. The start nonce is included in
/// the local runtime job identity so a different funded start cannot alias an old
/// runtime stream even when the business work ID is reused by invalid input.
pub async fn execute_governed(admission: GovernedAdmittedWork) -> Result<ExecutedGovernedWork> {
    admission.ensure_fresh(now()?)?;
    let (config, generation) = configuration(admission.policy(), admission.job(), true)?;
    let mut scope = admission.policy().application_genesis.to_vec();
    scope.extend_from_slice(&admission.offer().work_id);
    scope.extend_from_slice(admission.start_nonce());
    let job_id =
        hex::encode(&blake3::derive_key("dainet/governed-admitted-runtime-job/v1", &scope)[..16]);
    let result = run(
        &config,
        admission.policy(),
        admission.job(),
        &job_id,
        Some(RuntimeAdmission::Governed(&admission)),
    )
    .await?;
    ensure!(
        installed_runtime()? == generation,
        "runtime generation changed during governed execution"
    );
    Ok(ExecutedGovernedWork { admission, result })
}

/// Run one independent reference recomputation and return the observed canonical
/// result without interpreting whether it agrees with another participant. This
/// is evidence only; callers must bind it to a funded reviewer/adjudicator role
/// and a finalized start before signing any decision.
pub async fn recompute_observed(
    policy: &WorkPolicy,
    job: &ReferenceJob,
    attempt: [u8; 16],
) -> Result<ReferenceResult> {
    let (config, generation) = configuration(policy, job, false)?;
    let actual = run(&config, policy, job, &hex::encode(attempt), None).await?;
    ensure!(
        installed_runtime()? == generation,
        "runtime generation changed during recomputation"
    );
    Ok(actual)
}

/// Independent local recomputation. Callers must gate validator membership,
/// assignment, funding and anti-abuse before calling. This does not sign a vote.
/// It cannot accept a supplied "local result" instead of executing the daemon.
pub async fn recompute(
    policy: &WorkPolicy,
    job: &ReferenceJob,
    attempt: [u8; 16],
    expected: &ReferenceResult,
) -> Result<ReferenceResult> {
    let actual = recompute_observed(policy, job, attempt).await?;
    ensure!(
        actual.matches(expected),
        "independent reference result mismatch"
    );
    Ok(actual)
}
async fn run(
    config: &Config,
    policy: &WorkPolicy,
    job: &ReferenceJob,
    job_id: &str,
    admission: Option<RuntimeAdmission<'_>>,
) -> Result<ReferenceResult> {
    let duration = Duration::from_secs(u64::from(config.resources.max_seconds) + 8);
    tokio::time::timeout(duration, async {
        safe_directory(Path::new("/run/dainet"), rustix::process::getuid().as_raw())?;
        let mut stream = tokio::time::timeout(
            Duration::from_secs(3),
            UnixStream::connect(&config.socket_path),
        )
        .await??;
        ensure!(
            stream.peer_cred()?.uid() == rustix::process::getuid().as_raw(),
            "wrong local daemon identity"
        );
        if let Some(admission) = admission {
            admission.ensure_fresh(now()?)?;
        }
        let request = Request {
            version: 1,
            job_id: job_id.into(),
            model_root: format!("blake3:{}", hex::encode(&policy.model)),
            prompt: job.prompt().into(),
            max_tokens: job.maximum_output_tokens(),
            memory_bytes: RAM,
            device: "cpu".into(),
            mode: "local".into(),
            ..Default::default()
        };
        dainet_api::write_message(
            &mut stream,
            &ControlRequest {
                version: dainet_api::CONTROL_VERSION,
                command: "infer".into(),
                runtime: Some(request),
                store: None,
            },
        )
        .await?;
        let mut collector = Collector::new(
            job_id,
            job.commitment(),
            job.maximum_output_tokens(),
            config.resources.max_output_bytes as usize,
        )?;
        loop {
            let event: Event = dainet_api::read_message_timeout(&mut stream, duration).await?;
            collector.push(&event)?;
            if event.kind == 2 {
                break;
            }
        }
        let mut trailing = [0u8; 1];
        ensure!(
            tokio::time::timeout(
                Duration::from_secs(3),
                tokio::io::AsyncReadExt::read(&mut stream, &mut trailing)
            )
            .await??
                == 0,
            "trailing runtime output"
        );
        collector.finish()
    })
    .await
    .context("reference execution deadline; stream closed to cancel")?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    #[test]
    fn runtime_files_reject_mismatches_symlinks_and_writable_inputs() {
        let dir = std::env::temp_dir().join(format!("dainet-runtime-pin-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("worker.py");
        fs::write(&path, b"approved source").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        if rustix::process::getuid().as_raw() == 0 {
            exact_file(&path, b"approved source").unwrap();
        } else {
            assert!(exact_file(&path, b"approved source").is_err());
        }
        assert!(exact_file(&path, b"different bytes").is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
        assert!(exact_file(&path, b"approved source").is_err());
        let link = dir.join("link.py");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(exact_file(&link, b"approved source").is_err());
        assert!(approved_generation("cf9364ca970b31c0b8324083"));
        assert!(!approved_generation("000000000000000000000000"));
        assert_ne!(runtime_root(), suite_root());
        fs::remove_dir_all(dir).unwrap();
    }
}
