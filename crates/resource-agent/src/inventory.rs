//! Read-only local hardware inspection. Never used to authorize GPU workloads.
use crate::{detect, Hardware};
use serde::Serialize;
use std::{collections::BTreeSet, process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command};

const MAX_OUTPUT: u64 = 16 * 1024;
const MAX_DEVICES: usize = 32;
const QUERY_TIMEOUT: Duration = Duration::from_millis(1250);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeStatus {
    Available,
    NotDetected,
    ToolUnavailable,
    QueryFailed,
    InvalidResponse,
    OutputLimit,
    TimedOut,
    Unsupported,
}

#[derive(Debug, Serialize)]
pub struct GpuDevice {
    pub index: u32,
    pub uuid: String,
    pub name: String,
    pub total_vram_bytes: u64,
    pub free_vram_bytes: u64,
    pub driver_version: String,
}

#[derive(Debug, Serialize)]
pub struct Inventory {
    pub version: u32,
    #[serde(flatten)]
    pub hardware: Hardware,
    pub nvidia_status: ProbeStatus,
    pub amd_status: ProbeStatus,
    pub nvidia_devices: Vec<GpuDevice>,
    /// Inspection alone never establishes runtime compatibility or isolation.
    pub gpu_allocation_available: bool,
}

/// Queries one fixed local tool with bounded time and output. GPU absence,
/// missing tools and invalid responses do not prevent CPU resource inspection.
pub async fn inspect() -> anyhow::Result<Inventory> {
    let hardware = detect()?;
    let (nvidia_status, nvidia_devices) = if hardware.nvidia_observed {
        let mut command = Command::new("/usr/bin/nvidia-smi");
        command.args([
            "--query-gpu=index,uuid,name,memory.total,memory.free,driver_version",
            "--format=csv,noheader,nounits",
        ]);
        probe(command, QUERY_TIMEOUT).await
    } else {
        (ProbeStatus::NotDetected, Vec::new())
    };
    let amd_status = if hardware.amd_observed {
        ProbeStatus::Unsupported
    } else {
        ProbeStatus::NotDetected
    };
    Ok(Inventory {
        version: 1,
        hardware,
        nvidia_status,
        amd_status,
        gpu_allocation_available: nvidia_devices
            .iter()
            .any(|d| d.total_vram_bytes >= 2 * 1024 * 1024 * 1024),
        nvidia_devices,
    })
}

async fn probe(mut command: Command, timeout: Duration) -> (ProbeStatus, Vec<GpuDevice>) {
    command
        .env_clear()
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let result = tokio::time::timeout(timeout, async move {
        let mut child = command.spawn().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                ProbeStatus::ToolUnavailable
            } else {
                ProbeStatus::QueryFailed
            }
        })?;
        let mut bytes = Vec::new();
        child
            .stdout
            .take()
            .ok_or(ProbeStatus::QueryFailed)?
            .take(MAX_OUTPUT + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| ProbeStatus::QueryFailed)?;
        if bytes.len() as u64 > MAX_OUTPUT {
            return Err(ProbeStatus::OutputLimit);
        }
        if !child
            .wait()
            .await
            .map_err(|_| ProbeStatus::QueryFailed)?
            .success()
        {
            return Err(ProbeStatus::QueryFailed);
        }
        parse_devices(&bytes).ok_or(ProbeStatus::InvalidResponse)
    })
    .await;
    match result {
        Ok(Ok(devices)) => (ProbeStatus::Available, devices),
        Ok(Err(status)) => (status, Vec::new()),
        Err(_) => (ProbeStatus::TimedOut, Vec::new()),
    }
}

