//! Two-phase controlled-engine client; no public trust/profile or reward service.
//! Keeps its non-serializable ticket alive while the parent submits the start.
use anyhow::{ensure, Context, Result};
use base64::Engine;
use dainet_finality_verifier::{
    decode_light_block_json,
    journal::DurableVerifier,
    work::{ReferenceJob, StartSigningProofs, WorkOffer, WorkPolicy},
    Checkpoint, TrustPolicy,
};
use prost::Message;
use serde::Deserialize;
use std::{
    io::{Read, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
    time::Duration,
};
use tendermint::Time;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    policy: String,
    prompt: String,
    intent: String,
    payer: String,
    started_unix_nanos: u64,
    finished_unix_nanos: u64,
    blocks: Vec<serde_json::Value>,
    witness_blocks: Vec<serde_json::Value>,
    inclusion: String,
    start: Option<String>,
    signing: Option<SigningEvidence>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SigningEvidence {
    genesis: String,
    account: String,
}
fn read(path: &Path) -> Result<Fixture> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 4 * 1024 * 1024, "fixture bound");
    let f: Fixture = serde_json::from_slice(&bytes)?;
    ensure!(
        (2..=16).contains(&f.blocks.len()) && f.blocks.len() == f.witness_blocks.len(),
        "header bounds"
    );
    Ok(f)
}
fn time(n: u64) -> Result<Time> {
    Ok(Time::from_unix_timestamp(
        (n / 1_000_000_000).try_into()?,
        (n % 1_000_000_000).try_into()?,
    )?)
}
fn now() -> Result<Time> {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    Ok(Time::from_unix_timestamp(
        n.as_secs().try_into()?,
        n.subsec_nanos(),
    )?)
}
fn key(s: &str) -> Result<[u8; 32]> {
    hex::decode(s)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("key length"))
}
fn advance(v: &mut DurableVerifier, f: &Fixture, at: Time) -> Result<()> {
    ensure!(time(f.finished_unix_nanos)? <= at, "future fixture");
    let first = decode_light_block_json(&serde_json::to_vec(&f.blocks[0])?)?;
    ensure!(
        first.signed_header.header.hash() == v.checkpoint().block_hash,
        "fixture does not continue durable head"
    );
    for i in 1..f.blocks.len() {
        v.advance_with_witness(
            &serde_json::to_vec(&f.blocks[i])?,
            &serde_json::to_vec(&f.witness_blocks[i])?,
            at,
        )?;
    }
    Ok(())
}
#[tokio::main]
async fn main() -> Result<()> {
    let mut args: Vec<_> = std::env::args().collect();
    let execute = args.get(1).is_some_and(|s| s == "--execute");
    if execute {
        args.remove(1);
    }
    let signing_key = if args.get(1).is_some_and(|s| s == "--sign-start") {
        ensure!(args.len() >= 4, "missing local test signing identity");
        args.remove(1);
        Some(args.remove(1))
    } else {
        None
    };
    ensure!(
        args.len() == 3,
        "prepare-start-client [--execute] [--sign-start KEY] BEFORE AFTER"
    );
    let before = read(Path::new(&args[1]))?;
    ensure!(
        before.start.is_none(),
        "preparation must precede external start input"
    );
    let policy_bytes = hex::decode(&before.policy)?;
    let policy = WorkPolicy::decode(policy_bytes.as_slice())?;
    ensure!(
        policy.encode_to_vec() == policy_bytes,
        "noncanonical policy"
    );
    let offer = WorkOffer {
        intent: key(&before.intent)?,
        work_id: key(&before.intent)?,
        payer: key(&before.payer)?,
        price_numerator: 3,
        price_denominator: 1,
    };
    let job = ReferenceJob::new(&policy, before.prompt.clone(), 20)?;
    let initial = serde_json::to_vec(&before.blocks[0])?;
    let first = decode_light_block_json(&initial)?;
    let pin = Checkpoint {
        chain_id: first.signed_header.header.chain_id.clone(),
        height: first.height().value(),
        block_hash: first.signed_header.header.hash(),
    };
    let trust = TrustPolicy {
        trusting_period: Duration::from_secs(3600),
        clock_drift: Duration::from_secs(5),
    };
    let dir = std::env::temp_dir().join(format!("dainet-prepared-client-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    let result = async {
        let path = dir.join("trust.sqlite");
        let mut verifier = DurableVerifier::open(&path, &pin, &initial, trust, time(before.started_unix_nanos)?)?;
        advance(&mut verifier, &before, now()?)?;
        let proof = base64::engine::general_purpose::STANDARD.decode(&before.inclusion)?;
        let mut ticket = verifier.prepare_reference_start(&policy, &offer, job, &proof, now()?)?;
        let expected = ticket.request().encode_to_vec();
        ensure!(signing_key.is_some() == before.signing.is_some(), "explicit signing mode/evidence mismatch");
        let signed = if let Some(key) = &signing_key {
            let evidence = before.signing.as_ref().context("signing evidence")?;
            let genesis = hex::decode(&evidence.genesis)?;
            let account = base64::engine::general_purpose::STANDARD.decode(&evidence.account)?;
            let identity = dainet_identity::Identity::load(Path::new(key))?;
            let tx = verifier.sign_prepared_reference_start(&ticket, &identity, StartSigningProofs{genesis:&genesis,hold:&proof,account:&account}, now()?)?;
            let repeat = verifier.sign_prepared_reference_start(&ticket, &identity, StartSigningProofs{genesis:&genesis,hold:&proof,account:&account}, now()?)?;
            ensure!(tx.bytes() == repeat.bytes(), "retransmission differs");
            Some(hex::encode(tx.bytes()))
        } else { None };
        println!("{}", serde_json::json!({"start":hex::encode(&expected),"tx":signed}));
        std::io::stdout().flush()?;
        let mut command = Vec::new();
        std::io::stdin().lock().take(16).read_to_end(&mut command)?;
        ensure!(command == b"confirm\n", "expected one bounded confirmation command");
        let after = read(Path::new(&args[2]))?;
        ensure!(after.policy == before.policy && after.prompt == before.prompt && after.intent == before.intent && after.payer == before.payer,
            "confirmation changed prepared context");
        ensure!(after.start.as_ref().is_some_and(|s| hex::decode(s).ok().as_ref() == Some(&expected)), "confirmation changed local nonce request");
        advance(&mut verifier, &after, now()?)?;
        let proof = base64::engine::general_purpose::STANDARD.decode(&after.inclusion)?;
        let granted = verifier.admit_started_reference_work(&mut ticket, &proof, now()?)?;
        ensure!(granted.maximum_charge() == 60 && granted.start_nonce().is_some(), "incorrect start grant");
        ensure!(verifier.admit_started_reference_work(&mut ticket, &proof, now()?).is_err(), "ticket reused");
        let nonce = hex::encode(granted.start_nonce().context("missing nonce")?);
        let mut commitment = None;
        if execute {
            let completed = dainet_reference_execution::execute(granted).await?;
            ensure!(completed.result().token_ids() == [504,3575,282,4649,314,7042,30,2] && completed.result().text() == "The capital of France is Paris.", "unexpected actual reference result");
            let attempt = dainet_identity::Identity::generate().public_key()[..16].try_into()?;
            let actual = dainet_reference_execution::recompute(&policy, completed.admission().job(), attempt, completed.result()).await?;
            commitment = Some(hex::encode(actual.commitment()));
        }
        println!("{}", serde_json::json!({"admitted":true,"executed":execute,"start_nonce":nonce,"result_commitment":commitment,"work_rewards_issued":false}));
        std::io::stdout().flush()?;
        anyhow::Ok(())
    }.await;
    std::fs::remove_dir_all(dir)?;
    result
}
