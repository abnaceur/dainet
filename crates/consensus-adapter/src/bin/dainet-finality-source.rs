//! Legacy loopback query service for schema-1 non-production profiles and local
//! diagnostics. Production schema 2 uses `/dainet/finality/1` directly between
//! authenticated peers. This process never exposes CometBFT RPC or ABCI directly.
use anyhow::{bail, ensure, Context, Result};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use dainet_finality_verifier::decode_light_block_json;
use futures::StreamExt;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{net::SocketAddr, sync::Arc, time::Duration};

const MAX_RPC_RESPONSE: usize = 1_048_576;

#[derive(Clone)]
struct App {
    client: reqwest::Client,
    rpc: String,
    checkpoint_height: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HeightQuery {
    height: u64,
    policy: String,
    #[serde(default)]
    watches: String,
}

fn reservation_watches(value: &str) -> Result<Vec<(&str, &str)>> {
    let watches: Vec<&str> = if value.is_empty() {
        Vec::new()
    } else {
        value.split(',').collect()
    };
    ensure!(watches.len() <= 64, "too many reservation queries");
    watches
        .into_iter()
        .map(|watch| {
            let (payer, intent) = watch.split_once(':').context("invalid reservation watch")?;
            ensure!(
                payer.len() == 64
                    && intent.len() == 64
                    && payer.bytes().all(|byte| byte.is_ascii_hexdigit())
                    && intent.bytes().all(|byte| byte.is_ascii_hexdigit()),
                "invalid reservation watch"
            );
            Ok((payer, intent))
        })
        .collect()
}

async fn rpc(app: &App, method: &str, query: &[(&str, String)]) -> Result<Value> {
    let response = app
        .client
        .get(format!("{}/{method}", app.rpc))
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

async fn light_block(app: &App, height: u64) -> Result<Value> {
    let at = height.to_string();
    let next = height
        .checked_add(1)
        .context("height overflow")?
        .to_string();
    let commit = rpc(app, "commit", &[("height", at.clone())]).await?;
    let validators = rpc(
        app,
        "validators",
        &[
            ("height", at),
            ("page", "1".into()),
            ("per_page", "100".into()),
        ],
    )
    .await?;
    let next_validators = rpc(
        app,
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
    let status = rpc(app, "status", &[]).await?;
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

async fn application_proof(app: &App, path: &str, key: &str, state_height: u64) -> Result<String> {
    ensure!(
        key.len() == 64 && key.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "invalid proof key"
    );
    let result = rpc(
        app,
        "abci_query",
        &[
            ("path", format!("\"{path}\"")),
            ("data", format!("0x{key}")),
            ("height", state_height.to_string()),
            ("prove", "true".into()),
        ],
    )
    .await?;
    let response = result.get("response").context("missing ABCI response")?;
    let code = response.get("code").and_then(Value::as_u64).unwrap_or(0);
    ensure!(code == 0, "application proof query rejected");
    let encoded = response
        .get("value")
        .and_then(Value::as_str)
        .context("missing application proof")?;
    let proof = STANDARD.decode(encoded)?;
    ensure!(
        !proof.is_empty() && proof.len() <= 65_536,
        "invalid application proof size"
    );
    Ok(hex::encode(proof))
}

async fn serve(
    State(app): State<Arc<App>>,
    Path(account): Path<String>,
    Query(query): Query<HeightQuery>,
) -> Response {
    let result = async {
        ensure!(
            query.height > app.checkpoint_height,
            "requested height must follow checkpoint"
        );
        let checkpoint = light_block(&app, app.checkpoint_height).await?;
        let block = light_block(&app, query.height).await?;
        let proof = application_proof(
            &app,
            "/dainet/reference/account/v1",
            &account,
            query.height - 1,
        )
        .await
        .unwrap_or_default();
        let assignment = application_proof(
            &app,
            "/dainet/reference/assignment/v1",
            &query.policy,
            query.height - 1,
        )
        .await
        .unwrap_or_default();
        let policy = application_proof(
            &app,
            "/dainet/reference/policy/v1",
            &query.policy,
            query.height - 1,
        )
        .await
        .unwrap_or_default();
        let watches = reservation_watches(&query.watches)?;
        let mut views = Vec::with_capacity(watches.len());
        for (payer, intent) in watches {
            if proof.is_empty() || assignment.is_empty() || policy.is_empty() {
                break;
            }
            let Ok(reservation) = application_proof(
                &app,
                "/dainet/reference/reservation/v1",
                intent,
                query.height - 1,
            )
            .await
            else {
                continue;
            };
            views.push(json!({
                "payer":payer,"intent":intent,"policy":query.policy.clone(),
                "account_proof":proof.clone(),"reservation_proof":reservation,
                "assignment_proof":assignment.clone(),"policy_proof":policy.clone()
            }));
        }
        Ok::<_, anyhow::Error>(json!({
            "schema_version":1,
            "checkpoint_light_block":checkpoint,
            "light_block":block,
            "account_proof":proof,
            "assignment_proof":assignment,
            "policy_proof":policy,
            "views":views
        }))
    }
    .await;
    match result {
        Ok(value) => Json(value).into_response(),
        Err(error) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({"error":error.to_string()})),
        )
            .into_response(),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        bail!("usage: dainet-finality-source <loopback-listen> <loopback-comet-rpc> <checkpoint-height>");
    }
    let listen: SocketAddr = args[1].parse().context("invalid listen address")?;
    ensure!(
        listen.ip().is_loopback() && listen.port() != 0,
        "service must bind loopback"
    );
    let rpc_address = dainet_api::consensus::validate_loopback(&args[2])?;
    let checkpoint_height = args[3].parse::<u64>()?;
    ensure!(checkpoint_height > 1, "invalid checkpoint height");
    let app = Arc::new(App {
        client: reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(5))
            .build()?,
        rpc: format!("http://{rpc_address}"),
        checkpoint_height,
    });
    let listener = tokio::net::TcpListener::bind(listen).await?;
    axum::serve(
        listener,
        Router::new()
            .route("/finality/v1/{account}", get(serve))
            .with_state(app),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reservation_watch_binds_distinct_payer_and_intent() {
        let payer = "11".repeat(32);
        let intent = "22".repeat(32);
        assert_eq!(
            reservation_watches(&format!("{payer}:{intent}")).unwrap(),
            vec![(payer.as_str(), intent.as_str())]
        );
        assert!(reservation_watches(&intent).is_err());
        assert!(reservation_watches(&format!("{}:{intent}", "zz".repeat(32))).is_err());
        assert!(reservation_watches(&vec![format!("{payer}:{intent}"); 65].join(",")).is_err());
    }
}
