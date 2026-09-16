//! Submit a canonical governed-reference application transaction to the node's
//! local CometBFT RPC and record the commit response.
//!
//! The RPC endpoint is deliberately restricted to a numeric loopback address.
//! A successful response proves only that the local consensus RPC reported the
//! transaction committed; public authorization still requires independent light-
//! client finality and authenticated state proofs.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use dainet_public_application::Transaction as ApplicationTransaction;
use prost::Message;
use serde_json::Value;
use std::{env, fs, io::Write, net::SocketAddr, os::unix::fs::OpenOptionsExt};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::{timeout, Duration},
};

const MAX_HTTP_RESPONSE: usize = 1_048_576;
const RPC_DEADLINE: Duration = Duration::from_secs(30);

fn result_code(value: &Value, field: &str) -> Result<u64> {
    value
        .get(field)
        .and_then(|entry| entry.get("code"))
        .and_then(Value::as_u64)
        .with_context(|| format!("missing {field}.code"))
}

fn result_height(value: &Value) -> Result<u64> {
    let height = value.get("height").context("missing commit height")?;
    if let Some(value) = height.as_u64() {
        return Ok(value);
    }
    height
        .as_str()
        .context("invalid commit height")?
        .parse()
        .context("invalid commit height")
}

fn response_body(bytes: &[u8]) -> Result<&[u8]> {
    ensure!(
        bytes.len() <= MAX_HTTP_RESPONSE,
        "consensus RPC response exceeds bound"
    );
    let split = bytes
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .context("malformed consensus HTTP response")?;
    let headers = std::str::from_utf8(&bytes[..split])?;
    let status = headers.lines().next().context("missing HTTP status")?;
    ensure!(
        status.starts_with("HTTP/1.1 200 ") || status.starts_with("HTTP/1.0 200 "),
        "consensus RPC returned non-200 status"
    );
    ensure!(
        !headers
            .lines()
            .any(|line| line.to_ascii_lowercase().starts_with("transfer-encoding:")),
        "chunked consensus RPC responses are unsupported"
    );
    Ok(&bytes[split + 4..])
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    ensure!(
        args.len() == 4,
        "usage: dainet-reference-submit <127.0.0.1:26657 | [::1]:26657> <transaction.pb> <receipt.json>"
    );
    let address: SocketAddr = args[1].parse().context("invalid consensus RPC address")?;
    ensure!(
        address.ip().is_loopback() && address.port() != 0,
        "consensus RPC must be numeric loopback"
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

    let rpc = serde_json::json!({
        "jsonrpc": "2.0",
        "id": "dainet-public-submit-v1",
        "method": "broadcast_tx_commit",
        "params": {"tx": STANDARD.encode(&transaction)}
    });
    let body = serde_json::to_vec(&rpc)?;
    ensure!(body.len() <= 131_072, "consensus request exceeds bound");
    let request = format!(
        "POST / HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );

    let mut stream = timeout(RPC_DEADLINE, TcpStream::connect(address))
        .await
        .context("consensus RPC connect timeout")??;
    timeout(RPC_DEADLINE, async {
        stream.write_all(request.as_bytes()).await?;
        stream.write_all(&body).await?;
        stream.shutdown().await?;
        anyhow::Ok(())
    })
    .await
    .context("consensus RPC write timeout")??;
    let mut response = Vec::new();
    timeout(
        RPC_DEADLINE,
        stream
            .take(MAX_HTTP_RESPONSE as u64 + 1)
            .read_to_end(&mut response),
    )
    .await
    .context("consensus RPC read timeout")??;
    ensure!(
        response.len() <= MAX_HTTP_RESPONSE,
        "consensus RPC response exceeds bound"
    );
    let value: Value = serde_json::from_slice(response_body(&response)?)?;
    ensure!(
        value.get("error").is_none_or(Value::is_null),
        "consensus RPC returned JSON-RPC error"
    );
    let result = value.get("result").context("missing consensus RPC result")?;
    let check_code = result_code(result, "check_tx")?;
    let execution_field = if result.get("tx_result").is_some() {
        "tx_result"
    } else {
        "deliver_tx"
    };
    let execution_code = result_code(result, execution_field)?;
    ensure!(
        check_code == 0 && execution_code == 0,
        "consensus rejected transaction: check={check_code}, execution={execution_code}"
    );
    let height = result_height(result)?;
    ensure!(height > 0, "invalid committed height");
    let hash = result
        .get("hash")
        .and_then(Value::as_str)
        .context("missing transaction hash")?;
    ensure!(
        hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "invalid transaction hash"
    );

    let receipt = serde_json::to_vec_pretty(&serde_json::json!({
        "version": 1,
        "status": "local-consensus-commit-reported",
        "height": height,
        "transaction_hash": hash.to_ascii_lowercase(),
        "check_code": check_code,
        "execution_code": execution_code,
        "finality": false
    }))?;
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&args[3])?;
    output.write_all(&receipt)?;
    output.write_all(b"\n")?;
    output.sync_all()?;
    Ok(())
}
