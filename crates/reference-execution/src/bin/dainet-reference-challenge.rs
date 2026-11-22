//! Build a signed governed review-challenge transaction from a finalized snapshot.
//!
//! The caller must source the account, assignment and reservation objects from the
//! same authenticated finalized reference state. This builder never establishes
//! finality on its own.
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use dainet_public_application::Transaction as ApplicationTransaction;
use dainet_settlement::{
    reference_funding::{
        control_signing_bytes, operation, Assignment, Control, Operation, Reservation,
        SignedControl,
    },
    wire::AccountState,
};
use prost::Message;
use std::{env, fs, io::Write, os::unix::fs::OpenOptionsExt, path::Path};

fn canonical<M: Message + Default>(path: &str, label: &str) -> Result<M> {
    let bytes = fs::read(path)?;
    ensure!(!bytes.is_empty() && bytes.len() <= 262_144, "{label} size");
    let value = M::decode(bytes.as_slice()).with_context(|| format!("invalid {label}"))?;
    ensure!(value.encode_to_vec() == bytes, "noncanonical {label}");
    Ok(value)
}

fn commitment(value: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(value).context("invalid challenge hex")?;
    let value: [u8; 32] = bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("challenge must be 32 bytes"))?;
    ensure!(
        value.iter().any(|byte| *byte != 0),
        "zero challenge commitment"
    );
    Ok(value)
}

fn main() -> Result<()> {
    let mut args: Vec<String> = env::args().collect();
    let rules: u32 = if args.get(1).is_some_and(|arg| arg == "--rules") {
        let value = args.get(2).context("--rules requires a version")?.parse()?;
        args.drain(1..3);
        value
    } else {
        3
    };
    ensure!(matches!(rules, 3..=8), "unsupported funded rules");
    ensure!(
        args.len() == 8,
        "usage: dainet-reference-challenge [--rules VERSION] <identity.key> <assignment.pb> <reservation.pb> <account.pb> <state-height> <challenge-hex32> <output.tx>"
    );
    let signer = Identity::load(Path::new(&args[1]))?;
    let assignment: Assignment = canonical(&args[2], "assignment")?;
    let reservation: Reservation = canonical(&args[3], "reservation")?;
    let account: AccountState = canonical(&args[4], "account")?;
    let height: u64 = args[5].parse().context("invalid state height")?;
    let challenge = commitment(&args[6])?;

    assignment.validate()?;
    let funding = reservation
        .funding
        .as_ref()
        .context("missing funded reservation")?;
    let key = signer.public_key();
    ensure!(
        funding.version == if rules >= 7 { 3 } else { 2 }
            && funding.assignment == assignment.id()?
            && account.key == key
            && reservation.remaining > 0
            && reservation.review.is_some()
            && reservation.challenge.is_empty()
            && reservation.settle_at > height
            && reservation.result_conflict.is_empty()
            && (key.as_slice() == funding.payer
                || key.as_slice() == funding.provider
                || assignment.reviewers.contains(&key.to_vec())),
        "snapshot does not authorize review challenge"
    );
    let sequence = account
        .sequence
        .checked_add(1)
        .context("challenge sequence exhausted")?;
    let command = Control {
        genesis: funding.reservation_genesis.clone(),
        issuer: key.to_vec(),
        sequence,
        intent: funding.intent.clone(),
        action: 4,
        work_id: Vec::new(),
        nonce: Vec::new(),
        result: challenge.to_vec(),
    };
    let signed = SignedControl {
        command: Some(command.clone()),
        signature: signer.sign(&control_signing_bytes(&command)).to_vec(),
    };
    let tx = ApplicationTransaction {
        kind: 2,
        payload: Operation {
            action: Some(operation::Action::Control(signed)),
        }
        .encode_to_vec(),
    }
    .encode_to_vec();
    ensure!(
        tx.len() <= dainet_public_application::MAX_TRANSACTION_BYTES,
        "challenge transaction exceeds application bound"
    );
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&args[7])?;
    output.write_all(&tx)?;
    output.sync_all()?;
    Ok(())
}
