//! Bounded construction of independently verifiable finality bundles from a
//! node's loopback-only CometBFT RPC. Transport and trust are deliberately
//! separate: callers still verify every header and application proof.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use dainet_finality_verifier::decode_light_block_json;
use futures::StreamExt;
use serde_json::{json, Value};
use std::time::Duration;

const MAX_RPC_RESPONSE: usize = 1_048_576;

#[derive(Clone, Debug)]
pub struct Watch {
    pub payer: [u8; 32],
    pub intent: [u8; 32],
}

#[derive(Clone, Debug)]
pub struct Query {
    pub account: [u8; 32],
    pub height: u64,
    pub policy: [u8; 32],
    pub watches: Vec<Watch>,
}

struct Source {
    client: reqwest::Client,
    rpc: String,
}

async fn rpc(source: &Source, method: &str, query: &[(&str, String)]) -> Result<Value> {
    let response = source
        .client
        .get(format!("{}/{method}", source.rpc))
        .query(query)
        .send()
        .await?
        .error_for_status()?;
    ensure!(
        response
            .content_length()
            .is_none_or(|length| length <= MAX_RPC_RESPONSE as u64),
        "CometBFT response exceeds bound"
    );
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        ensure!(
            body.len().saturating_add(chunk.len()) <= MAX_RPC_RESPONSE,
            "CometBFT response exceeds bound"
        );
        body.extend_from_slice(&chunk);
    }
    let value: Value = serde_json::from_slice(&body)?;
    ensure!(value.get("error").is_none(), "CometBFT query failed");
    value.get("result").cloned().context("missing RPC result")
}

async fn light_block(source: &Source, height: u64) -> Result<Value> {
    let at = height.to_string();
    let next = height
        .checked_add(1)
        .context("height overflow")?
        .to_string();
    let commit = rpc(source, "commit", &[("height", at.clone())]).await?;
    let validators = rpc(
        source,
        "validators",
        &[
            ("height", at),
            ("page", "1".into()),
            ("per_page", "100".into()),
        ],
    )
    .await?;
    let next_validators = rpc(
        source,
        "validators",
        &[
            ("height", next),
            ("page", "1".into()),
            ("per_page", "100".into()),
        ],
    )
    .await?;
    for set in [&validators, &next_validators] {
        let count = set
            .get("count")
            .and_then(Value::as_str)
            .context("missing validator count")?
            .parse::<usize>()?;
        let total = set
            .get("total")
            .and_then(Value::as_str)
            .context("missing validator total")?
            .parse::<usize>()?;
        ensure!(
            count == total && total <= 64,
            "validator set is incomplete or oversized"
        );
    }
    let status = rpc(source, "status", &[]).await?;
    let provider = status
        .pointer("/node_info/id")
        .and_then(Value::as_str)
        .context("missing node id")?;
    let validator_set = |set: &Value| -> Result<Value> {
        let validators = set
            .get("validators")
            .and_then(Value::as_array)
            .context("missing validators")?;
        let total = validators.iter().try_fold(0_u64, |sum, validator| {
            let power = validator
                .get("voting_power")
                .and_then(Value::as_str)
                .context("missing validator power")?
                .parse::<u64>()?;
            sum.checked_add(power).context("voting power overflow")
        })?;
        Ok(json!({
            "validators": validators,
            "proposer": null,
            "total_voting_power": total.to_string()
        }))
    };
    let block = json!({
        "signed_header":commit.get("signed_header").context("missing signed header")?,
        "validator_set":validator_set(&validators)?,
        "next_validator_set":validator_set(&next_validators)?,
        "provider":provider
    });
    decode_light_block_json(&serde_json::to_vec(&block)?)?;
    Ok(block)
}

async fn application_proof(
    source: &Source,
    path: &str,
    key: &[u8; 32],
    state_height: u64,
) -> Result<String> {
    let result = rpc(
        source,
        "abci_query",
        &[
            ("path", format!("\"{path}\"")),
            ("data", format!("0x{}", hex::encode(key))),
            ("height", state_height.to_string()),
            ("prove", "true".into()),
        ],
    )
    .await?;
    let response = result.get("response").context("missing ABCI response")?;
    ensure!(
        response.get("code").and_then(Value::as_u64).unwrap_or(0) == 0,
        "application proof query rejected"
    );
    let proof = STANDARD.decode(
        response
            .get("value")
            .and_then(Value::as_str)
            .context("missing application proof")?,
    )?;
    ensure!(
        !proof.is_empty() && proof.len() <= 65_536,
        "invalid application proof size"
    );
    Ok(hex::encode(proof))
}

pub async fn bundle(rpc_address: &str, checkpoint_height: u64, query: &Query) -> Result<Vec<u8>> {
    ensure!(
        checkpoint_height > 1 && query.height > checkpoint_height,
        "invalid finality height"
    );
    ensure!(query.watches.len() <= 64, "too many reservation queries");
    let rpc_address = dainet_api::consensus::validate_loopback(rpc_address)?;
    let source = Source {
        client: reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(5))
            .build()?,
        rpc: format!("http://{rpc_address}"),
    };
    let checkpoint = light_block(&source, checkpoint_height).await?;
    let block = light_block(&source, query.height).await?;
    let proof = application_proof(
        &source,
        "/dainet/reference/account/v1",
        &query.account,
        query.height - 1,
    )
    .await
    .unwrap_or_default();
    let assignment = application_proof(
        &source,
        "/dainet/reference/assignment/v1",
        &query.policy,
        query.height - 1,
    )
    .await
    .unwrap_or_default();
    let policy = application_proof(
        &source,
        "/dainet/reference/policy/v1",
        &query.policy,
        query.height - 1,
    )
    .await
    .unwrap_or_default();
    let mut views = Vec::with_capacity(query.watches.len());
    for watch in &query.watches {
        if proof.is_empty() || assignment.is_empty() || policy.is_empty() {
            break;
        }
        let Ok(reservation) = application_proof(
            &source,
            "/dainet/reference/reservation/v1",
            &watch.intent,
            query.height - 1,
        )
        .await
        else {
            continue;
        };
        views.push(json!({
            "payer":hex::encode(watch.payer),"intent":hex::encode(watch.intent),
            "policy":hex::encode(query.policy),"account_proof":proof,
            "reservation_proof":reservation,"assignment_proof":assignment,
            "policy_proof":policy
        }));
    }
    let bytes = serde_json::to_vec(&json!({
        "schema_version":1,"checkpoint_light_block":checkpoint,"light_block":block,
        "account_proof":proof,"assignment_proof":assignment,"policy_proof":policy,"views":views
    }))?;
    ensure!(
        bytes.len() <= MAX_RPC_RESPONSE,
        "finality bundle exceeds bound"
    );
    Ok(bytes)
}
