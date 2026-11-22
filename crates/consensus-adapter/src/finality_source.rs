//! Bounded construction of independently verifiable finality bundles from a
//! node's loopback-only CometBFT RPC. Transport and trust are deliberately
//! separate: callers still verify every header and application proof.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use dainet_finality_verifier::decode_light_block_json;
use futures::{stream, StreamExt, TryStreamExt};
use prost::Message;
use serde_json::{json, Value};
use std::{collections::BTreeMap, time::Duration};

const MAX_RPC_RESPONSE: usize = 1_048_576;
const MAX_HEADERS: u32 = 32;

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
    pub maximum_headers: u32,
    pub headers_only: bool,
    pub catalog_genesis: Option<[u8; 32]>,
    pub catalog_policies: Vec<[u8; 32]>,
}

// Decode only a bounded routing hint from the source's own ABCI response. This
// deliberately does not authenticate a header or proof and never authorizes work.
#[derive(Clone, PartialEq, Message)]
struct AssignmentHint {
    #[prost(message, optional, tag = "2")]
    leaf: Option<dainet_public_application::proof::Leaf>,
}
fn untrusted_funded_policy(encoded: &str) -> Result<[u8; 32]> {
    ensure!(
        encoded.len() <= 2 * dainet_public_application::reference::proof::MAX_PROOF,
        "assignment routing hint size"
    );
    let bytes = hex::decode(encoded)?;
    let leaf = AssignmentHint::decode(bytes.as_slice())?
        .leaf
        .context("assignment routing leaf")?;
    ensure!(
        leaf.kind == 5,
        "catalog funding needs historical assignment"
    );
    let assignment =
        dainet_settlement::reference_funding::Assignment::decode(leaf.value.as_slice())?;
    assignment.validate_for_rules(8)?;
    ensure!(
        assignment.encode_to_vec() == leaf.value && assignment.id()? == leaf.key,
        "assignment routing hint encoding/key"
    );
    assignment
        .policy
        .as_slice()
        .try_into()
        .context("assignment routing policy")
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

async fn state_proof(source: &Source, kind: &str, key: &[u8; 32], height: u64) -> Result<String> {
    match application_proof(
        source,
        &format!("/dainet/reference/{kind}-state/v1"),
        key,
        height,
    )
    .await
    {
        Ok(proof) => Ok(proof),
        // Older adapters still serve inclusion. A failed/absent query never
        // becomes a zero account or a reservation absence claim.
        Err(_) => {
            application_proof(source, &format!("/dainet/reference/{kind}/v1"), key, height).await
        }
    }
}

pub async fn bundle(rpc_address: &str, checkpoint_height: u64, query: &Query) -> Result<Vec<u8>> {
    ensure!(
        query
            .catalog_genesis
            .is_none_or(|g| !query.headers_only && g.iter().any(|b| *b != 0)),
        "invalid catalog selector"
    );
    ensure!(
        checkpoint_height > 1
            && (if query.headers_only {
                query.height > 0 && query.maximum_headers <= 4 && query.watches.is_empty()
            } else {
                query.height > checkpoint_height
            })
            && (1..=MAX_HEADERS).contains(&query.maximum_headers),
        "invalid finality height"
    );
    ensure!(query.watches.len() <= 64, "too many reservation queries");
    ensure!(
        query.catalog_policies.len() <= 8
            && (query.catalog_policies.is_empty() || query.catalog_genesis.is_some())
            && query
                .catalog_policies
                .iter()
                .all(|p| p.iter().any(|b| *b != 0))
            && query.catalog_policies.windows(2).all(|p| p[0] < p[1]),
        "invalid catalog policy page"
    );
    let rpc_address = dainet_api::consensus::validate_loopback(rpc_address)?;
    let source = Source {
        client: reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(5))
            .build()?,
        rpc: format!("http://{rpc_address}"),
    };
    let status = rpc(&source, "status", &[]).await?;
    let latest = status
        .pointer("/sync_info/latest_block_height")
        .and_then(Value::as_str)
        .context("missing latest block height")?
        .parse::<u64>()?;
    ensure!(
        query.height <= latest,
        "requested finality height unavailable"
    );
    let count = u64::from(query.maximum_headers).min(latest - query.height + 1);
    let blocks = stream::iter(query.height..query.height + count)
        .map(|height| light_block(&source, height))
        .buffered(4)
        .try_collect::<Vec<_>>()
        .await?;
    if query.headers_only {
        let bytes = serde_json::to_vec(&json!({"schema_version":4,"light_blocks":blocks}))?;
        ensure!(
            bytes.len() <= MAX_RPC_RESPONSE,
            "recovery header bundle too large"
        );
        return Ok(bytes);
    }
    let checkpoint = light_block(&source, checkpoint_height).await?;
    let proof_height = query
        .height
        .checked_add(count)
        .and_then(|height| height.checked_sub(2))
        .context("proof height overflow")?;
    let proof = state_proof(&source, "account", &query.account, proof_height)
        .await
        .unwrap_or_default();
    let assignment = application_proof(
        &source,
        "/dainet/reference/assignment/v1",
        &query.policy,
        proof_height,
    )
    .await
    .unwrap_or_default();
    let policy = application_proof(
        &source,
        "/dainet/reference/policy/v1",
        &query.policy,
        proof_height,
    )
    .await
    .unwrap_or_default();
    let mut payer_proofs = BTreeMap::from([(query.account, proof.clone())]);
    let registry = application_proof(
        &source,
        "/dainet/reference/current-registry/v1",
        &query.policy,
        proof_height,
    )
    .await
    .unwrap_or_default();
    let mut views = Vec::with_capacity(query.watches.len());
    for watch in &query.watches {
        if proof.is_empty() || assignment.is_empty() || policy.is_empty() {
            break;
        }
        let Ok(reservation) =
            state_proof(&source, "reservation", &watch.intent, proof_height).await
        else {
            continue;
        };
        if let std::collections::btree_map::Entry::Vacant(entry) = payer_proofs.entry(watch.payer) {
            let Ok(payer_proof) = state_proof(&source, "account", &watch.payer, proof_height).await
            else {
                continue;
            };
            entry.insert(payer_proof);
        }
        let funded_assignment = application_proof(
            &source,
            "/dainet/reference/funded-assignment/v1",
            &watch.intent,
            proof_height,
        )
        .await
        .unwrap_or_else(|_| assignment.clone());
        // Legacy fallback still has to match the authenticated reservation at
        // the consumer; it cannot substitute current authority for old work.
        let (funded_policy, funded_policy_proof) = if query.catalog_genesis.is_some()
            && funded_assignment != assignment
        {
            let Ok(key) = untrusted_funded_policy(&funded_assignment) else {
                continue;
            };
            let Ok(proof) =
                application_proof(&source, "/dainet/reference/policy/v1", &key, proof_height).await
            else {
                continue;
            };
            (key, proof)
        } else {
            (query.policy, policy.clone())
        };
        let mut view = json!({
            "payer":hex::encode(watch.payer),"intent":hex::encode(watch.intent),
            "policy":hex::encode(funded_policy),"account_proof":proof,
            "payer_account_proof":payer_proofs[&watch.payer],
            "reservation_proof":reservation,"assignment_proof":funded_assignment,
            "policy_proof":funded_policy_proof
        });
        let funded_registry = application_proof(
            &source,
            "/dainet/reference/funded-registry/v1",
            &watch.intent,
            proof_height,
        )
        .await
        .unwrap_or_default();
        if !funded_registry.is_empty() {
            view["registry_proof"] = json!(funded_registry);
        }
        views.push(view);
    }
    let mut result = json!({
        "schema_version":3,"checkpoint_light_block":checkpoint,"light_blocks":blocks,
        "account_proof":proof,"assignment_proof":assignment,"policy_proof":policy,"views":views
    });
    // Omit the additive field on legacy applications, including for older
    // consumers that reject unknown fields. Consumers still verify its scope.
    if !registry.is_empty() {
        result["registry_proof"] = json!(registry);
    }
    if let Some(genesis) = &query.catalog_genesis {
        let catalog = application_proof(
            &source,
            "/dainet/reference/catalog/v1",
            genesis,
            proof_height,
        )
        .await?;
        result["schema_version"] = json!(5);
        result["catalog_proof"] = json!(catalog);
        let mut slots = Vec::with_capacity(query.catalog_policies.len());
        for chunk in query.catalog_policies.chunks(4) {
            let mut pending = futures::stream::FuturesOrdered::new();
            for key in chunk {
                let source = &source;
                let assignment = &assignment;
                let policy = &policy;
                let registry = &registry;
                pending.push_back(async move {
                    if *key == query.policy {
                        Ok(json!({"policy":hex::encode(key),"assignment_proof":assignment,"policy_proof":policy,"registry_proof":registry}))
                    } else {
                        catalog_slot(source, key, proof_height).await
                    }
                });
            }
            while let Some(slot) = pending.next().await {
                slots.push(slot?);
            }
        }
        result["catalog_slots"] = json!(slots);
    }
    let bytes = serde_json::to_vec(&result)?;
    ensure!(
        bytes.len() <= MAX_RPC_RESPONSE,
        "finality bundle exceeds bound"
    );
    Ok(bytes)
}

async fn catalog_slot(source: &Source, key: &[u8; 32], height: u64) -> Result<Value> {
    let assignment =
        application_proof(source, "/dainet/reference/assignment/v1", key, height).await?;
    let policy = application_proof(source, "/dainet/reference/policy/v1", key, height).await?;
    let registry = application_proof(source, "/dainet/reference/current-registry/v1", key, height)
        .await
        .unwrap_or_default();
    Ok(
        json!({"policy":hex::encode(key),"assignment_proof":assignment,"policy_proof":policy,"registry_proof":registry}),
    )
}