fn parse_devices(bytes: &[u8]) -> Option<Vec<GpuDevice>> {
    if bytes.len() as u64 > MAX_OUTPUT {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?.trim();
    if text.is_empty() {
        return None;
    }
    let mut devices = Vec::new();
    let mut indexes = BTreeSet::new();
    let mut uuids = BTreeSet::new();
    for line in text.lines() {
        if devices.len() >= MAX_DEVICES {
            return None;
        }
        let fields: Vec<_> = line.split(',').map(str::trim).collect();
        if fields.len() != 6 {
            return None;
        }
        let index = fields[0].parse::<u32>().ok()?;
        let uuid = fields[1].strip_prefix("GPU-")?;
        if index >= MAX_DEVICES as u32
            || !indexes.insert(index)
            || uuid.len() != 36
            || !uuid.bytes().enumerate().all(|(i, byte)| {
                if [8, 13, 18, 23].contains(&i) {
                    byte == b'-'
                } else {
                    byte.is_ascii_hexdigit()
                }
            })
            || !uuids.insert(uuid.to_ascii_lowercase())
            || fields[2].is_empty()
            || fields[2].len() > 160
            || !fields[2].bytes().all(|byte| (32..=126).contains(&byte))
            || fields[5].is_empty()
            || fields[5].len() > 32
            || !fields[5]
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b".-_".contains(&byte))
        {
            return None;
        }
        let total = fields[3].parse::<u64>().ok()?.checked_mul(1024 * 1024)?;
        let free = fields[4].parse::<u64>().ok()?.checked_mul(1024 * 1024)?;
        if total == 0 || free > total {
            return None;
        }
        devices.push(GpuDevice {
            index,
            uuid: format!("GPU-{}", uuid.to_ascii_lowercase()),
            name: fields[2].to_string(),
            total_vram_bytes: total,
            free_vram_bytes: free,
            driver_version: fields[5].to_string(),
        });
    }
    devices.sort_by_key(|device| device.index);
    Some(devices)
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROW: &str =
        "0, GPU-00000000-1111-2222-3333-444444444444, NVIDIA test device, 4096, 3655, 595.84";

    #[test]
    fn inventory_rejects_ambiguous_or_unbounded_device_claims() {
        let devices = parse_devices(ROW.as_bytes()).unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].total_vram_bytes, 4096 * 1024 * 1024);
        assert_eq!(devices[0].free_vram_bytes, 3655 * 1024 * 1024);
        for invalid in [
            String::new(),
            format!("{ROW}\n{ROW}"),
            ROW.replace("4096", "0"),
            ROW.replace("3655", "4097"),
            ROW.replace("4096", "18446744073709551615"),
            ROW.replace("GPU-00000000", "MIG-00000000"),
            ROW.replace("GPU-00000000", "GPU-xyz688cf"),
            ROW.replace("NVIDIA test device", "NVIDIA\u{001b}test device"),
            ROW.replace("595.84", "not,one,field"),
            ROW.replace("0, GPU-", "32, GPU-"),
            "x".repeat(MAX_OUTPUT as usize + 1),
        ] {
            assert!(parse_devices(invalid.as_bytes()).is_none());
        }
        assert!(parse_devices(&[0xff]).is_none());
    }

    #[tokio::test]
    async fn inventory_query_bounds_real_processes_and_missing_tool() {
        // Fixed local test commands exercise actual subprocess limits; none of
        // these paths or arguments is exposed by the production inventory API.
        let mut okay = Command::new("/bin/sh");
        okay.args([
            "-c",
            "printf '%s' '0, GPU-00000000-1111-2222-3333-444444444444, test, 4096, 3000, 595.84'",
        ]);
        assert_eq!(probe(okay, QUERY_TIMEOUT).await.0, ProbeStatus::Available);
        let mut failed = Command::new("/bin/sh");
        failed.args(["-c", "exit 2"]);
        assert_eq!(
            probe(failed, QUERY_TIMEOUT).await.0,
            ProbeStatus::QueryFailed
        );
        let mut invalid = Command::new("/bin/sh");
        invalid.args(["-c", "printf invalid"]);
        assert_eq!(
            probe(invalid, QUERY_TIMEOUT).await.0,
            ProbeStatus::InvalidResponse
        );
        let mut too_large = Command::new("/bin/sh");
        too_large.args(["-c", "exec head -c 16385 /dev/zero"]);
        assert_eq!(
            probe(too_large, QUERY_TIMEOUT).await.0,
            ProbeStatus::OutputLimit
        );
        let mut slow = Command::new("/bin/sh");
        slow.args(["-c", "exec sleep 5"]);
        let start = std::time::Instant::now();
        assert_eq!(
            probe(slow, Duration::from_millis(50)).await.0,
            ProbeStatus::TimedOut
        );
        assert!(start.elapsed() < Duration::from_secs(2));
        assert_eq!(
            probe(
                Command::new("/dainet-missing-inventory-test-tool"),
                QUERY_TIMEOUT
            )
            .await
            .0,
            ProbeStatus::ToolUnavailable
        );
    }
}
