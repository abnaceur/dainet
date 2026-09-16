//! Submit a canonical governed-reference application transaction to the node's
//! local CometBFT RPC and record the commit response.
//!
//! A successful RPC response is deliberately recorded with `finality=false`;
//! public authorization still requires independent light-client verification and
//! authenticated state proofs.
use anyhow::{ensure, Result};
use dainet_public_application::Transaction as ApplicationTransaction;
use prost::Message;
use std::{env, fs, io::Write, os::unix::fs::OpenOptionsExt};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    ensure!(
        args.len() == 4,
        "usage: dainet-reference-submit <127.0.0.1:26657 | [::1]:26657> <transaction.pb> <receipt.json>"
    );
    let transaction = fs::read(&args[2])?;
    ensure!(
        !transaction.is_empty()
            && transaction.len() <= dainet_public_application::MAX_TRANSACTION_BYTES,
        "transaction size bound"
    );
    let decoded = ApplicationTransaction::decode(transaction.as_slice())?;
    ensure!(
        decoded.encode_to_vec() == transaction
            && matches!(decoded.kind, 1 | 2)
            && !decoded.payload.is_empty(),
        "noncanonical or unsupported application transaction"
    );
    let receipt = dainet_api::consensus::submit_loopback(
        &args[1],
        &transaction,
        dainet_public_application::MAX_TRANSACTION_BYTES,
    )
    .await?;
    let bytes = serde_json::to_vec_pretty(&receipt)?;
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&args[3])?;
    output.write_all(&bytes)?;
    output.write_all(b"\n")?;
    output.sync_all()?;
    Ok(())
}
