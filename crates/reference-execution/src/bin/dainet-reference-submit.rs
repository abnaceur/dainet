//! Submit one already-built governed application transaction to a local
//! CometBFT RPC endpoint and wait for inclusion.
//!
//! This client deliberately accepts loopback endpoints only. Inclusion is not
//! finality: callers must still verify the containing signed header through the
//! durable finality verifier before using resulting balances or settlement state.
use anyhow::{bail, ensure, Context, Result};
use base64::Engine;
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    thread,
    time::{Duration, Instant},
};

const MAX_RPC_RESPONSE: usize = 1_048_576;
const RPC_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_WAIT: Duration = Duration::from_secs(120);

fn endpoint(value: &str) -> Result<SocketAddr> {
    let address: SocketAddr = value
        .parse()
        .context("invalid CometBFT RPC socket address")?;
    ensure!(
        address.ip().is_loopback(),
        "CometBFT RPC must be loopback-only"
    );
    Ok(address)
}

fn rpc(address: SocketAddr, body: &Value) -> Result<Value> {
    let encoded = serde_json::to_vec(body)?;
    ensure!(encoded.len() <= 64 * 1024, "RPC request exceeds bound");
    let mut stream = TcpStream::connect_timeout(&address, RPC_TIMEOUT)?;
    stream.set_read_timeout(Some(RPC_TIMEOUT))?;
    stream.set_write_timeout(Some(RPC_TIMEOUT))?;
    let request = format!(
        "POST / HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        encoded.len()
    );
    stream.write_all(request.as_bytes())?;
    stream.write_all(&encoded)?;
    stream.flush()?;

    let mut response = Vec::new();
    stream
        .take((MAX_RPC_RESPONSE + 1) as u64)
        .read_to_end(&mut response)?;
    ensure!(
        response.len() <= MAX_RPC_RESPONSE,
        "RPC response exceeds bound"
    );
    let header_end = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .context("invalid HTTP response")?;
    let headers = std::str::from_utf8(&response[..header_end])?;
    let status = headers.lines().next().context("missing HTTP status")?;
    ensure!(
        status.starts_with("HTTP/1.1 200 ") || status.starts_with("HTTP/1.0 200 "),
        "CometBFT RPC HTTP failure"
    );
    ensure!(
        !headers.lines().any(|line| line
            .to_ascii_lowercase()
            .starts_with("transfer-encoding: chunked")),
        "chunked RPC responses are unsupported"
    );
    let value: Value = serde_json::from_slice(&response[header_end + 4..])?;
    if let Some(error) = value.get("error") {
        bail!("CometBFT RPC error: {error}");
    }
    Ok(value)
}

fn numeric_code(value: &Value) -> Result<u64> {
    if let Some(code) = value.as_u64() {
        return Ok(code);
    }
    if let Some(code) = value.as_str() {
        return code.parse().context("invalid CometBFT result code");
    }
    bail!("missing CometBFT result code")
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    ensure!(
        (3..=4).contains(&args.len()),
        "usage: dainet-reference-submit <127.0.0.1:26657> <transaction.pb> [wait-seconds]"
    );
    let address = endpoint(&args[1])?;
    let wait = if let Some(value) = args.get(3) {
        let seconds: u64 = value.parse().context("invalid wait seconds")?;
        let duration = Duration::from_secs(seconds);
        ensure!(duration <= MAX_WAIT, "wait exceeds 120 seconds");
        duration
    } else {
        Duration::from_secs(30)
    };
    let transaction = fs::read(&args[2])?;
    ensure!(
        !transaction.is_empty()
            && transaction.len() <= dainet_public_application::MAX_TRANSACTION_BYTES,
        "invalid governed transaction size"
    );
    let tx = base64::engine::general_purpose::STANDARD.encode(&transaction);
    let broadcast = rpc(
        address,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "broadcast_tx_sync",
            "params": {"tx": tx}
        }),
    )?;
    let result = broadcast
        .get("result")
        .context("missing broadcast result")?;
    ensure!(
        numeric_code(result.get("code").context("missing CheckTx code")?)? == 0,
        "transaction rejected by CheckTx: {result}"
    );
    let hash = result
        .get("hash")
        .and_then(Value::as_str)
        .context("missing transaction hash")?;
    ensure!(
        hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid transaction hash"
    );

    let deadline = Instant::now() + wait;
    loop {
        let query = rpc(
            address,
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tx",
                "params": {"hash": format!("0x{hash}"), "prove": false}
            }),
        );
        if let Ok(value) = query {
            if let Some(result) = value.get("result") {
                let tx_result = result.get("tx_result").context("missing tx_result")?;
                ensure!(
                    numeric_code(tx_result.get("code").context("missing DeliverTx code")?)? == 0,
                    "transaction failed during block execution: {tx_result}"
                );
                let height = result
                    .get("height")
                    .and_then(Value::as_str)
                    .context("missing committed height")?;
                let height: u64 = height.parse().context("invalid committed height")?;
                println!(
                    "{}",
                    serde_json::to_string(&json!({
                        "transaction_hash": hash,
                        "included_height": height,
                        "finality": "unverified"
                    }))?
                );
                return Ok(());
            }
        }
        ensure!(
            Instant::now() < deadline,
            "transaction inclusion wait expired"
        );
        thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_rejects_non_loopback_addresses() {
        assert!(endpoint("127.0.0.1:26657").is_ok());
        assert!(endpoint("[::1]:26657").is_ok());
        assert!(endpoint("203.0.113.10:26657").is_err());
    }

    #[test]
    fn result_codes_accept_json_numbers_and_strings() {
        assert_eq!(numeric_code(&json!(0)).unwrap(), 0);
        assert_eq!(numeric_code(&json!("7")).unwrap(), 7);
        assert!(numeric_code(&json!({})).is_err());
    }
}
