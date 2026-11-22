use anyhow::{bail, Context, Result};
use std::{process::Stdio, time::Duration};
use tokio::process::Command;
pub struct Gpu {
    pub uuid: String,
    pub total: u64,
    pub free: u64,
    pub temperature: u32,
}
pub async fn gpu(index: u32) -> Result<Gpu> {
    if index > 31 {
        bail!("GPU index out of range");
    }
    let output = tokio::time::timeout(
        Duration::from_secs(2),
        Command::new("/usr/bin/nvidia-smi")
            .args([
                "--query-gpu=memory.total,memory.free,temperature.gpu,uuid",
                "--format=csv,noheader,nounits",
                "--id",
            ])
            .arg(index.to_string())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await??;
    if !output.status.success() || output.stdout.len() > 1024 {
        bail!("GPU telemetry unavailable");
    }
    let text = std::str::from_utf8(&output.stdout)?;
    let values: Vec<_> = text.trim().split(',').map(str::trim).collect();
    if values.len() != 4 || !dainet_resource_agent::valid_gpu_uuid(values[3]) {
        bail!("invalid GPU telemetry");
    }
    Ok(Gpu {
        uuid: values[3].to_string(),
        total: values[0]
            .parse::<u64>()?
            .checked_mul(1048576)
            .context("GPU memory overflow")?,
        free: values[1]
            .parse::<u64>()?
            .checked_mul(1048576)
            .context("GPU memory overflow")?,
        temperature: values[2].parse()?,
    })
}
pub async fn idle() -> Result<bool> {
    let output = tokio::time::timeout(
        Duration::from_secs(2),
        Command::new("/usr/bin/loginctl")
            .args(["list-sessions", "--no-legend", "--no-pager"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await??;
    if !output.status.success() || output.stdout.len() > 16384 {
        bail!("idle telemetry unavailable");
    }
    let text = std::str::from_utf8(&output.stdout)?;
    let sessions: Vec<_> = text.lines().collect();
    if sessions.len() > 64 {
        bail!("too many login sessions");
    }
    if sessions.is_empty() {
        return Ok(true);
    }
    let mut command = Command::new("/usr/bin/loginctl");
    command.arg("show-session");
    for line in &sessions {
        let session = line
            .split_whitespace()
            .next()
            .context("invalid login session")?;
        if session.len() > 32 || !session.bytes().all(|b| b.is_ascii_alphanumeric()) {
            bail!("invalid login session ID");
        }
        command.arg(session);
    }
    let status = tokio::time::timeout(
        Duration::from_secs(2),
        command
            .args(["--property=IdleHint", "--value"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await??;
    if !status.status.success() || status.stdout.len() > 1024 {
        bail!("idle telemetry unavailable");
    }
    let hints: Vec<_> = std::str::from_utf8(&status.stdout)?
        .lines()
        .filter(|line| !line.is_empty())
        .collect();
    if hints.len() != sessions.len() || hints.iter().any(|value| *value != "yes") {
        return Ok(false);
    }
    Ok(true)
}
