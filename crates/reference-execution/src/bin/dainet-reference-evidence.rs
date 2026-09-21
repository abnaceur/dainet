//! Build the bounded provider evidence artifact distributed to funded reviewers
//! and, after a challenge, funded adjudicators. The output contains the private
//! prompt and must only be sent through the participant-authorized daemon path.
use anyhow::{ensure, Context, Result};
use dainet_finality_verifier::work::WorkPolicy;
use dainet_protocol::settlement::Artifact;
use dainet_reference_execution::build_provider_evidence;
use prost::Message;
use std::{
    env, fs,
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

fn usage() -> anyhow::Error {
    anyhow::anyhow!(
        "usage: dainet-reference-evidence <policy.pb> <prompt.txt> <max_tokens> \
<provider-events.pbld> <network-id> <profile-fingerprint-hex32> \
<payer-hex32> <intent-hex32> <output-artifact.pb>"
    )
}

fn read_bounded(path: &Path, maximum: usize, label: &str) -> Result<Vec<u8>> {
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
    Ok(bytes)
}

fn hex32(value: &str, label: &str) -> Result<Vec<u8>> {
    let bytes = hex::decode(value).with_context(|| format!("invalid {label} hex"))?;
    ensure!(bytes.len() == 32, "invalid {label} length");
    Ok(bytes)
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    ensure!(args.len() == 10, usage());
    let policy_bytes = read_bounded(Path::new(&args[1]), 4096, "policy")?;
    let policy = WorkPolicy::decode(policy_bytes.as_slice())?;
    ensure!(
        policy.encode_to_vec() == policy_bytes,
        "noncanonical policy"
    );
    let prompt = String::from_utf8(read_bounded(Path::new(&args[2]), 4096, "prompt")?)?;
    let maximum_output_tokens = args[3].parse().context("invalid max_tokens")?;
    let events = read_bounded(Path::new(&args[4]), 40_000, "provider events")?;
    let evidence = build_provider_evidence(&policy, prompt, maximum_output_tokens, events)?;
    let artifact = Artifact {
        version: 1,
        kind: 2,
        network_id: args[5].clone(),
        profile_fingerprint: args[6].clone(),
        intent: hex32(&args[8], "intent")?,
        payload: evidence.encode_to_vec(),
        payer: hex32(&args[7], "payer")?,
    };
    let bytes = artifact.encode_to_vec();
    dainet_protocol::settlement::validate(&bytes, 2, &args[5], &args[6])?;
    dainet_protocol::settlement::validate_payload(&artifact, &policy.provider)?;
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&args[9])?;
    output.write_all(&bytes)?;
    output.sync_all()?;
    Ok(())
}
