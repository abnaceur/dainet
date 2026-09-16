//! Query local CometBFT for transaction inclusion. The result is explicitly
//! untrusted until the corresponding application state is authenticated by the
//! independent finality verifier and inclusion-proof path.
#[path = "support/rpc.rs"]
mod rpc;

use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{env, net::SocketAddr};

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    ensure!(
        args.len() == 3,
        "usage: dainet-reference-tx-status <127.0.0.1:26657> <tx-hash-hex32>"
    );
    let addr: SocketAddr = args[1].parse().context("invalid RPC socket")?;
    let hash = rpc::hash(&args[2])?;
    let response = rpc::call(addr, &format!("/tx?hash=0x{hash}&prove=false"))?;
    if response.get("error").is_some() {
        println!("{{\"state\":\"pending\",\"hash\":\"{hash}\"}}");
        return Ok(());
    }
    let result = response.get("result").context("missing RPC result")?;
    let height = result
        .get("height")
        .and_then(Value::as_str)
        .context("missing inclusion height")?
        .parse::<u64>()?;
    ensure!(height > 0, "invalid inclusion height");
    let code = result
        .get("tx_result")
        .and_then(|value| value.get("code"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let state = if code == 0 {
        "included_untrusted"
    } else {
        "rejected_in_block_untrusted"
    };
    println!(
        "{{\"state\":\"{state}\",\"hash\":\"{hash}\",\"height\":{height},\"code\":{code}}}"
    );
    Ok(())
}
