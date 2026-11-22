use anyhow::{ensure, Context, Result};
use dainet_settlement::reference_funding::{
    aggregate_decision_fragments_for_rules, Assignment, DecisionCertificate, Reservation,
};
use prost::Message;
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

fn canonical<M: Message + Default>(path: &Path, maximum: usize, label: &str) -> Result<M> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)
        .with_context(|| format!("open {label}"))?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() <= maximum as u64,
        "invalid {label} file"
    );
    let mut bytes = Vec::new();
    Read::by_ref(&mut file)
        .take(maximum as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        !bytes.is_empty() && bytes.len() <= maximum,
        "invalid {label} size"
    );
    let value = M::decode(bytes.as_slice()).with_context(|| format!("invalid {label}"))?;
    ensure!(value.encode_to_vec() == bytes, "noncanonical {label}");
    Ok(value)
}

pub fn run(required_phase: Option<u32>, usage: &str) -> Result<()> {
    let mut args: Vec<String> = std::env::args().collect();
    let rules: u32 = if args.get(1).is_some_and(|arg| arg == "--rules") {
        let value = args.get(2).context("--rules requires a version")?.parse()?;
        args.drain(1..3);
        value
    } else {
        3
    };
    ensure!(matches!(rules, 3..=8), "unsupported funded rules");
    ensure!(args.len() >= 6, "{usage}");
    let assignment: Assignment = canonical(Path::new(&args[1]), 48_000, "assignment")?;
    let reservation: Reservation = canonical(Path::new(&args[2]), 131_072, "reservation")?;
    let height: u64 = args[3].parse().context("invalid state height")?;
    let fragments = args[5..]
        .iter()
        .map(|path| canonical(Path::new(path), 16_384, "decision fragment"))
        .collect::<Result<Vec<DecisionCertificate>>>()?;
    let phase = required_phase.unwrap_or(
        fragments
            .first()
            .and_then(|fragment| fragment.decision.as_ref())
            .context("no decision fragments")?
            .phase,
    );
    let certificate = aggregate_decision_fragments_for_rules(
        rules,
        &assignment,
        &reservation,
        phase,
        height,
        &fragments,
    )?;
    let bytes = certificate.encode_to_vec();
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&args[4])?;
    output.write_all(&bytes)?;
    output.sync_all()?;
    Ok(())
}
