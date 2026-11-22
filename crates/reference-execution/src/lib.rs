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
    runtime::{Event, FundedExecution, Request},
    settlement::{evidence_content_root, evidence_events, validate_evidence, EvidenceReference},
};
use dainet_settlement::reference_funding::{
    decision_vote_signing_bytes, Assignment, Decision, DecisionCertificate, DecisionVote,
    Reservation,
};
use prost::Message;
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

/// Compute the exact runtime and verification commitments for a genesis assignment.
pub fn work_commitments(service: &str) -> Result<([u8; 32], [u8; 32])> {
    let runtime = runtime_root();
    match service {
        "inference" => Ok((runtime, suite_root())),
        "pipeline" => Ok((
            dainet_settlement::pipeline_work::pipeline_runtime(&runtime)?,
            dainet_settlement::pipeline_work::pipeline_suite(),
        )),
        "validation" => Ok((
            dainet_settlement::validation_work::validation_runtime(&runtime)?,
            dainet_settlement::validation_work::validation_suite(),
        )),
        _ => anyhow::bail!("expected inference, validation, or pipeline"),
    }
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
/// Check the fixed CPU installation without reading node identity or node state.
/// Brokers use the returned generation to detect a replacement during execution.
pub fn installed_runtime() -> Result<PathBuf> {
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
fn configuration_from(
    p: &WorkPolicy,
    job: &ReferenceJob,
    provider: bool,
    supplied: Option<&Config>,
) -> Result<(Config, PathBuf)> {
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
    let config = match supplied {
        Some(config) => config.clone(),
        None => Config::load(Path::new("/etc/dainet/config.toml"))?,
    };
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
fn configuration(p: &WorkPolicy, job: &ReferenceJob, provider: bool) -> Result<(Config, PathBuf)> {
    configuration_from(p, job, provider, None)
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
    events: Vec<u8>,
}
impl ExecutedGovernedWork {
    pub fn admission(&self) -> &GovernedAdmittedWork {
        &self.admission
    }
    pub fn result(&self) -> &ReferenceResult {
        &self.result
    }
    /// Reconstruct the exact bounded provider evidence from the runtime stream
    /// captured during this one-use governed execution.
    pub fn evidence(&self) -> Result<EvidenceReference> {
        build_provider_evidence(
            self.admission.policy(),
            self.admission.job().prompt().to_owned(),
            self.admission.job().maximum_output_tokens(),
            self.events.clone(),
        )
    }
}

struct RuntimeOutput {
    result: ReferenceResult,
    events: Vec<u8>,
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
        None,
    )
    .await?
    .result;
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
    let funded = funded_hint_for_config(
        &config,
        FundedExecution {
            work_policy: admission.policy().policy.clone(),
            payer: admission.offer().payer.to_vec(),
            intent: admission.offer().intent.to_vec(),
            executor: admission.policy().provider.clone(),
            work_id: admission.offer().work_id.to_vec(),
            start_nonce: admission.start_nonce().to_vec(),
            role: 1,
            runtime: admission.policy().runtime.clone(),
            suite: admission.policy().suite.clone(),
            ..Default::default()
        },
    )?;
    let output = run(
        &config,
        admission.policy(),
        admission.job(),
        &job_id,
        Some(RuntimeAdmission::Governed(&admission)),
        funded,
    )
    .await?;
    ensure!(
        installed_runtime()? == generation,
        "runtime generation changed during governed execution"
    );
    Ok(ExecutedGovernedWork {
        admission,
        result: output.result,
        events: output.events,
    })
}

/// Independently execute the pinned reference runtime and return the canonical
/// result. Callers still must authenticate assignment, funding and finalized role
/// starts before using this output in a vote.
pub async fn recompute_result(
    policy: &WorkPolicy,
    job: &ReferenceJob,
    attempt: [u8; 16],
) -> Result<ReferenceResult> {
    let (config, generation) = configuration(policy, job, false)?;
    let actual = run(&config, policy, job, &hex::encode(attempt), None, None)
        .await?
        .result;
    ensure!(
        installed_runtime()? == generation,
        "runtime generation changed during recomputation"
    );
    Ok(actual)
}

/// Daemon-owned variant of [`recompute_result`] which uses the already parsed
/// configuration. The same fixed system paths, pinned runtime, model manifest,
/// resource bounds and local socket identity checks remain mandatory.
pub async fn recompute_result_with_config(
    config: &Config,
    policy: &WorkPolicy,
    job: &ReferenceJob,
    attempt: [u8; 16],
) -> Result<ReferenceResult> {
    recompute_funded_result_with_config(config, policy, job, attempt, None).await
}
async fn recompute_funded_result_with_config(
    config: &Config,
    policy: &WorkPolicy,
    job: &ReferenceJob,
    attempt: [u8; 16],
    funded: Option<FundedExecution>,
) -> Result<ReferenceResult> {
    let (config, generation) = configuration_from(policy, job, false, Some(config))?;
    let actual = run(&config, policy, job, &hex::encode(attempt), None, funded)
        .await?
        .result;
    ensure!(
        installed_runtime()? == generation,
        "runtime generation changed during recomputation"
    );
    Ok(actual)
}

/// A provider transcript whose canonical event stream and result commitment
/// have been checked against the exact funded job.
pub struct VerifiedProviderEvidence {
    job: ReferenceJob,
    result: ReferenceResult,
}
impl VerifiedProviderEvidence {
    pub fn job(&self) -> &ReferenceJob {
        &self.job
    }
    pub fn result(&self) -> &ReferenceResult {
        &self.result
    }
}

/// Construct the canonical inline evidence that the provider distributes after
/// its result commitment is finalized. This deliberately contains the prompt;
/// callers must send it only over the participant-authorized settlement path.
pub fn build_provider_evidence(
    policy: &WorkPolicy,
    prompt: String,
    maximum_output_tokens: u32,
    event_bytes: Vec<u8>,
) -> Result<EvidenceReference> {
    let job = ReferenceJob::new(policy, prompt.clone(), maximum_output_tokens)?;
    let mut evidence = EvidenceReference {
        version: 2,
        result: vec![0; 32],
        transcript: blake3::derive_key("dainet/provider-event-transcript/v1", &event_bytes)
            .to_vec(),
        content_root: String::new(),
        prompt,
        maximum_output_tokens,
        events: event_bytes,
    };
    let events = evidence_events(&evidence)?;
    let first = events
        .first()
        .context("provider event transcript is empty")?;
    ensure!(!first.job_id.is_empty(), "provider event job id missing");
    let mut collector = Collector::new(
        &first.job_id,
        job.commitment(),
        maximum_output_tokens,
        65_536,
    )?;
    for event in &events {
        collector.push(event)?;
    }
    evidence.result = collector.finish()?.commitment().to_vec();
    evidence.content_root = evidence_content_root(&evidence)?;
    validate_evidence(&evidence)?;
    Ok(evidence)
}

pub fn verify_provider_evidence(
    policy: &WorkPolicy,
    evidence: &EvidenceReference,
) -> Result<VerifiedProviderEvidence> {
    validate_evidence(evidence)?;
    ensure!(evidence.version == 2, "inline provider evidence required");
    let job = ReferenceJob::new(
        policy,
        evidence.prompt.clone(),
        evidence.maximum_output_tokens,
    )?;
    let events = evidence_events(evidence)?;
    let first = events
        .first()
        .context("provider event transcript is empty")?;
    ensure!(!first.job_id.is_empty(), "provider event job id missing");
    let mut collector = Collector::new(
        &first.job_id,
        job.commitment(),
        job.maximum_output_tokens(),
        65_536,
    )?;
    for event in &events {
        collector.push(event)?;
    }
    let result = collector.finish()?;
    ensure!(
        result.commitment().as_slice() == evidence.result,
        "provider result commitment mismatch"
    );
    Ok(VerifiedProviderEvidence { job, result })
}

pub struct DecisionRequest<'a> {
    pub config: &'a Config,
    pub policy: &'a WorkPolicy,
    pub assignment: &'a Assignment,
    pub reservation: &'a Reservation,
    pub evidence: &'a EvidenceReference,
    pub signer: &'a dainet_identity::Identity,
    pub work_id: [u8; 32],
    pub start_nonce: [u8; 32],
    pub attempt: [u8; 16],
    /// 1 review, 2 adjudication.
    pub phase: u32,
}

/// Produce exactly one funded role vote after authenticating the complete
/// assignment/reservation/start/evidence context and independently executing
/// the pinned reference runtime.
pub async fn build_decision_fragment(request: DecisionRequest<'_>) -> Result<DecisionCertificate> {
    ensure!(matches!(request.phase, 1 | 2), "invalid decision phase");
    request.assignment.validate()?;
    let funding = request
        .reservation
        .funding
        .as_ref()
        .context("missing funded reservation")?;
    let assignment_id = request.assignment.id()?;
    let provider_evidence = verify_provider_evidence(request.policy, request.evidence)?;
    ensure!(
        funding.version
            == if request
                .config
                .network_profile
                .as_ref()
                .map(|profile| profile.reference_rules())
                .transpose()?
                .is_some_and(|rules| rules >= 7)
            {
                3
            } else {
                2
            }
            && funding.assignment == assignment_id
            && funding.job == provider_evidence.job().commitment()
            && funding.provider == request.policy.provider
            && request.assignment.genesis == request.policy.application_genesis
            && request.assignment.policy == request.policy.policy
            && request.assignment.model == request.policy.model
            && request.assignment.runtime == request.policy.runtime
            && request.assignment.suite == request.policy.suite,
        "decision funding/execution scope mismatch"
    );
    ensure!(
        request.reservation.remaining > 0
            && request.reservation.result_conflict.is_empty()
            && request.reservation.result == provider_evidence.result().commitment(),
        "provider result is not the unique committed reservation result"
    );
    if request.phase == 1 {
        ensure!(
            request.reservation.review.is_none() && request.reservation.challenge.is_empty(),
            "reservation is not awaiting review"
        );
    } else {
        ensure!(
            !request.reservation.challenge.is_empty()
                && request.reservation.adjudication.is_none()
                && request.reservation.adjudication_conflict.is_empty(),
            "reservation is not in an adjudicable dispute state"
        );
    }

    let provider_line = funding
        .lines
        .iter()
        .find(|entry| entry.role == 1)
        .and_then(|entry| entry.terms.as_ref())
        .context("missing funded provider line")?;
    ensure!(
        provider_line.payee == funding.provider
            && provider_line.job_commitment == funding.job
            && provider_line.policy == request.assignment.policy,
        "provider line scope mismatch"
    );
    let provider_start = request
        .reservation
        .starts
        .iter()
        .find(|start| start.work_id == provider_line.work_id)
        .context("provider result lacks finalized provider start")?;

    let key = request.signer.public_key();
    let (role, committee) = if request.phase == 1 {
        (2, &request.assignment.reviewers)
    } else {
        (3, &request.assignment.adjudicators)
    };
    ensure!(
        committee.contains(&key.to_vec())
            && key.as_slice() != funding.payer
            && key.as_slice() != funding.provider,
        "signer is not an independent assigned decision member"
    );
    let line = funding
        .lines
        .iter()
        .find(|entry| {
            entry.role == role
                && entry
                    .terms
                    .as_ref()
                    .is_some_and(|line| line.payee == key && line.work_id == request.work_id)
        })
        .and_then(|entry| entry.terms.as_ref())
        .context("decision work is not funded by this reservation")?;
    ensure!(
        line.maximum_units == 1
            && line.job_commitment == funding.job
            && line.policy == request.assignment.policy
            && request.reservation.starts.iter().any(|start| {
                start.work_id == request.work_id && start.nonce == request.start_nonce
            }),
        "decision vote lacks exact finalized funded start"
    );

    let funded = funded_hint_for_config(
        request.config,
        FundedExecution {
            work_policy: request.policy.policy.clone(),
            payer: funding.payer.clone(),
            intent: funding.intent.clone(),
            executor: key.to_vec(),
            work_id: request.work_id.to_vec(),
            start_nonce: request.start_nonce.to_vec(),
            role,
            runtime: request.policy.runtime.clone(),
            suite: request.policy.suite.clone(),
            ..Default::default()
        },
    )?;
    let actual = recompute_funded_result_with_config(
        request.config,
        request.policy,
        provider_evidence.job(),
        request.attempt,
        funded,
    )
    .await?;
    let accepted = actual.matches(provider_evidence.result());
    let provider_units = if accepted {
        let units = u64::from(provider_evidence.result().generated_tokens());
        ensure!(
            units > 0 && units <= provider_line.maximum_units,
            "provider units exceed funded line"
        );
        units
    } else {
        ensure!(
            actual.commitment() != provider_evidence.result().commitment(),
            "rejection must bind a distinct independently recomputed result"
        );
        0
    };
    let decision = Decision {
        version: 1,
        phase: request.phase,
        genesis: funding.reservation_genesis.clone(),
        intent: funding.intent.clone(),
        assignment: assignment_id,
        assignment_epoch: request.assignment.epoch,
        job: funding.job.clone(),
        suite: request.assignment.suite.clone(),
        provider_work_id: provider_line.work_id.clone(),
        provider_start_nonce: provider_start.nonce.clone(),
        provider_result: provider_evidence.result().commitment().to_vec(),
        expected_result: actual.commitment().to_vec(),
        accepted,
        provider_units,
        challenge: if request.phase == 1 {
            Vec::new()
        } else {
            request.reservation.challenge.clone()
        },
    };
    let vote = DecisionVote {
        key: key.to_vec(),
        work_id: request.work_id.to_vec(),
        start_nonce: request.start_nonce.to_vec(),
        signature: request
            .signer
            .sign(&decision_vote_signing_bytes(
                &decision,
                &request.work_id,
                &request.start_nonce,
            ))
            .to_vec(),
    };
    let certificate = DecisionCertificate {
        decision: Some(decision),
        votes: vec![vote],
    };
    ensure!(
        certificate.encoded_len() <= 16_384,
        "decision certificate fragment exceeds bound"
    );
    Ok(certificate)
}

/// Independent local recomputation requiring an exact transcript match. This is
/// retained for callers that must fail closed rather than produce a rejection.
pub async fn recompute(
    policy: &WorkPolicy,
    job: &ReferenceJob,
    attempt: [u8; 16],
    expected: &ReferenceResult,
) -> Result<ReferenceResult> {
    let actual = recompute_result(policy, job, attempt).await?;
    ensure!(
        actual.matches(expected),
        "independent reference result mismatch"
    );
    Ok(actual)
}
fn funded_hint_for_config(
    config: &Config,
    mut hint: FundedExecution,
) -> Result<Option<FundedExecution>> {
    let Some(profile) = &config.network_profile else {
        return Ok(None);
    };
    if profile.reference_rules()? < 5 {
        return Ok(None);
    }
    let fingerprint = config
        .trusted_profile_fingerprint
        .as_ref()
        .context("funded profile pin")?;
    profile.verify_pin(fingerprint)?;
    if profile.reference_rules()? < 8 {
        ensure!(
            hex::encode(&hint.work_policy) == profile.work_policy,
            "funded legacy policy mismatch"
        );
        hint.work_policy.clear();
    } else {
        ensure!(
            hint.work_policy.len() == 32 && hint.work_policy.iter().any(|b| *b != 0),
            "funded catalog policy selector"
        );
    }
    hint.profile_fingerprint = fingerprint.clone();
    Ok(Some(hint))
}

async fn run(
    config: &Config,
    policy: &WorkPolicy,
    job: &ReferenceJob,
    job_id: &str,
    admission: Option<RuntimeAdmission<'_>>,
    funded: Option<FundedExecution>,
) -> Result<RuntimeOutput> {
    let duration = Duration::from_secs(
        u64::from(config.resources.max_seconds) + 8 + if funded.is_some() { 45 } else { 0 },
    );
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
            purpose: if funded.is_some() { 4 } else { 0 },
            certificate: funded
                .as_ref()
                .map(Message::encode_to_vec)
                .unwrap_or_default(),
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
        let mut events = Vec::new();
        let mut event_count = 0_usize;
        loop {
            let event: Event = dainet_api::read_message_timeout(&mut stream, duration).await?;
            collector.push(&event)?;
            event_count += 1;
            ensure!(event_count <= 33, "provider evidence event count");
            event.encode_length_delimited(&mut events)?;
            ensure!(events.len() <= 40_000, "provider evidence transcript size");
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
        Ok(RuntimeOutput {
            result: collector.finish()?,
            events,
        })
    })
    .await
    .context("reference execution deadline; stream closed to cancel")?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn policy() -> WorkPolicy {
        WorkPolicy {
            application_genesis: vec![1; 32],
            provider: dainet_identity::Identity::generate().public_key().to_vec(),
            policy: vec![2; 32],
            suite: vec![3; 32],
            model: vec![4; 32],
            runtime: vec![5; 32],
            maximum_header_age_seconds: 5,
            minimum_claim_lead_blocks: 2,
        }
    }

    #[test]
    fn provider_evidence_round_trips_exact_job_and_transcript() {
        let policy = policy();
        let job_id = "0123456789abcdef0123456789abcdef";
        let mut events = Vec::new();
        Event {
            version: 1,
            job_id: job_id.into(),
            kind: 1,
            token_id: 2,
            generated_tokens: 1,
            input_tokens: 4,
            ..Default::default()
        }
        .encode_length_delimited(&mut events)
        .unwrap();
        Event {
            version: 1,
            job_id: job_id.into(),
            kind: 2,
            generated_tokens: 1,
            input_tokens: 4,
            ..Default::default()
        }
        .encode_length_delimited(&mut events)
        .unwrap();
        let evidence =
            build_provider_evidence(&policy, "private prompt".into(), 1, events).unwrap();
        let verified = verify_provider_evidence(&policy, &evidence).unwrap();
        assert_eq!(verified.job().prompt(), "private prompt");
        assert_eq!(verified.result().generated_tokens(), 1);

        let mut altered = evidence;
        altered.prompt.push('!');
        assert!(verify_provider_evidence(&policy, &altered).is_err());
    }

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
