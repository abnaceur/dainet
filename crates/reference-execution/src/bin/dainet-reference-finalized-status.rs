//! Read authenticated rules-v3 settlement state through the durable light client.
//! Raw CometBFT RPC is never accepted as spendable/final state by this tool.
use anyhow::{ensure, Context, Result};
use dainet_finality_verifier::{
    journal::DurableVerifier,
    reference::{ReferenceProofs, ReferenceQuery},
    Checkpoint, TrustPolicy,
};
use std::{env, fs, path::Path, str::FromStr, time::Duration};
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
        args.len() == 16,
        "usage: dainet-reference-finalized-status <trust.sqlite> <chain-id> <pin-height> <pin-hash> <initial-lightblock.json> <trust-seconds> <drift-seconds> <application-genesis-hex32> <payer-hex32> <intent-hex32> <policy-hex32> <account-proof> <reservation-proof> <assignment-proof> <policy-proof>"
    );
    let checkpoint = Checkpoint {
        chain_id: args[2].parse()?,
        height: args[3].parse()?,
        block_hash: Hash::from_str(&args[4])?,
    };
    let initial = fs::read(&args[5])?;
    let policy = TrustPolicy {
        trusting_period: Duration::from_secs(args[6].parse()?),
        clock_drift: Duration::from_secs(args[7].parse()?),
    };
    let query = ReferenceQuery {
        application_genesis: hex32(&args[8], "application genesis")?,
        payer: hex32(&args[9], "payer")?,
        intent: hex32(&args[10], "intent")?,
        policy: hex32(&args[11], "policy")?,
        maximum_header_age_seconds: 30,
    };
    let account = fs::read(&args[12])?;
    let reservation = fs::read(&args[13])?;
    let assignment = fs::read(&args[14])?;
    let work_policy = fs::read(&args[15])?;
    let mut verifier = DurableVerifier::open(
        Path::new(&args[1]),
        &checkpoint,
        &initial,
        policy,
        now()?,
    )?;
    let snapshot = verifier.reference_snapshot_for_rules(
        3,
        &query,
        ReferenceProofs {
            account: &account,
            reservation: &reservation,
            assignment: &assignment,
            policy: &work_policy,
        },
        now()?,
    )?;
    let state = snapshot.reservation();
    let phase = if state.remaining == 0 {
        "settled"
    } else if !state.adjudication_conflict.is_empty() || state.conflicting_review.is_some() {
        "conflict"
    } else if state.adjudication.is_some() {
        "adjudication_pending_settlement"
    } else if !state.challenge.is_empty() {
        "challenged"
    } else if state.review.is_some() {
        "review_pending_settlement"
    } else if !state.result_conflict.is_empty() {
        "provider_result_conflict"
    } else if !state.result.is_empty() {
        "awaiting_review"
    } else if !state.starts.is_empty() {
        "started"
    } else if state.cancelled {
        "cancelled"
    } else {
        "funded"
    };
    println!(
        "{{\"state\":\"finalized\",\"phase\":\"{phase}\",\"height\":{},\"available\":{},\"sequence\":{},\"reserved\":{},\"settle_at\":{},\"policy_enabled\":{}}}",
        snapshot.finalized().state_height,
        snapshot.account().available,
        snapshot.account().sequence,
        state.remaining,
        state.settle_at,
        snapshot.policy_enabled()
    );
    Ok(())
}
