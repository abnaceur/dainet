//! Build a signed rules-v3 review challenge only from an authenticated finalized
//! snapshot. Submission and later adjudication remain separate operations.
use anyhow::{ensure, Context, Result};
use dainet_finality_verifier::{
    journal::DurableVerifier,
    reference::{ReferenceProofs, ReferenceQuery},
    Checkpoint, TrustPolicy,
};
use dainet_identity::Identity;
use dainet_public_application::{reference::proof, Transaction as ApplicationTransaction};
use dainet_settlement::reference_funding::{
    control_signing_bytes, operation, Control, Operation, SignedControl,
};
use prost::Message;
use std::{
    env, fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    str::FromStr,
    time::Duration,
};
use tendermint::{Hash, Time};

fn hex32(value: &str, label: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(value).with_context(|| format!("invalid {label} hex"))?;
    bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("invalid {label} length"))
}
fn now() -> Result<Time> {
    let value = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    Ok(Time::from_unix_timestamp(
        value.as_secs().try_into()?,
        value.subsec_nanos(),
    )?)
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    ensure!(
        args.len() == 20,
        "usage: dainet-reference-challenge <identity.key> <trust.sqlite> <chain-id> <pin-height> <pin-hash> <initial-lightblock.json> <trust-seconds> <drift-seconds> <application-genesis-hex32> <payer-hex32> <intent-hex32> <policy-hex32> <payer-account-proof> <reservation-proof> <assignment-proof> <policy-proof> <issuer-account-proof> <challenge-evidence> <output.pb>"
    );
    let signer = Identity::load(Path::new(&args[1]))?;
    let checkpoint = Checkpoint {
        chain_id: args[3].parse()?,
        height: args[4].parse()?,
        block_hash: Hash::from_str(&args[5])?,
    };
    let initial = fs::read(&args[6])?;
    let trust = TrustPolicy {
        trusting_period: Duration::from_secs(args[7].parse()?),
        clock_drift: Duration::from_secs(args[8].parse()?),
    };
    let query = ReferenceQuery {
        application_genesis: hex32(&args[9], "application genesis")?,
        payer: hex32(&args[10], "payer")?,
        intent: hex32(&args[11], "intent")?,
        policy: hex32(&args[12], "policy")?,
        maximum_header_age_seconds: 30,
    };
    let payer_account = fs::read(&args[13])?;
    let reservation = fs::read(&args[14])?;
    let assignment = fs::read(&args[15])?;
    let work_policy = fs::read(&args[16])?;
    let issuer_account = fs::read(&args[17])?;
    let evidence = fs::read(&args[18])?;
    ensure!(!evidence.is_empty() && evidence.len() <= 65_536, "challenge evidence bound");
    let mut verifier = DurableVerifier::open(
        Path::new(&args[2]),
        &checkpoint,
        &initial,
        trust,
        now()?,
    )?;
    let snapshot = verifier.reference_snapshot_for_rules(
        3,
        &query,
        ReferenceProofs {
            account: &payer_account,
            reservation: &reservation,
            assignment: &assignment,
            policy: &work_policy,
        },
        now()?,
    )?;
    let state = snapshot.reservation();
    let funding = state.funding.as_ref().context("missing funding")?;
    let issuer = signer.public_key();
    ensure!(
        state.remaining > 0
            && state.review.is_some()
            && state.challenge.is_empty()
            && state.settle_at > snapshot.finalized().state_height
            && (issuer.as_slice() == funding.payer
                || issuer.as_slice() == funding.provider
                || snapshot.assignment().reviewers.contains(&issuer.to_vec())),
        "issuer/finalized reservation cannot challenge review"
    );
    let account = proof::verify_account_for_rules(
        &issuer_account,
        &query.application_genesis,
        snapshot.finalized().state_height,
        &snapshot.finalized().root,
        &issuer,
        3,
    )?;
    let sequence = account.sequence.checked_add(1).context("issuer sequence exhausted")?;
    let challenge = blake3::derive_key("dainet/reference-review-challenge-evidence/v1", &evidence);
    let command = Control {
        genesis: funding.reservation_genesis.clone(),
        issuer: issuer.to_vec(),
        sequence,
        intent: query.intent.to_vec(),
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
        .open(&args[19])?;
    output.write_all(&transaction)?;
    output.sync_all()?;
    println!("{}", hex::encode(challenge));
    Ok(())
}
