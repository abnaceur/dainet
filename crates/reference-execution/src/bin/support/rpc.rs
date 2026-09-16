use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

const MAX_RESPONSE: usize = 256 * 1024;

pub fn call(addr: SocketAddr, path: &str) -> Result<Value> {
    ensure!(
        addr.ip().is_loopback(),
        "CometBFT RPC must be loopback-only"
    );
    ensure!(
        path.starts_with('/') && path.len() <= 140_000,
        "invalid RPC path"
    );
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
    ensure!(
        bytes.len() <= MAX_RESPONSE,
        "CometBFT response exceeds bound"
    );
    let marker = b"\r\n\r\n";
    let split = bytes
        .windows(marker.len())
        .position(|window| window == marker)
        .context("invalid HTTP response")?;
    let headers = std::str::from_utf8(&bytes[..split])?;
    ensure!(
        headers.starts_with("HTTP/1.1 200 ") || headers.starts_with("HTTP/1.0 200 "),
        "CometBFT HTTP request failed"
    );
    Ok(serde_json::from_slice(&bytes[split + marker.len()..])?)
}

pub fn hash(value: &str) -> Result<String> {
    ensure!(
        value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid transaction hash"
    );
    Ok(value.to_ascii_uppercase())
}
