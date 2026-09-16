//! Deterministically validate and emit a pinned DAINet network profile.
use anyhow::{bail, ensure, Context, Result};
use dainet_api::public_profile::NetworkProfile;
use std::{
    env, fs,
    io::{Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
};

const MAX_INPUT: u64 = 32 * 1024;

fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(path)
        .with_context(|| format!("create {}", path.display()))?;
    output.write_all(bytes)?;
    output.sync_all()?;
    Ok(())
}

fn run() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    ensure!(
        args.len() == 2,
        "usage: dainet-profile-generate <profile-input.json> <existing-output-directory>"
    );
    let input_path = Path::new(&args[0]);
    let output_dir = Path::new(&args[1]);
    let metadata = fs::symlink_metadata(output_dir)?;
    if !metadata.is_dir() || metadata.permissions().mode() & 0o002 != 0 {
        bail!("output directory must exist and must not be world-writable");
    }
    let input = fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(input_path)?;
    ensure!(
        input.metadata()?.len() <= MAX_INPUT,
        "profile input too large"
    );
    let mut bytes = Vec::new();
    input.take(MAX_INPUT + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_INPUT, "profile input too large");
    let profile: NetworkProfile = serde_json::from_slice(&bytes)?;
    profile.validate()?;
    let fingerprint = profile.fingerprint()?;
    let mut canonical = serde_json::to_vec_pretty(&profile)?;
    canonical.push(b'\n');
    write_new(&output_dir.join("network-profile.json"), &canonical)?;
    write_new(
        &output_dir.join("network-profile.fingerprint"),
        format!("{fingerprint}  network-profile.json\n").as_bytes(),
    )?;
    fs::File::open(output_dir)?.sync_all()?;
    println!("{fingerprint}");
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("dainet-profile-generate: {error:#}");
        std::process::exit(1);
    }
}
