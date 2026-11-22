//! Public commitments for an operator-reviewed model and the installed CPU adapter.
use anyhow::{ensure, Result};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    ensure!(
        args.len() == 2,
        "usage: dainet-work-commitments <inference|validation|pipeline> <blake3:model-id>"
    );
    dainet_store::manifest::validate_hash(&args[1])?;
    let (runtime, suite) = dainet_reference_execution::work_commitments(&args[0])?;
    println!(
        "{}",
        serde_json::json!({"model": &args[1][7..], "runtime": hex::encode(runtime), "suite": hex::encode(suite)})
    );
    Ok(())
}
