//! Submit an already-built governed application transaction to a local-only
//! CometBFT RPC endpoint. This proves neither ordering nor finality.
use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;
use std::{
    env, fs,
    io::{Read, Write},
    net::{IpAddr, SocketAddr, TcpStream},
    time::Duration,
};

const MAX_TX: usize = 64 * 1024;
const MAX_RESPONSE: usize = 256 * 1024;

fn rpc(addr: SocketAddr, path: &str) -> Result<Value> {
    ensure!(addr.ip().is_loopback(), "CometBFT RPC must be loopback-only");
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nAccept: application/json\r\n\r\n"
    );
    stream.write_all(request.as_bytes())?;
    stream.flush()?;
    let mut bytes = Vec::new();
    stream
        .take(MAX_RESPONSE as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= MAX_RESPONSE, "CometBFT response exceeds bound");
    let marker = b"\r\n\r\n";
    let split = bytes
        .windows(marker.len())
        .position(|window| window == marker)
        .context("invalid HTTP response")?;
    let headers = std::str::from_utf8(&bytes[..split])?;
    ensure!(headers.starts_with("HTTP/1.1 200 ") || headers.starts_with("HTTP/1.0 200 "), "CometBFT HTTP request failed");
    Ok(serde_json::from_slice(&bytes[split + marker.len()..])?)
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    ensure!(
        args.len() == 3,
        "usage: dainet-reference-submit <127.0.0.1:26657> <transaction.pb>"
    );
    let addr: SocketAddr = args[1].parse().context("invalid RPC socket")?;
    match addr.ip() {
        IpAddr::V4(ip) => ensure!(ip.is_loopback(), "RPC must use IPv4 loopback"),
        IpAddr::V6(ip) => ensure!(ip.is_loopback(), "RPC must use IPv6 loopback"),
    }
    let tx = fs::read(&args[2])?;
    ensure!(!tx.is_empty() && tx.len() <= MAX_TX, "transaction size");
    let path = format!("/broadcast_tx_sync?tx=0x{}", hex::encode(&tx));
    let response = rpc(addr, &path)?;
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
    ensure!(
        hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid transaction hash"
    );
    println!("{{\"state\":\"pending\",\"hash\":\"{}\"}}", hash.to_ascii_uppercase());
    Ok(())
}
