//! Sign reviewer/adjudicator starts from authenticated rules-v3 state.
//! The nonce is deterministic for one finalized account/state/work tuple, making
//! retries idempotent without creating a second local sequence reservation.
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
        args.len() == 21,
        "usage: dainet-reference-role-start <review|adjudicate> <identity.key> <trust.sqlite> <chain-id> <pin-height> <pin-hash> <initial-lightblock.json> <trust-seconds> <drift-seconds> <application-genesis-hex32> <payer-hex32> <intent-hex32> <policy-hex32> <payer-account-proof> <reservation-proof> <assignment-proof> <policy-proof> <issuer-account-proof> <work-id-hex32> <output.pb>"
    );
    let role = match args[1].as_str() {
        "review" => 2,
        "adjudicate" => 3,
        _ => anyhow::bail!("role must be review or adjudicate"),
    };
    let signer = Identity::load(Path::new(&args[2]))?;
    let checkpoint = Checkpoint {
        chain_id: args[4].parse()?,
        height: args[5].parse()?,
        block_hash: Hash::from_str(&args[6])?,
    };
    let initial = fs::read(&args[7])?;
    let trust = TrustPolicy {
        trusting_period: Duration::from_secs(args[8].parse()?),
        clock_drift: Duration::from_secs(args[9].parse()?),
    };
    let query = ReferenceQuery {
        application_genesis: hex32(&args[10], "application genesis")?,
        payer: hex32(&args[11], "payer")?,
        intent: hex32(&args[12], "intent")?,
        policy: hex32(&args[13], "policy")?,
        maximum_header_age_seconds: 30,
    };
    let payer_account = fs::read(&args[14])?;
    let reservation = fs::read(&args[15])?;
    let assignment = fs::read(&args[16])?;
    let work_policy = fs::read(&args[17])?;
    let issuer_account = fs::read(&args[18])?;
    let work_id = hex32(&args[19], "work id")?;
    let mut verifier = DurableVerifier::open(
        Path::new(&args[3]),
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
    let committee = if role == 2 {
        &snapshot.assignment().reviewers
    } else {
        &snapshot.assignment().adjudicators
    };
    ensure!(
        committee.contains(&issuer.to_vec())
            && issuer.as_slice() != funding.payer
            && issuer.as_slice() != funding.provider,
        "signer is not an independent assigned role"
    );
    let line = funding
        .lines
        .iter()
        .find(|entry| {
            entry.role == role
                && entry.terms.as_ref().is_some_and(|terms| {
                    terms.payee == issuer && terms.work_id == work_id
                })
        })
        .and_then(|entry| entry.terms.as_ref())
        .context("work is not funded for signer/role")?;
    ensure!(
        line.maximum_units == 1
            && line.policy == snapshot.assignment().policy
            && line.job_commitment == funding.job
            && !state.starts.iter().any(|start| start.work_id == work_id),
        "role line/start mismatch"
    );
    if role == 2 {
        ensure!(
            !state.result.is_empty()
                && state.result_conflict.is_empty()
                && state.review.is_none()
                && snapshot.finalized().state_height < funding.review_deadline,
            "review start not currently allowed"
        );
    } else {
        ensure!(
            !state.challenge.is_empty()
                && state.adjudication.is_none()
                && state.adjudication_conflict.is_empty()
                && snapshot.finalized().state_height < funding.final_deadline,
            "adjudication start not currently allowed"
        );
    }
    let account = proof::verify_account_for_rules(
        &issuer_account,
        &query.application_genesis,
        snapshot.finalized().state_height,
        &snapshot.finalized().root,
        &issuer,
        3,
    )?;
    let sequence = account.sequence.checked_add(1).context("issuer sequence exhausted")?;
    let mut scope = Vec::with_capacity(32 * 5 + 8);
    scope.extend_from_slice(&query.application_genesis);
    scope.extend_from_slice(&issuer);
    scope.extend_from_slice(&work_id);
    scope.extend_from_slice(&snapshot.finalized().root);
    scope.extend_from_slice(&sequence.to_be_bytes());
    let nonce = blake3::derive_key("dainet/reference-funded-role-start-nonce/v1", &scope);
    let command = Control {
        genesis: funding.reservation_genesis.clone(),
        issuer: issuer.to_vec(),
        sequence,
        intent: query.intent.to_vec(),
        action: 1,
        work_id: work_id.to_vec(),
        nonce: nonce.to_vec(),
        result: Vec::new(),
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
        "role-start transaction exceeds application bound"
    );
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&args[20])?;
    output.write_all(&transaction)?;
    output.sync_all()?;
    println!("{}", hex::encode(nonce));
    Ok(())
}
