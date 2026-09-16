//! Verify one adjacent consensus header through two witness inputs, then expose
//! a rules-v3 governed settlement snapshot proved against the finalized app root.
//!
//! The initial checkpoint and both light-block files are external trust inputs.
//! This tool never learns trust roots from a bootstrap/RPC response.
use anyhow::{ensure, Context, Result};
use dainet_finality_verifier::{
    decode_light_block_json,
    journal::DurableVerifier,
    reference::{ReferenceProofs, ReferenceQuery},
    Checkpoint, TrustPolicy,
};
use std::{
    env, fs,
    io::Write,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    time::Duration,
};
use tendermint::{Hash, Time};

const MAX_PROOF: u64 = 1_048_576;
const MAX_SNAPSHOT: usize = 16_384;

fn hex32(value: &str, label: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(value).with_context(|| format!("invalid {label} hex"))?;
    bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("invalid {label} length"))
}

fn read_bound(path: &str, maximum: u64, label: &str) -> Result<Vec<u8>> {
    let metadata = fs::metadata(path)?;
    ensure!(
        metadata.is_file() && metadata.len() > 0 && metadata.len() <= maximum,
        "invalid {label} size"
    );
    Ok(fs::read(path)?)
}

fn now() -> Result<(Time, u64)> {
    let value = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    Ok((
        Time::from_unix_timestamp(value.as_secs().try_into()?, value.subsec_nanos())?,
        value.as_secs(),
    ))
}

