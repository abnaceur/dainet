//! Actual installed CPU execution with explicit controlled-engine fixture trust.
//! No public ingress, independent operator identity or work reward is claimed.
use anyhow::{ensure, Result};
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
#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 3
        && matches!(
            args[1].as_str(),
            "--spec" | "--validation-spec" | "--pipeline-spec"
        )
    {
        dainet_store::manifest::validate_hash(&args[2])?;
        let node =
            dainet_identity::Identity::load(std::path::Path::new("/var/lib/dainet/identity.key"))?;
        let class = match args[1].as_str() {
            "--pipeline-spec" => "pipeline",
            "--validation-spec" => "validation",
            _ => "inference",
        };
        let (runtime, suite) = dainet_reference_execution::work_commitments(class)?;
        println!(
            "{}",
            serde_json::json!({"provider":hex::encode(node.public_key()),"model":&args[2][7..],
            "runtime":hex::encode(runtime),"suite":hex::encode(suite),"prompt":"What is the capital of France?"})
        );
        return Ok(());
    }
    ensure!(
        args.len() == 2,
        "usage: execute-funded-fixture FILE | --spec MODEL_ROOT | --validation-spec MODEL_ROOT | --pipeline-spec MODEL_ROOT"
    );
    let mut bytes = Vec::new();
    std::fs::File::open(&args[1])?
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 4 * 1024 * 1024, "fixture size");
    let f: Fixture = serde_json::from_slice(&bytes)?;
    ensure!(
        (2..=16).contains(&f.blocks.len()) && f.blocks.len() == f.witness_blocks.len(),
        "header count"
    );
    let initial = serde_json::to_vec(&f.blocks[0])?;
    let first = decode_light_block_json(&initial)?;
    let pin = Checkpoint {
        chain_id: first.signed_header.header.chain_id.clone(),
        height: first.height().value(),
        block_hash: first.signed_header.header.hash(),
    };
    let policy = WorkPolicy::decode(hex::decode(&f.policy)?.as_slice())?;
    let offer = WorkOffer {
        intent: key(&f.intent)?,
        work_id: key(&f.intent)?,
        payer: key(&f.payer)?,
        price_numerator: 3,
        price_denominator: 1,
    };
    let start = time(f.started_unix_nanos)?;
    let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    let now = Time::from_unix_timestamp(wall.as_secs().try_into()?, wall.subsec_nanos())?;
    ensure!(time(f.finished_unix_nanos)? <= now, "future fixture");
    let directory =
        std::env::temp_dir().join(format!("dainet-executed-work-{}", std::process::id()));
    std::fs::create_dir(&directory)?;
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))?;
    let result = async {
        let mut v = DurableVerifier::open(
            &directory.join("trust.sqlite"),
            &pin,
            &initial,
            TrustPolicy {
                trusting_period: Duration::from_secs(3600),
                clock_drift: Duration::from_secs(5),
            },
            start,
        )?;
        let check = v.begin_work_check(start)?;
        for i in 1..f.blocks.len() {
            v.advance_with_witness(
                &serde_json::to_vec(&f.blocks[i])?,
                &serde_json::to_vec(&f.witness_blocks[i])?,
                now,
            )?;
        }
        let job = ReferenceJob::new(&policy, f.prompt.clone(), 20)?;
        let proof = base64::engine::general_purpose::STANDARD.decode(&f.inclusion)?;
        let admitted = v.admit_reference_work(check, &policy, &offer, job, &proof, now)?;
        let executed = dainet_reference_execution::execute(admitted).await?;
        ensure!(
            executed.result().token_ids() == [504, 3575, 282, 4649, 314, 7042, 30, 2]
                && executed.result().text() == "The capital of France is Paris.",
            "unexpected actual trained response"
        );
        let attempt = dainet_identity::Identity::generate().public_key()[..16].try_into()?;
        let job = ReferenceJob::new(&policy, f.prompt.clone(), 20)?;
        let verified =
            dainet_reference_execution::recompute(&policy, &job, attempt, executed.result())
                .await?;
        ensure!(
            verified.commitment() == executed.result().commitment(),
            "recomputation mismatch"
        );
        println!("REAL_ENGINE_FUNDED_REFERENCE_EXECUTION_AND_INDEPENDENT_RERUN_PASS");
        anyhow::Ok(())
    }
    .await;
    std::fs::remove_dir_all(directory)?;
    result
}
