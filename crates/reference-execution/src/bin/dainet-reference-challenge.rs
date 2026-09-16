//! Build a signed rules-v3 review challenge control transaction.
//!
//! This is a transaction builder. The ordered state machine remains authoritative
//! for signer authorization, sequence, challenge window and reservation state.
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use dainet_public_application::Transaction as ApplicationTransaction;
use dainet_settlement::{
    reference_funding::{
        control_signing_bytes, operation, Control, Operation, Reservation, SignedControl,
    },
    wire::AccountState,
};
use prost::Message;
use std::{env, fs, io::Write, os::unix::fs::OpenOptionsExt, path::Path};

fn hex32(value: &str, label: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(value).with_context(|| format!("invalid {label} hex"))?;
    bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("invalid {label} length"))
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    ensure!(
        args.len() == 6,
        "usage: dainet-reference-challenge <identity.key> <account.pb> <reservation.pb> <challenge-hex32> <output.pb>"
    );
    let signer = Identity::load(Path::new(&args[1]))?;
    let account_bytes = fs::read(&args[2])?;
    let account = AccountState::decode(account_bytes.as_slice())?;
    ensure!(
        account.encode_to_vec() == account_bytes,
        "noncanonical account state"
    );
    let reservation_bytes = fs::read(&args[3])?;
    let reservation = Reservation::decode(reservation_bytes.as_slice())?;
    ensure!(
        reservation.encode_to_vec() == reservation_bytes,
        "noncanonical reservation"
    );
    let challenge = hex32(&args[4], "challenge")?;
    let funding = reservation
        .funding
        .as_ref()
        .context("missing funded reservation")?;
    let issuer = signer.public_key();
    ensure!(
        account.key == issuer
            && reservation.remaining > 0
            && reservation.review.is_some()
            && reservation.challenge.is_empty()
            && (issuer.as_slice() == funding.payer
                || issuer.as_slice() == funding.provider
                || reservation
                    .review
                    .as_ref()
                    .is_some_and(|certificate| certificate
                        .votes
                        .iter()
                        .any(|vote| vote.key == issuer))),
        "signer/account/reservation cannot challenge this review"
    );
    let command = Control {
        genesis: funding.reservation_genesis.clone(),
        issuer: issuer.to_vec(),
        sequence: account
            .sequence
            .checked_add(1)
            .context("challenge sequence exhausted")?,
        intent: funding.intent.clone(),
        action: 4,
        work_id: Vec::new(),
        nonce: Vec::new(),
        result: challenge.to_vec(),
    };
    let signed = SignedControl {
        signature: signer.sign(&control_signing_bytes(&command)).to_vec(),
        command: Some(command),
    };
    let transaction = ApplicationTransaction {
        kind: 2,
        payload: Operation {
            action: Some(operation::Action::Control(signed)),
        }
        .encode_to_vec(),
    }
    .encode_to_vec();
    ensure!(
        transaction.len() <= dainet_public_application::MAX_TRANSACTION_BYTES,
        "challenge transaction exceeds application bound"
    );
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&args[5])?;
    output.write_all(&transaction)?;
    output.sync_all()?;
    Ok(())
}