fn persist(path: &Path, bytes: &[u8]) -> Result<()> {
    ensure!(
        path.is_absolute() && bytes.len() <= MAX_SNAPSHOT,
        "invalid finalized snapshot destination"
    );
    let parent = path.parent().context("snapshot parent missing")?;
    let uid = rustix::process::getuid().as_raw();
    let parent_meta = fs::symlink_metadata(parent)?;
    ensure!(
        parent_meta.is_dir() && parent_meta.uid() == uid && parent_meta.mode() & 0o077 == 0,
        "finalized snapshot parent must be owner-only"
    );
    if let Ok(meta) = fs::symlink_metadata(path) {
        ensure!(
            meta.is_file() && meta.uid() == uid && meta.mode() & 0o077 == 0,
            "unsafe existing finalized snapshot"
        );
    }
    let temporary = parent.join(format!(
        ".public-settlement-{}.tmp",
        std::process::id()
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    let result = (|| -> Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        fs::File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    ensure!(
        matches!(args.len(), 18 | 20 | 21),
        "usage: dainet-reference-finalized-state <trust.sqlite> <chain-id> <pin-height> <pin-hash-hex32> <initial-light-block.json> <primary-next-light-block.json> <witness-next-light-block.json> <trust-seconds> <application-genesis-hex32> <payer-hex32> <intent-hex32> <policy-hex32> <account.proof> <reservation.proof> <assignment.proof> <policy.proof> <max-header-age-seconds> [<profile-fingerprint-hex32> <output.json> | <account-hex32> <profile-fingerprint-hex32> <output.json>]"
    );
    let pin_height: u64 = args[3].parse().context("invalid checkpoint height")?;
    ensure!(pin_height > 0, "checkpoint height must be positive");
    let pin_hash = hex32(&args[4], "checkpoint hash")?;
    let chain_id = args[2].parse().context("invalid chain id")?;
    let checkpoint = Checkpoint {
        chain_id,
        height: pin_height,
        block_hash: Hash::Sha256(pin_hash),
    };
    let trust_seconds: u64 = args[8].parse().context("invalid trust seconds")?;
    ensure!(
        (30..=2_592_000).contains(&trust_seconds),
        "trust period outside bound"
    );
    let policy = TrustPolicy {
        trusting_period: Duration::from_secs(trust_seconds),
        clock_drift: Duration::from_secs(2),
    };
    let (current_time, observed_at_unix) = now()?;
    let initial = read_bound(
        &args[5],
        dainet_finality_verifier::MAX_LIGHT_BLOCK_BYTES as u64,
        "initial light block",
    )?;
    let primary = read_bound(
        &args[6],
        dainet_finality_verifier::MAX_LIGHT_BLOCK_BYTES as u64,
        "primary light block",
    )?;
    let witness = read_bound(
        &args[7],
        dainet_finality_verifier::MAX_LIGHT_BLOCK_BYTES as u64,
        "witness light block",
    )?;
    let mut verifier = DurableVerifier::open(
        Path::new(&args[1]),
        &checkpoint,
        &initial,
        policy,
        current_time,
    )?;
    let candidate = decode_light_block_json(&primary)?;
    let current = verifier.checkpoint();
    if candidate.height().value() == current.height + 1 {
        verifier.advance_with_witness(&primary, &witness, current_time)?;
    } else {
        ensure!(
            candidate.height().value() == current.height
                && candidate.signed_header.header.hash() == current.block_hash,
            "light block does not match or advance durable checkpoint"
        );
    }

    let application_genesis = hex32(&args[9], "application genesis")?;
    let payer = hex32(&args[10], "payer")?;
    let intent = hex32(&args[11], "intent")?;
    let policy_id = hex32(&args[12], "policy")?;
    let account_key = if args.len() == 21 {
        hex32(&args[18], "account")?
    } else {
        payer
    };
    let account = read_bound(&args[13], MAX_PROOF, "account proof")?;
    let reservation = read_bound(&args[14], MAX_PROOF, "reservation proof")?;
    let assignment = read_bound(&args[15], MAX_PROOF, "assignment proof")?;
    let policy_proof = read_bound(&args[16], MAX_PROOF, "policy proof")?;
    let maximum_header_age_seconds: u64 = args[17].parse().context("invalid maximum header age")?;
    let query = ReferenceQuery {
        application_genesis,
        payer,
        intent,
        policy: policy_id,
        maximum_header_age_seconds,
    };
    let snapshot = verifier.reference_account_snapshot_for_rules(
        3,
        &query,
        account_key,
        ReferenceProofs {
            account: &account,
            reservation: &reservation,
            assignment: &assignment,
            policy: &policy_proof,
        },
        current_time,
    )?;
    let finalized = snapshot.finalized();
    let account = snapshot.account();
    let reservation = snapshot.reservation();
    let (profile_fingerprint, output) = match args.len() {
        20 => {
            hex32(&args[18], "profile fingerprint")?;
            (Some(args[18].clone()), Some(args[19].as_str()))
        }
        21 => {
            hex32(&args[19], "profile fingerprint")?;
            (Some(args[19].clone()), Some(args[20].as_str()))
        }
        _ => (None, None),
    };
    let value = serde_json::json!({
        "schema_version": 1,
        "profile_fingerprint": profile_fingerprint,
        "application_genesis": hex::encode(application_genesis),
        "payer": hex::encode(payer),
        "account": hex::encode(account_key),
        "intent": hex::encode(intent),
        "policy": hex::encode(policy_id),
        "observed_at_unix": observed_at_unix,
        "maximum_header_age_seconds": maximum_header_age_seconds,
        "finalized_state_height": finalized.state_height,
        "proof_header_height": finalized.proof_header_height,
        "proof_header_hash": finalized.proof_header_hash.to_string(),
        "available": account.available,
        "sequence": account.sequence,
        "reservation_remaining": reservation.remaining,
        "cancelled": reservation.cancelled,
        "provider_result": hex::encode(&reservation.result),
        "result_conflict": hex::encode(&reservation.result_conflict),
        "review_committed": reservation.review.is_some(),
        "conflicting_review": reservation.conflicting_review.is_some(),
        "challenge": hex::encode(&reservation.challenge),
        "adjudication_committed": reservation.adjudication.is_some(),
        "adjudication_conflict": hex::encode(&reservation.adjudication_conflict),
        "settle_at": reservation.settle_at,
        "policy_enabled": snapshot.policy_enabled()
    });
    let bytes = serde_json::to_vec(&value)?;
    ensure!(bytes.len() <= MAX_SNAPSHOT, "finalized snapshot exceeds bound");
    if let Some(path) = output {
        persist(Path::new(path), &bytes)?;
    }
    println!("{}", String::from_utf8(bytes)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_commitments_are_strictly_parsed() {
        assert_eq!(hex32(&"11".repeat(32), "value").unwrap(), [0x11; 32]);
        assert!(hex32("11", "value").is_err());
        assert!(hex32(&"zz".repeat(32), "value").is_err());
    }
}
