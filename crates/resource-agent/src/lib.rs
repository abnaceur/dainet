pub mod inventory;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub enabled: bool,
    pub cpu_percent: u32,
    pub cores: u32,
    pub ram_bytes: u64,
    pub reserve_ram_bytes: u64,
    pub max_jobs: u32,
    pub max_seconds: u32,
    pub max_output_bytes: u32,
    pub minimum_disk_bytes: u64,
    pub ingress_bytes_per_second: u64,
    pub egress_bytes_per_second: u64,
    pub idle_only: bool,
    pub pause_on_battery: bool,
    pub max_gpu_temperature_c: u32,
    pub gpu_devices: Vec<String>,
    pub gpu_vram_bytes: u64,
    /// Stable identities for explicitly allocated CUDA devices.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub gpu_uuids: std::collections::BTreeMap<String, String>,
    pub schedule_utc: Vec<String>,
    pub runtimes: Vec<String>,
}
pub fn valid_gpu_uuid(value: &str) -> bool {
    value.strip_prefix("GPU-").is_some_and(|uuid| {
        uuid.len() == 36
            && uuid.bytes().enumerate().all(|(i, b)| {
                if [8, 13, 18, 23].contains(&i) {
                    b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            })
    })
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            enabled: false,
            cpu_percent: 100,
            cores: 1,
            ram_bytes: 1073741824,
            reserve_ram_bytes: 268435456,
            max_jobs: 1,
            max_seconds: 60,
            max_output_bytes: 65536,
            minimum_disk_bytes: 104857600,
            ingress_bytes_per_second: 1048576,
            egress_bytes_per_second: 1048576,
            idle_only: false,
            pause_on_battery: true,
            max_gpu_temperature_c: 80,
            gpu_devices: vec![],
            gpu_vram_bytes: 0,
            gpu_uuids: Default::default(),
            schedule_utc: vec!["00:00-24:00".into()],
            runtimes: vec!["gpt2-reference-v1".into()],
        }
    }
}
impl Policy {
    pub fn validate(&self) -> Result<()> {
        if self.cpu_percent == 0
            || self.cpu_percent > 100
            || self.cores == 0
            || self.cores > 256
            || self.ram_bytes < 64 * 1024 * 1024
            || self.ram_bytes > i64::MAX as u64
            || self.reserve_ram_bytes > i64::MAX as u64
            || self.max_jobs == 0
            || self.max_jobs > 8
            || self.max_seconds == 0
            || self.max_seconds > 600
            || self.max_output_bytes == 0
            || self.max_output_bytes > 65536
        {
            bail!("invalid resource limits");
        }
        if self.ingress_bytes_per_second == 0
            || self.egress_bytes_per_second == 0
            || self.ingress_bytes_per_second > 1024 * 1024 * 1024
            || self.egress_bytes_per_second > 1024 * 1024 * 1024
            || self.max_gpu_temperature_c < 30
            || self.max_gpu_temperature_c > 95
            || self.gpu_devices.len() > 8
            || self.gpu_devices.iter().any(|d| {
                d.len() > 80
                    || !d
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_:".contains(&b))
            })
        {
            bail!("invalid device or bandwidth policy");
        }
        if self.gpu_uuids.len() > 8
            || self
                .gpu_uuids
                .iter()
                .any(|(device, uuid)| !self.gpu_devices.contains(device) || !valid_gpu_uuid(uuid))
        {
            bail!("invalid GPU identity allocation");
        }
        if self.runtimes != ["gpt2-reference-v1"]
            || self.schedule_utc.is_empty()
            || self.schedule_utc.len() > 16
        {
            bail!("unsupported runtime or schedule");
        }
        for interval in &self.schedule_utc {
            let (start, end) = interval.split_once('-').context("invalid UTC schedule")?;
            if minute(start, false)? >= minute(end, true)? {
                bail!("invalid UTC interval");
            }
        }
        Ok(())
    }
    pub fn cpu_quota_percent(&self) -> u32 {
        self.cpu_percent * self.cores
    }
    pub fn permits_time(&self, unix_seconds: u64) -> Result<bool> {
        let current = ((unix_seconds % 86400) / 60) as u32;
        for interval in &self.schedule_utc {
            let (start, end) = interval.split_once('-').context("invalid schedule")?;
            if current >= minute(start, false)? && current < minute(end, true)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
    pub fn reserve(
        &self,
        available_ram: u64,
        allocated_ram: u64,
        jobs: u32,
        required_ram: u64,
        now: u64,
    ) -> Result<()> {
        self.validate()?;
        if !self.enabled
            || !self.permits_time(now)?
            || jobs >= self.max_jobs
            || required_ram > self.ram_bytes
            || required_ram == 0
            || allocated_ram
                .checked_add(required_ram)
                .is_none_or(|n| n > self.ram_bytes)
            || available_ram.saturating_sub(self.reserve_ram_bytes) < required_ram
        {
            bail!("resource policy rejects reservation");
        }
        Ok(())
    }
}
fn minute(text: &str, allow_end: bool) -> Result<u32> {
    if text.len() != 5 || text.as_bytes()[2] != b':' {
        bail!("UTC time must be HH:MM");
    }
    let hour: u32 = text[..2].parse()?;
    let min: u32 = text[3..].parse()?;
    if min > 59 || hour > 23 && !(allow_end && hour == 24 && min == 0) {
        bail!("invalid UTC time");
    }
    Ok(hour * 60 + min)
}
#[derive(Debug, Serialize)]
pub struct Hardware {
    pub logical_cpus: usize,
    pub available_ram_bytes: u64,
    pub nvidia_observed: bool,
    pub amd_observed: bool,
    pub on_battery: bool,
}
pub fn available_ram() -> Result<u64> {
    let text = fs::read_to_string("/proc/meminfo")?;
    text.lines()
        .find_map(|line| line.strip_prefix("MemAvailable:"))
        .context("MemAvailable unavailable")?
        .split_whitespace()
        .next()
        .context("missing memory value")?
        .parse::<u64>()?
        .checked_mul(1024)
        .context("memory overflow")
}
pub fn detect() -> Result<Hardware> {
    let available = available_ram()?;
    let mut amd = false;
    let mut nvidia = Path::new("/proc/driver/nvidia/version").exists();
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.take(128) {
            let Ok(entry) = entry else { continue };
            if let Ok(vendor) = fs::read_to_string(entry.path().join("device/vendor")) {
                amd |= vendor.trim() == "0x1002";
                nvidia |= vendor.trim() == "0x10de";
            }
        }
    }
    let mut battery = false;
    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        for entry in entries.take(32) {
            let entry = entry?;
            if fs::read_to_string(entry.path().join("type"))
                .unwrap_or_default()
                .trim()
                == "Battery"
            {
                let status = fs::read_to_string(entry.path().join("status")).unwrap_or_default();
                battery |= !matches!(status.trim(), "Charging" | "Full" | "Not charging");
            }
        }
    }
    Ok(Hardware {
        logical_cpus: std::thread::available_parallelism()?.get(),
        available_ram_bytes: available,
        nvidia_observed: nvidia,
        amd_observed: amd,
        on_battery: battery,
    })
}
pub fn cpu_ids() -> Result<Vec<u32>> {
    let text = fs::read_to_string("/proc/self/status")?;
    let value = text
        .lines()
        .find_map(|line| line.strip_prefix("Cpus_allowed_list:"))
        .context("CPU affinity unavailable")?
        .trim();
    if value.len() > 4096 {
        bail!("CPU affinity list too large");
    }
    let mut cpus = Vec::new();
    for part in value.split(',') {
        let (first, last) = if let Some((a, b)) = part.split_once('-') {
            (a.parse::<u32>()?, b.parse::<u32>()?)
        } else {
            let n = part.parse::<u32>()?;
            (n, n)
        };
        if last < first || last - first > 4096 || cpus.len() + ((last - first) as usize) + 1 > 4096
        {
            bail!("CPU affinity bounds");
        }
        cpus.extend(first..=last);
    }
    Ok(cpus)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reservations_and_policy_bounds() {
        let mut p = Policy {
            enabled: true,
            ..Default::default()
        };
        p.reserve(2 << 30, 0, 0, 512 << 20, 0).unwrap();
        assert!(p.reserve(2 << 30, 0, 1, 512 << 20, 0).is_err());
        assert!(p.reserve(512 << 20, 0, 0, 512 << 20, 0).is_err());
        assert!(p.reserve(2 << 30, 800 << 20, 0, 512 << 20, 0).is_err());
        p.schedule_utc = vec!["01:00-02:00".into()];
        assert!(p.reserve(2 << 30, 0, 0, 512 << 20, 0).is_err());
        p.cpu_percent = 101;
        assert!(p.validate().is_err());
        p.cpu_percent = 50;
        p.cores = 2;
        assert_eq!(p.cpu_quota_percent(), 100);
        p.schedule_utc = vec!["24:01-25:00".into()];
        assert!(p.validate().is_err());
    }
}
