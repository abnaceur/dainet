use anyhow::{bail, Context, Result};
use dainet_api::Config;
use dainet_protocol::runtime::{Event, Request};
use prost::Message;
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    process::Command,
    sync::Semaphore,
};
pub(crate) const SOCKET: &str = "/run/dainet-runtime/broker.sock";
const JOBS: &str = "/var/cache/dainet-runtime/jobs";
pub async fn read<M: Message + Default, R: AsyncRead + Unpin>(stream: &mut R) -> Result<M> {
    read_bounded(stream, 65536).await
}
async fn read_bounded<M: Message + Default, R: AsyncRead + Unpin>(
    stream: &mut R,
    maximum: usize,
) -> Result<M> {
    let size = stream.read_u32().await? as usize;
    if size == 0 || size > maximum {
        bail!("runtime_frame_size");
    }
    let mut bytes = vec![0; size];
    stream.read_exact(&mut bytes).await?;
    let value = M::decode(bytes.as_slice())?;
    if value.encode_to_vec() != bytes {
        bail!("runtime_noncanonical_frame");
    }
    Ok(value)
}
pub async fn write<M: Message, W: AsyncWrite + Unpin>(stream: &mut W, value: &M) -> Result<()> {
    write_bounded(stream, value, 65536).await
}
pub(crate) async fn write_registry_control<W: AsyncWrite + Unpin>(
    stream: &mut W,
    request: &Request,
) -> Result<()> {
    ensure_registry_control(request)?;
    write_bounded(
        stream,
        request,
        dainet_protocol::runtime::MAX_REGISTRY_UPDATE + 128,
    )
    .await
}
async fn write_bounded<M: Message, W: AsyncWrite + Unpin>(
    stream: &mut W,
    value: &M,
    maximum: usize,
) -> Result<()> {
    let bytes = value.encode_to_vec();
    if bytes.is_empty() || bytes.len() > maximum {
        bail!("runtime_frame_size");
    }
    stream.write_u32(bytes.len() as u32).await?;
    stream.write_all(&bytes).await?;
    Ok(())
}
fn account(name: &str) -> Result<(u32, u32)> {
    let text = fs::read_to_string("/etc/passwd")?;
    let fields: Vec<_> = text
        .lines()
        .find(|line| line.split(':').next() == Some(name))
        .context("required service account missing")?
        .split(':')
        .collect();
    Ok((
        fields.get(2).context("uid")?.parse()?,
        fields.get(3).context("gid")?.parse()?,
    ))
}
fn now() -> Result<u64> {
    Ok(std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs())
}
fn private(path: &Path, uid: u32, gid: u32, mode: u32) -> Result<()> {
    std::os::unix::fs::chown(path, Some(uid), Some(gid))?;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    Ok(())
}
fn materialize(
    config: &Config,
    root: &str,
    directory: &Path,
    uid: u32,
    gid: u32,
    stage: u32,
) -> Result<dainet_store::manifest::Manifest> {
    dainet_store::manifest::validate_hash(root)?;
    let mut bytes = Vec::new();
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(config.cache_dir.join("manifests").join(&root[7..]))?
        .take(dainet_store::manifest::MAX_MANIFEST as u64 + 129)
        .read_to_end(&mut bytes)?;
    let model = dainet_store::manifest::verify(&bytes)?;
    if model.id()? != root {
        bail!("model identity mismatch");
    }
    let selected = dainet_store::manifest::execution_artifacts(&model, stage)?;
    // Check the actual target filesystem, which can differ from the model store.
    let required = selected.iter().try_fold(0u64, |sum, artifact| {
        sum.checked_add(artifact.size)
            .context("materialized size overflow")
    })?;
    let disk = rustix::fs::statvfs(directory.parent().context("job parent")?)?;
    if u128::from(disk.f_bavail) * u128::from(disk.f_frsize)
        < u128::from(config.resources.minimum_disk_bytes) + u128::from(required)
    {
        bail!("insufficient job filesystem space after owner reserve");
    }
    dainet_store::verify_execution(&config.cache_dir, &model, stage)?;
    fs::create_dir(directory)?;
    private(directory, uid, gid, 0o500)?;
    for artifact in selected {
        let path = directory.join(&artifact.path);
        let mut output = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o400)
            .open(&path)?;
        for chunk in &artifact.chunks {
            let mut input = fs::OpenOptions::new()
                .read(true)
                .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
                .open(config.cache_dir.join("chunks").join(&chunk.hash[7..]))?;
            std::io::copy(
                &mut std::io::Read::by_ref(&mut input).take(chunk.size),
                &mut output,
            )?;
        }
        output.flush()?;
        if dainet_store::digest(&path, "dainet/artifact/v1")? != artifact.hash {
            bail!("materialized_artifact_integrity");
        }
        private(&path, uid, gid, 0o400)?;
    }
    Ok(model)
}
pub async fn run() -> Result<()> {
    if !dainet_api::is_root() {
        bail!("runtime broker requires its systemd root service");
    }
    let config = Config::load(Path::new("/etc/dainet/config.toml"))?;
    if config.cache_dir != Path::new("/var/cache/dainet/models") {
        bail!("runtime requires system model cache");
    }
    let (node_uid, _) = account("dainet")?;
    let (worker_uid, worker_gid) = account("dainet-worker")?;
    fs::create_dir_all(JOBS)?;
    fs::set_permissions(JOBS, fs::Permissions::from_mode(0o700))?;
    // Only broker-created scratch directories live here. A broker crash must
    // not accumulate large copies or leave a worker using an obsolete lease.
    let stale = fs::read_dir(JOBS)?.collect::<std::io::Result<Vec<_>>>()?;
    if stale.len() > 64 {
        bail!("unexpected scratch directory count; inspect runtime cache");
    }
    for entry in stale {
        let name = entry.file_name();
        let name = name.to_str().context("invalid runtime scratch name")?;
        if name.len() != 32
            || !name
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || !entry.file_type()?.is_dir()
        {
            bail!("unexpected runtime scratch entry; refusing cleanup");
        }
        let _ = tokio::time::timeout(
            Duration::from_secs(10),
            Command::new("/usr/bin/systemctl")
                .args(["stop", &format!("dainet-job-{name}.service")])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .status(),
        )
        .await??;
        fs::remove_dir_all(entry.path())?;
    }
    if Path::new(SOCKET).exists() {
        fs::remove_file(SOCKET)?;
    }
    let listener = UnixListener::bind(SOCKET)?;
    private(Path::new(SOCKET), node_uid, worker_gid, 0o600)?;
    let capacity = Arc::new(Semaphore::new(1)); // One isolated reference worker until aggregate device scheduling is introduced.
    let mut tasks = tokio::task::JoinSet::new();
    let mut stop = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    loop {
        tokio::select! {
            _=stop.recv()=>break,
            Some(_)=tasks.join_next(),if !tasks.is_empty()=>{},
            incoming=listener.accept()=> {
                let (mut stream,_)=incoming?;let uid=stream.peer_cred()?.uid();if uid!=node_uid && uid!=0 {continue;}
                // Cancellation closes the old stream before its systemd worker
                // and scratch files finish cleanup. Retain exclusive capacity
                // through cleanup, but allow the next authenticated requester a
                // bounded handoff. Awaiting here permits only one pending
                // admission; it cannot spawn an unbounded queue of waiters.
                let Ok(Ok(permit))=tokio::time::timeout(Duration::from_secs(3),capacity.clone().acquire_owned()).await else {let _=write(&mut stream,&Event {version:1,kind:3,error:"runtime_busy".into(),..Default::default()}).await;continue;};
                tasks.spawn(async move {let _permit=permit;if let Err(error)=serve(&mut stream,worker_uid,worker_gid).await {let _=write(&mut stream,&Event {version:1,kind:3,error:error.to_string(),..Default::default()}).await;}});
            }
        }
    }
    tasks.shutdown().await;
    fs::remove_file(SOCKET)?;
    Ok(())
}
async fn serve(stream: &mut UnixStream, uid: u32, gid: u32) -> Result<()> {
    let mut request: Request = tokio::time::timeout(
        Duration::from_secs(3),
        read_bounded(stream, dainet_protocol::runtime::MAX_REGISTRY_UPDATE + 128),
    )
    .await??;
    if matches!(request.purpose, 2 | 3 | 5) {
        ensure_registry_control(&request)?;
        // Reload root-owned owner configuration for this trust operation. The
        // courier cannot select a profile through its payload.
        let configured = Config::load(Path::new("/etc/dainet/config.toml"))?;
        let trust = crate::runtime_registry::RegistryTrust::new(
            Path::new(crate::runtime_registry::STATE_DIRECTORY),
            crate::runtime_registry::RegistryPin::from_config(&configured)?,
        )?;
        let time = tendermint::Time::from_unix_timestamp(now()?.try_into()?, 0)?;
        if request.purpose == 5 {
            let caller = stream.peer_cred()?.uid();
            let value = trust.recovery_control(&request.certificate, caller, time)?;
            return write(
                stream,
                &Event {
                    version: 1,
                    kind: 4,
                    text: value.to_string(),
                    ..Default::default()
                },
            )
            .await;
        }
        let mut retirements = Vec::new();
        let height = if request.purpose == 2 {
            trust.update(&request.certificate, time)?
        } else {
            let update = crate::runtime_registry::parse(&request.certificate)?;
            if !update.primary.is_empty()
                || !update.witness.is_empty()
                || !update.assignment.is_empty()
                || !update.policy.is_empty()
                || !update.registry.is_empty()
                || !update.retirements.is_empty()
                || Some(update.profile_fingerprint.as_str())
                    != configured.trusted_profile_fingerprint.as_deref()
            {
                bail!("registry status scope");
            }
            retirements = trust.retirement_hints(&update.checkpoint, time)?;
            trust.height(&update.checkpoint, time)?
        };
        return write(
            stream,
            &Event {
                version: 1,
                kind: 4,
                text: serde_json::json!({"height":height,
            "profile_fingerprint":configured.trusted_profile_fingerprint,"retirements":retirements})
                .to_string(),
                ..Default::default()
            },
        )
        .await;
    }
    if request.encoded_len() > 65536 {
        bail!("runtime_frame_size");
    }
    // Proof controls and worker requests must observe the same current owner pin.
    let configured = Config::load(Path::new("/etc/dainet/config.toml"))?;
    let config = &configured;
    if config.cache_dir != Path::new("/var/cache/dainet/models") {
        bail!("runtime requires system model cache");
    }
    let funded_pipeline = request.purpose == dainet_protocol::pipeline::BROKER_PURPOSE;
    if funded_pipeline && config.public_pipeline_pricing.is_none() {
        bail!("funded pipeline not enabled by owner");
    }
    let funded = if matches!(
        request.purpose,
        4 | dainet_protocol::validation::BROKER_PURPOSE | dainet_protocol::pipeline::BROKER_PURPOSE
    ) {
        if !config.sharing {
            bail!("funded sharing not enabled by owner");
        }
        if request.purpose == dainet_protocol::validation::BROKER_PURPOSE
            && !config.registry.as_ref().is_some_and(|p| p.allow_validation)
        {
            bail!("funded validation not enabled by owner");
        }
        let trust = crate::runtime_registry::RegistryTrust::new(
            Path::new(crate::runtime_registry::STATE_DIRECTORY),
            crate::runtime_registry::RegistryPin::from_config(config)?,
        )?;
        let parsed = trust.funded_request(&request)?;
        Some((trust, parsed))
    } else {
        None
    };
    if request.version != 1
        || request.job_id.len() != 32
        || !request
            .job_id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || request
            .prompt
            .len()
            .saturating_add(request.assistant_prefix.len())
            > 4096
        || !(1..=32).contains(&request.max_tokens)
        || !(request.device.is_empty()
            || request.device == "cpu"
            || request
                .device
                .strip_prefix("cuda:")
                .is_some_and(|s| s.parse::<u32>().is_ok_and(|n| n <= 31)))
    {
        bail!("runtime_request_invalid");
    }
    if !config.resources.enabled {
        bail!("runtime_disabled");
    }
    if (request.purpose > 1 && funded.is_none())
        || (request.purpose == 1 && !config.registry.as_ref().is_some_and(|p| p.allow_validation))
        || (config.registry.is_none()
            && !config
                .gateway
                .as_ref()
                .is_some_and(|g| g.local_models.contains(&request.model_root)))
    {
        bail!("model_or_validation_not_authorized");
    }
    let hardware = dainet_resource_agent::detect()?;
    if config.resources.pause_on_battery && hardware.on_battery {
        bail!("paused_on_battery");
    }
    if config.resources.idle_only && !crate::runtime_hardware::idle().await? {
        bail!("paused_not_idle");
    }
    let mut gpu_lock = None;
    let mut gpu_uuid = None;
    let mut gpu_free = 0;
    let gpu_index = if let Some(index) = request.device.strip_prefix("cuda:") {
        if !config.resources.gpu_devices.contains(&request.device) {
            bail!("GPU not enabled by owner");
        }
        let index = index.parse::<u32>()?;
        let gpu = crate::runtime_hardware::gpu(index).await?;
        if config.resources.gpu_uuids.get(&request.device) != Some(&gpu.uuid) {
            bail!("GPU identity changed or has not been explicitly allocated");
        }
        gpu_uuid = Some(gpu.uuid);
        gpu_free = gpu.free;
        let path = Path::new("/run/dainet-runtime").join(format!("gpu-{index}.lock"));
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(
                (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
            )
            .open(path)?;
        use std::os::unix::fs::MetadataExt;
        let meta = lock.metadata()?;
        if !meta.is_file()
            || meta.uid() != 0
            || meta.mode() & 0o777 != 0o600
            || meta.nlink() != 1
            || meta.len() != 0
        {
            bail!("unsafe GPU allocation lock");
        }
        rustix::fs::flock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive)
            .context("selected GPU is busy")?;
        gpu_lock = Some(lock);

        if config.resources.gpu_vram_bytes < gpu.total {
            bail!("reference GPU backend requires a full-device VRAM allowance; fractional hard limits are unsupported");
        }
        if gpu.free < 256 * 1048576 || gpu.temperature >= config.resources.max_gpu_temperature_c {
            bail!("GPU capacity or temperature policy");
        }
        Some(index)
    } else {
        None
    };
    let _gpu_lock = gpu_lock;
    let disk = rustix::fs::statvfs(&config.cache_dir)?;
    if u128::from(disk.f_bavail) * u128::from(disk.f_frsize)
        < u128::from(config.resources.minimum_disk_bytes) + 16 * 1024 * 1024
    {
        bail!("minimum free disk policy");
    }
    let directory = PathBuf::from(JOBS).join(&request.job_id);
    fs::create_dir(&directory)?;
    private(&directory, uid, gid, 0o500)?;
    let unit = format!("dainet-job-{}.service", request.job_id);
    let mut funded_generation = None;
    let result = async {
        let model = materialize(
            config,
            &request.model_root,
            &directory.join("model"),
            uid,
            gid,
            if request.stage_input.is_empty(){0}else{dainet_protocol::runtime::StageInput::parse(&request.stage_input)?.stage},
        )?;
        let mut governed = None;
        if let Some((trust, parsed)) = &funded {
            governed=Some(trust.funded_authority(parsed,tendermint::Time::from_unix_timestamp(now()?.try_into()?,0)?)?);
            if model.runtime != if funded_pipeline {"gpt2-pipeline-v1"} else {"smollm2-135m-instruct-v1"} { bail!("unsupported funded model adapter"); }
            funded_generation=Some(dainet_reference_execution::installed_runtime()?);
        } else if config.network_profile.as_ref().is_some_and(|p| p.reference_rules().is_ok_and(|rules| rules >= 5)) {
            let trust=crate::runtime_registry::RegistryTrust::new(Path::new(crate::runtime_registry::STATE_DIRECTORY),
                crate::runtime_registry::RegistryPin::from_config(config)?)?;
            let authority=trust.authority_for_model(Some(&request.model_root),tendermint::Time::from_unix_timestamp(now()?.try_into()?,0)?)?;
            let mut policy=authority.registry().context("governed registry unavailable")?.policy()?;
            policy.allow_validation=config.registry.as_ref().is_some_and(|p| p.allow_validation);
            governed=Some(policy);
        }
        let policy=governed.as_ref().or(config.registry.as_ref());
        if let Some((_, parsed))=&funded {
            parsed.validate_model(policy.context("funded registry missing")?, &model, now()?)?;
        } else if request.purpose==0 {if let Some(policy)=policy {dainet_registry::admitted_certificate(policy,&model,&request.certificate,now()?)?;}}
        if request.purpose==1 {if let Some(policy)=policy {
            if !policy.allow_validation {bail!("validation not enabled");}
            if !policy.proposers.contains(&format!("ed25519:{}",hex::encode(&model.proposer))) {bail!("model proposer not eligible");}
        }}
        let required=model.minimum_ram.max(if funded.is_some() && !funded_pipeline {2*1024*1024*1024}else{512*1024*1024});
        let trained_cuda=model.runtime=="smollm2-135m-instruct-cuda-v1";
        if model.runtime=="smollm2-135m-instruct-v1" && gpu_index.is_some() {bail!("CPU model requires CPU; activate the separate CUDA model for GPU use");}
        if trained_cuda && (gpu_index.is_none() || funded.is_some()) {bail!("CUDA model requires explicit local GPU allocation; paid CPU authority is inapplicable");}
        if trained_cuda && (config.resources.gpu_vram_bytes<model.minimum_vram || gpu_free<model.minimum_vram) {bail!("CUDA model VRAM requirement");}
        request.purpose=0;request.certificate.clear();request.mode.clear();request.providers.clear();request.max_budget=0;request.budget_parent.clear();
        request.memory_bytes = if request.memory_bytes == 0 {
            required
        } else {
            request.memory_bytes
        };
        if request.memory_bytes < required {
            bail!("model_memory_requirement");
        }
        config.resources.reserve(
            dainet_resource_agent::available_ram()?,
            0,
            0,
            request.memory_bytes,
            now()?,
        )?;
        if config.resources.cores as usize > hardware.logical_cpus {
            bail!("cpu_count_unavailable");
        }
        request.cores = config.resources.cores.min(8);
        request.timeout_seconds = config.resources.max_seconds;
        request.device = if gpu_index.is_some() {"cuda:0"}else{"cpu"}.into();
        let python = Path::new(if gpu_index.is_some() {"/opt/dainet/runtime/cuda-venv/bin/python3"} else {"/opt/dainet/runtime/venv/bin/python3"});
        if !python.is_file() {
            bail!("runtime_not_installed");
        }
        let mut command = Command::new("/usr/bin/systemd-run");
        command.args([
            "--quiet",
            "--pipe",
            "--wait",
            "--collect",
            "--service-type=exec",
            "--unit",
            &unit,
            "--uid=dainet-worker",
            "--gid=dainet-worker",
        ]);
        for property in [
            format!("MemoryMax={}", request.memory_bytes),
            format!("AllowedCPUs={}",dainet_resource_agent::cpu_ids()?.iter().take(request.cores as usize).map(ToString::to_string).collect::<Vec<_>>().join(" ")),
            "MemorySwapMax=0".into(),
            format!("CPUQuota={}%", config.resources.cpu_quota_percent()),
            "TasksMax=64".into(),
            format!("RuntimeMaxSec={}", request.timeout_seconds),
            "TimeoutStopSec=2".into(),
            "KillMode=control-group".into(),
            "BindsTo=dainet-runtime.service".into(),
            "NoNewPrivileges=yes".into(),
            format!("PrivateDevices={}",if gpu_index.is_some() {"no"}else{"yes"}),
            "PrivateTmp=yes".into(),
            "ProtectSystem=strict".into(),
            "ProtectHome=yes".into(),
            "ProtectKernelTunables=yes".into(),
            "ProtectKernelModules=yes".into(),
            "ProtectControlGroups=yes".into(),
            "RestrictAddressFamilies=AF_UNIX".into(),
            "CapabilityBoundingSet=".into(),
            "TemporaryFileSystem=/run".into(),
            format!("BindReadOnlyPaths={}:/run/dainet-job", directory.display()),
            "InaccessiblePaths=/var/lib/dainet /var/cache/dainet /etc/dainet".into(),
        ] {
            command.arg("--property").arg(property);
        }
        if let Some(index)=gpu_index {
            let current=crate::runtime_hardware::gpu(index).await?;
            if Some(current.uuid.as_str())!=gpu_uuid.as_deref() {bail!("GPU identity changed before worker launch");}
            command.arg("--property=DevicePolicy=closed");
            for device in [format!("/dev/nvidia{index}"),"/dev/nvidiactl".into(),"/dev/nvidia-uvm".into()] {command.arg("--property").arg(format!("DeviceAllow={device} rw"));}
            command.arg(format!("--setenv=CUDA_VISIBLE_DEVICES={}",gpu_uuid.as_deref().context("GPU identity missing")?));
        }
        command.args([
            "--setenv=HF_HUB_OFFLINE=1",
            "--setenv=TRANSFORMERS_OFFLINE=1",
            "--setenv=TOKENIZERS_PARALLELISM=false",
        ]);
        command
            .arg(python)
            .args(["-I", if trained_cuda {"/usr/lib/dainet/runtime/worker_cuda.py"} else {"/usr/lib/dainet/runtime/worker.py"}]);
        if let Some((trust, parsed))=&funded {
            // Recheck freshness/certificate immediately before the irreversible
            // one-shot admission. Spawn/setup failure does not undo the tombstone.
            parsed.validate_model(policy.context("funded registry missing")?, &model, now()?)?;
            trust.admit_funded(parsed,tendermint::Time::from_unix_timestamp(now()?.try_into()?,0)?)?;
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let mut input = child.stdin.take().context("runtime stdin")?;
        write(&mut input, &request).await?;
        drop(input);
        let mut output = child.stdout.take().context("runtime stdout")?;
        tokio::time::timeout(
            Duration::from_secs(request.timeout_seconds as u64 + 3),
            async {
                let mut policy_tick=tokio::time::interval(Duration::from_secs(1));
            let mut count = 0;
                let mut bytes = 0;
                let completion=loop {
                    let event:Event={
                        let frame=read(&mut output);tokio::pin!(frame);
                        loop {tokio::select! {
                            _=stream.read_u8()=>bail!("runtime_cancelled"),
                            value=&mut frame=>break value?,
                            _=policy_tick.tick()=> {
                                if dainet_resource_agent::available_ram()? < config.resources.reserve_ram_bytes {
                                    bail!("host_ram_reserve_reached");
                                }
                                if let Some(index)=gpu_index {let current=crate::runtime_hardware::gpu(index).await?;if current.temperature>=config.resources.max_gpu_temperature_c || Some(current.uuid.as_str())!=gpu_uuid.as_deref() {bail!("GPU identity or temperature policy");}}
                                if config.resources.idle_only && !crate::runtime_hardware::idle().await? {bail!("paused_not_idle");}
                                let latest=Config::load(Path::new("/etc/dainet/config.toml"))?;
                                if (funded_pipeline && latest.public_pipeline_pricing!=config.public_pipeline_pricing) || (funded.is_some() && (!latest.sharing || latest.network_profile!=config.network_profile || latest.trusted_profile_fingerprint!=config.trusted_profile_fingerprint || latest.mode!=config.mode)) || latest.resources!=config.resources || latest.registry!=config.registry || !config.resources.permits_time(now()?)? || config.resources.pause_on_battery && dainet_resource_agent::detect()?.on_battery || (latest.registry.is_none() && !latest.gateway.as_ref().is_some_and(|g|g.local_models.contains(&request.model_root))) {bail!("resource_policy_changed_or_paused");}
                            }
                        }}
                    };
                    bytes += event.encode_to_vec().len();
                    if bytes > config.resources.max_output_bytes as usize || event.version != 1 {
                        bail!("runtime_output_limit");
                    }
                    if event.kind == 1 {
                        count += 1;
                        if count > request.max_tokens
                            || event.generated_tokens != count
                            || event.job_id != request.job_id
                        {
                            bail!("runtime_output_sequence");
                        }
                    }
                    if !matches!(event.kind, 1..=3) {
                        bail!("runtime_event_invalid");
                    }
                    if event.kind==2 {
                        if event.generated_tokens!=count || event.job_id!=request.job_id {bail!("runtime_completion_invalid");}
                        if !child.wait().await?.success() {bail!("runtime_process_failed");}
                        break event;
                    }
                    if event.kind==3 {bail!("runtime_failed");}
                    write(stream,&event).await?;
                };
                Ok(completion)
            },
        )
        .await
        .context("runtime_deadline")?
    }
    .await;
    let _ = Command::new("/usr/bin/systemctl")
        .args(["stop", &unit])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
    fs::remove_dir_all(directory)?;
    let completion = result?;
    if let Some(generation) = funded_generation {
        if dainet_reference_execution::installed_runtime()? != generation {
            bail!("funded runtime generation changed during execution");
        }
    }
    write(stream, &completion).await
}
fn ensure_registry_control(request: &Request) -> Result<()> {
    let expected = Request {
        version: 1,
        purpose: request.purpose,
        certificate: request.certificate.clone(),
        ..Default::default()
    };
    if !matches!(request.purpose, 2 | 3 | 5) || request != &expected {
        bail!("invalid registry control request");
    }
    crate::runtime_registry::parse(&request.certificate)?;
    Ok(())
}

#[cfg(test)]
mod registry_control_tests {
    use super::*;
    #[test]
    fn proof_controls_cannot_carry_inference_or_override_request_version() {
        let request = Request {
            version: 1,
            purpose: 2,
            certificate: dainet_protocol::runtime::RegistryUpdate {
                profile_fingerprint: "42".repeat(32),
                checkpoint: vec![1],
                ..Default::default()
            }
            .encode_to_vec(),
            ..Default::default()
        };
        ensure_registry_control(&request).unwrap();
        for change in 0..5 {
            let mut invalid = request.clone();
            match change {
                0 => invalid.prompt = "execute instead".into(),
                1 => invalid.version = 2,
                2 => invalid.job_id = "42".repeat(16),
                3 => invalid.providers = vec!["untrusted".into()],
                _ => invalid.certificate.push(0),
            }
            assert!(ensure_registry_control(&invalid).is_err());
        }
    }
}
