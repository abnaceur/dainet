//! Bounded local CometBFT JSON-RPC submission.
//!
//! This transport is intentionally restricted to a numeric loopback endpoint so
//! transaction submission cannot silently turn an arbitrary remote RPC server
//! into a trust source. A commit response is not a finality proof.
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::net::SocketAddr;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::{timeout, Duration},
};

pub const PUBLIC_SUBMIT_OPERATION: u32 = 50;
const MAX_HTTP_RESPONSE: usize = 1_048_576;
const MAX_RPC_REQUEST: usize = 131_072;
const RPC_DEADLINE: Duration = Duration::from_secs(30);
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommitReceipt {
    pub version: u32,
    pub status: String,
    pub height: u64,
    pub transaction_hash: String,
    pub check_code: u64,
    pub execution_code: u64,
    pub finality: bool,
}

fn encode_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        out.push(BASE64[(a >> 2) as usize] as char);
        out.push(BASE64[(((a & 0x03) << 4) | (b >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(BASE64[(((b & 0x0f) << 2) | (c >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(BASE64[(c & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn validate_loopback(address: &str) -> Result<SocketAddr> {
    let address: SocketAddr = address.parse().context("invalid consensus RPC address")?;
    ensure!(
        address.ip().is_loopback() && address.port() != 0,
        "consensus RPC must be numeric loopback"
    );
    Ok(address)
}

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

fn commit_receipt(value: &Value, transaction: &[u8]) -> Result<CommitReceipt> {
    ensure!(
        value.get("error").is_none_or(Value::is_null),
        "consensus RPC returned JSON-RPC error"
    );
    let result = value
        .get("result")
        .context("missing consensus RPC result")?;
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
    let expected_hash = hex::encode(Sha256::digest(transaction));
    ensure!(
        hash.eq_ignore_ascii_case(&expected_hash),
        "consensus transaction hash mismatch"
    );
    Ok(CommitReceipt {
        version: 1,
        status: "local-consensus-commit-reported".into(),
        height,
        transaction_hash: hash.to_ascii_lowercase(),
        check_code,
        execution_code,
        finality: false,
    })
}

pub async fn submit_loopback(
    address: &str,
    transaction: &[u8],
    maximum_transaction_bytes: usize,
) -> Result<CommitReceipt> {
    let address = validate_loopback(address)?;
    ensure!(
        maximum_transaction_bytes > 0
            && maximum_transaction_bytes <= 65_536
            && !transaction.is_empty()
            && transaction.len() <= maximum_transaction_bytes,
        "transaction size bound"
    );
    let rpc = serde_json::json!({
        "jsonrpc": "2.0",
        "id": "dainet-public-submit-v1",
        "method": "broadcast_tx_commit",
        "params": {"tx": encode_base64(transaction)}
    });
    let body = serde_json::to_vec(&rpc)?;
    ensure!(
        body.len() <= MAX_RPC_REQUEST,
        "consensus request exceeds bound"
    );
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
    commit_receipt(&value, transaction)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_encoder_matches_rfc4648_vectors() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn consensus_endpoint_must_be_numeric_loopback() {
        assert!(validate_loopback("127.0.0.1:26657").is_ok());
        assert!(validate_loopback("[::1]:26657").is_ok());
        assert!(validate_loopback("0.0.0.0:26657").is_err());
        assert!(validate_loopback("203.0.113.1:26657").is_err());
        assert!(validate_loopback("localhost:26657").is_err());
        assert!(validate_loopback("127.0.0.1:0").is_err());
    }

    #[test]
    fn response_parser_rejects_chunked_or_non_success() {
        assert!(response_body(b"HTTP/1.1 500 Error\r\n\r\n{}").is_err());
        assert!(response_body(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{}\r\n0\r\n\r\n"
        )
        .is_err());
        assert_eq!(
            response_body(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}").unwrap(),
            b"{}"
        );
    }

    #[test]
    fn commit_receipt_binds_hash_and_is_not_finality() {
        let transaction = b"canonical transaction";
        let hash = hex::encode(Sha256::digest(transaction));
        let response = serde_json::json!({"result":{
            "check_tx":{"code":0},"tx_result":{"code":0},"height":"12","hash":hash
        }});
        let receipt = commit_receipt(&response, transaction).expect("valid receipt");
        assert_eq!(receipt.height, 12);
        assert!(!receipt.finality);
        assert!(commit_receipt(&response, b"different transaction").is_err());
    }
}
