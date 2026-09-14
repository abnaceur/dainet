//! Replay recorded live-engine authorization inputs and capture times. These
//! explicit fixture trust inputs are not a public profile or witness service.
use anyhow::{ensure, Context, Result};
use base64::Engine;
use dainet_finality_verifier::{
    decode_light_block_json,
    journal::DurableVerifier,
    work::{ReferenceJob, WorkOffer, WorkPolicy},
    Checkpoint, TrustPolicy,
};
use prost::Message;
use serde::Deserialize;
use std::{io::Read, os::unix::fs::PermissionsExt, time::Duration};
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
}
fn time(n: u64) -> Result<Time> {
    Ok(Time::from_unix_timestamp(
        (n / 1_000_000_000).try_into()?,
        (n % 1_000_000_000).try_into()?,
    )?)
}
fn key(s: &str) -> Result<[u8; 32]> {
    hex::decode(s)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("key size"))
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(args.len() == 2, "usage: verify-work-fixture FILE");
    let mut bytes = Vec::new();
    std::fs::File::open(&args[1])?
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 4 * 1024 * 1024, "fixture limit");
    let f: Fixture = serde_json::from_slice(&bytes)?;
    ensure!(
        (2..=16).contains(&f.blocks.len()) && f.blocks.len() == f.witness_blocks.len(),
        "header count"
    );
    let first = serde_json::to_vec(&f.blocks[0])?;
    let initial = decode_light_block_json(&first)?;
    let pin = Checkpoint {
        chain_id: initial.signed_header.header.chain_id.clone(),
        height: initial.height().value(),
        block_hash: initial.signed_header.header.hash(),
    };
    let trust = TrustPolicy {
        trusting_period: Duration::from_secs(3600),
        clock_drift: Duration::from_secs(5),
    };
    let policy = WorkPolicy::decode(hex::decode(f.policy)?.as_slice())?;
    let offer = WorkOffer {
        intent: key(&f.intent)?,
        work_id: key(&f.intent)?,
        payer: key(&f.payer)?,
        price_numerator: 3,
        price_denominator: 1,
    };
    let make_job = || ReferenceJob::new(&policy, f.prompt.clone(), 20);
    let start = time(f.started_unix_nanos)?;
    let now = time(f.finished_unix_nanos)?;
    let dir = std::env::temp_dir().join(format!("dainet-engine-work-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    let result = (|| -> Result<()> {
        let path = dir.join("trust.sqlite");
        let mut verifier = DurableVerifier::open(&path, &pin, &first, trust, start)?;
        let check = verifier.begin_work_check(start)?;
        let replay = verifier.begin_work_check(start)?;
        let corrupt_check = verifier.begin_work_check(start)?;
        for i in 1..f.blocks.len() {
            verifier.advance_with_witness(
                &serde_json::to_vec(&f.blocks[i])?,
                &serde_json::to_vec(&f.witness_blocks[i])?,
                now,
            )?;
        }
        let proof = base64::engine::general_purpose::STANDARD.decode(f.inclusion)?;
        let mut corrupt = proof.clone();
        let last = corrupt.len() - 1;
        corrupt[last] ^= 1;
        ensure!(
            verifier
                .admit_reference_work(corrupt_check, &policy, &offer, make_job()?, &corrupt, now)
                .is_err(),
            "corrupt proof accepted"
        );
        if let Some(encoded) = f.start {
            use dainet_public_application::proof::{verify_started_hold, Inclusion};
            let bytes = hex::decode(encoded)?;
            ensure!(bytes.len() <= 2048, "start fixture bound");
            let expected = dainet_settlement::wire::Start::decode(bytes.as_slice())?;
            ensure!(
                expected.encode_to_vec() == bytes && expected.intent == offer.intent,
                "noncanonical or wrong start"
            );
            let job = make_job()?;
            ensure!(
                expected
                    .line
                    .as_ref()
                    .is_some_and(|l| l.job_commitment == job.commitment()),
                "wrong started job"
            );
            let c = Inclusion::decode(proof.as_slice())?
                .commitment
                .ok_or_else(|| anyhow::anyhow!("proof commitment"))?;
            let root = blake3::derive_key(
                "dainet/draft-public-application/state/v1",
                &c.encode_to_vec(),
            );
            verifier.verify_state_root(c.height, &root, now)?;
            let genesis = policy.application_genesis.as_slice().try_into()?;
            verify_started_hold(
                &proof,
                genesis,
                c.height,
                &root,
                &expected,
                &policy.provider,
            )?;
            let mut wrong = expected.clone();
            wrong.nonce[0] ^= 1;
            ensure!(
                verify_started_hold(&proof, genesis, c.height, &root, &wrong, &policy.provider)
                    .is_err(),
                "wrong start nonce accepted"
            );
            let legacy_error = verifier
                .admit_reference_work(check, &policy, &offer, make_job()?, &proof, now)
                .err()
                .context("legacy admission accepted ordered rules")?;
            ensure!(
                legacy_error
                    .to_string()
                    .contains("incompatible settlement rules"),
                "legacy rejection did not enforce rules marker"
            );
            drop(verifier);
            let restored = DurableVerifier::open(&path, &pin, &first, trust, now)?;
            restored.verify_state_root(c.height, &root, now)?;
            verify_started_hold(
                &proof,
                genesis,
                c.height,
                &root,
                &expected,
                &policy.provider,
            )?;
            println!("REAL_ENGINE_ORDERED_START_NONCE_PROOF_AND_CLIENT_RESTART_PASS (no runtime grant or payment)");
            return Ok(());
        }
        let admitted =
            verifier.admit_reference_work(check, &policy, &offer, make_job()?, &proof, now)?;
        ensure!(
            admitted.maximum_charge() == 60 && admitted.job().prompt() == f.prompt,
            "wrong admitted job"
        );
        drop(verifier);
        let mut verifier = DurableVerifier::open(&path, &pin, &first, trust, now)?;
        ensure!(
            verifier
                .admit_reference_work(replay, &policy, &offer, make_job()?, &proof, now)
                .is_err(),
            "duplicate funded start"
        );
        println!("REAL_ENGINE_FUNDED_WORK_ADMISSION_AND_RESTART_REPLAY_PASS (no inference or payment claimed)");
        Ok(())
    })();
    std::fs::remove_dir_all(dir)?;
    result
}
