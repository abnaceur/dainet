//! Submit an already-built governed application transaction to a local-only
//! CometBFT RPC endpoint. This proves neither ordering nor finality.
#[path = "support/rpc.rs"]
mod rpc;

use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;
use std::{env, fs, net::SocketAddr};

const MAX_TX: usize = 64 * 1024;

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    ensure!(
        args.len() == 3,
        "usage: dainet-reference-submit <127.0.0.1:26657> <transaction.pb>"
    );
    let addr: SocketAddr = args[1].parse().context("invalid RPC socket")?;
    let tx = fs::read(&args[2])?;
    ensure!(!tx.is_empty() && tx.len() <= MAX_TX, "transaction size");
    let path = format!("/broadcast_tx_sync?tx=0x{}", hex::encode(&tx));
    let response = rpc::call(addr, &path)?;
    if let Some(error) = response.get("error") {
        bail!("CometBFT RPC rejected transaction: {error}");
    }
    let result = response.get("result").context("missing RPC result")?;
    let code = result
        .get("code")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    ensure!(code == 0, "consensus mempool rejected transaction: {result}");
    let hash = result
        .get("hash")
        .and_then(Value::as_str)
        .context("missing transaction hash")?;
    let hash = rpc::hash(hash)?;
    println!("{{\"state\":\"pending\",\"hash\":\"{hash}\"}}");
    Ok(())
}
