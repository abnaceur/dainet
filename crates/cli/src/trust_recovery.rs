//! Local management facade. Only the root helper can approve broker trust.
use anyhow::{ensure, Context, Result};
use dainet_api::{management::RecoveryEdit, Config};
use dainet_protocol::runtime::{Event, RecoveryControl, Request};
use prost::Message;
use serde_json::{json, Value};
use std::{io::Read, path::Path, time::Duration};
async fn node(config: &Config, action: &str, data: Vec<u8>) -> Result<Value> {
    let reply = dainet_api::local_store_request_timeout(
        config,
        action,
        dainet_store::rpc::Request {
            data,
            ..Default::default()
        },
        Duration::from_secs(45),
    )
    .await?;
    Ok(serde_json::from_slice(&reply.data)?)
}
async fn broker(config: &Config, request: RecoveryControl) -> Result<Value> {
    ensure!(
        request.profile_fingerprint
            == *config
                .trusted_profile_fingerprint
                .as_ref()
                .context("profile pin missing")?,
        "broker recovery scope"
    );
    tokio::time::timeout(Duration::from_secs(10), async {
        let mut stream = tokio::net::UnixStream::connect("/run/dainet-runtime/broker.sock").await?;
        dainet_api::write_message(
            &mut stream,
            &Request {
                version: 1,
                purpose: 5,
                certificate: request.encode_to_vec(),
                ..Default::default()
            },
        )
        .await?;
        let reply: Event = dainet_api::read_message(&mut stream).await?;
        ensure!(
            reply
                == Event {
                    version: 1,
                    kind: 4,
                    text: reply.text.clone(),
                    ..Default::default()
                },
            "broker recovery rejected: {}",
            reply.error
        );
        let result: Value = serde_json::from_str(&reply.text)?;
        ensure!(
            result["profile_fingerprint"] == request.profile_fingerprint,
            "broker recovery response scope"
        );
        Ok(result)
    })
    .await
    .context("broker recovery timeout")?
}
pub async fn operation(path: &Path, config: &Config, action: &str) -> Result<Value> {
    let system = path == Path::new("/etc/dainet/config.toml");
    let mut control = RecoveryControl {
        profile_fingerprint: config
            .trusted_profile_fingerprint
            .clone()
            .context("public profile required")?,
        ..Default::default()
    };
    let mut bytes = Vec::new();
    if action != "recovery-status" {
        std::io::stdin().take(4097).read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 4096, "recovery request size");
    }
    if action == "recovery-status" {
        let state = node(config, "public_recovery_status", vec![]).await?;
        let broker = if system {
            broker(config, control).await?
        } else {
            json!({"state":"not_configured"})
        };
        return Ok(json!({"node":state,"broker":broker}));
    }
    if action == "recovery-discard" {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Discard {
            node_id: String,
            broker_id: String,
            accept: bool,
        }
        let edit: Discard = serde_json::from_slice(&bytes)?;
        ensure!(edit.accept, "recovery discard confirmation required");
        ensure!(
            !edit.node_id.is_empty() || !edit.broker_id.is_empty(),
            "no recovery selected"
        );
        if !edit.broker_id.is_empty() {
            ensure!(
                system && dainet_api::is_root(),
                "broker recovery discard requires system administrator"
            );
            control.action = 5;
            control.id = hex::decode(edit.broker_id)?;
            broker(config, control).await?;
        }
        if !edit.node_id.is_empty() {
            node(
                config,
                "public_recovery_discard",
                serde_json::to_vec(&json!({"id":edit.node_id,"accept":true}))?,
            )
            .await?;
        }
        return Ok(json!({"discarded":true}));
    }
    ensure!(
        matches!(action, "recovery-preview" | "recovery-apply"),
        "unknown recovery action"
    );
    let edit: RecoveryEdit = serde_json::from_slice(&bytes)?;
    let apply = action == "recovery-apply";
    edit.validate(config, apply)?;
    if !apply {
        let mut plan = node(config, "public_recovery_preview", bytes).await?;
        plan["broker"] = if system {
            broker(config, control).await?
        } else {
            json!({"state":"not_configured"})
        };
        ensure!(
            plan["node_recovery_required"] == true || plan["broker"]["state"] == "expired",
            "node and broker trust are current; recovery not applicable"
        );
        if plan["broker"]["state"] == "expired" {
            ensure!(
                edit.target_height > plan["broker"]["height"].as_u64().context("broker height")?,
                "target must follow broker head"
            );
        }
        return Ok(plan);
    }
    if system {
        ensure!(
            dainet_api::is_root(),
            "system recovery requires administrator approval"
        );
        let state = broker(config, control.clone()).await?;
        if state["state"] == "expired" {
            ensure!(
                edit.broker_origin_height > 0
                    && state["height"] == edit.broker_origin_height
                    && state["hash"] == edit.broker_origin_hash,
                "broker recovery preview changed"
            );
            control.action = 1;
            control.origin_height = edit.broker_origin_height;
            control.origin_hash = hex::decode(&edit.broker_origin_hash)?;
            control.target_height = edit.target_height;
            control.target_hash = hex::decode(&edit.target_hash)?;
            broker(config, control).await?;
        } else {
            ensure!(
                state["state"] == "current"
                    && (edit.broker_origin_height == 0
                        || (state["height"] == edit.target_height
                            && state["hash"] == edit.target_hash)),
                "broker recovery state changed"
            );
        }
    } else {
        ensure!(
            edit.broker_origin_height == 0,
            "custom node cannot approve system broker"
        );
    }
    // A failed call leaves the root-approved broker recovery separately visible
    // in status. It never grants the node authority without this approval.
    node(config, "public_recovery_approve", bytes).await
}
