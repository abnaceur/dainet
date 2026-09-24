use anyhow::{bail, ensure, Context, Result};
use dainet_api::{
    management::{revision, LocalModelEdit, ResourceEdit, VERSION},
    Config,
};
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

async fn operation(path: &Path, action: &str) -> Result<Value> {
    let config = Config::load(path)?;
    match action {
        "web-ui-url" => {
            let gateway = config
                .gateway
                .as_ref()
                .context("local web gateway is not configured")?;
            gateway.validate()?;
            let token_path = config.data_dir.join("api.token");
            let token_file = fs::OpenOptions::new()
                .read(true)
                .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
                .open(&token_path)
                .context("local web gateway is not running")?;
            let metadata = token_file.metadata()?;
            ensure!(
                metadata.is_file()
                    && metadata.uid() == dainet_api::uid()
                    && metadata.mode() & 0o777 == 0o600
                    && metadata.nlink() == 1
                    && metadata.len() == 64,
                "invalid API token file"
            );
            let mut token = String::new();
            token_file.take(65).read_to_string(&mut token)?;
            ensure!(
                token.len() == 64 && token.bytes().all(|byte| byte.is_ascii_hexdigit()),
                "invalid API token"
            );
            Ok(json!({
                "version": 1,
                "url": format!("http://{}/#token={token}", gateway.listen)
            }))
        }
        "public-funding-preview" | "public-funding-submit" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(40001).read_to_end(&mut bytes)?;
            if bytes.len() > 40000 {
                bail!("request_too_large");
            }
            let request: Value = serde_json::from_slice(&bytes)?;
            let fields = request.as_object().context("funding request object")?;
            let expected = if action == "public-funding-preview" {
                &["funding_hex"][..]
            } else {
                &["accept", "funding_hex", "intent", "maximum_debit"][..]
            };
            let mut names = fields.keys().map(String::as_str).collect::<Vec<_>>();
            names.sort_unstable();
            ensure!(names == expected, "invalid funding request fields");
            let funding_hex = fields
                .get("funding_hex")
                .and_then(Value::as_str)
                .context("missing funding")?;
            ensure!(
                !funding_hex.is_empty()
                    && funding_hex.len()
                        <= dainet_settlement::reference_funding::MAX_FUNDING_BYTES * 2
                    && funding_hex.bytes().all(|byte| byte.is_ascii_hexdigit()),
                "invalid funding encoding"
            );
            let data = hex::decode(funding_hex)?;
            if action == "public-funding-preview" {
                let reply = dainet_api::local_store_request(
                    &config,
                    "public_funding_preview",
                    dainet_store::rpc::Request {
                        data,
                        ..Default::default()
                    },
                )
                .await?;
                return Ok(serde_json::from_slice(&reply.data)?);
            }
            ensure!(
                fields.get("accept").and_then(Value::as_bool) == Some(true),
                "funding confirmation required"
            );
            let intent = fields
                .get("intent")
                .and_then(Value::as_str)
                .context("missing confirmed intent")?;
            let maximum_debit = fields
                .get("maximum_debit")
                .and_then(Value::as_u64)
                .context("missing confirmed maximum debit")?;
            let preview = dainet_api::local_store_request(
                &config,
                "public_funding_preview",
                dainet_store::rpc::Request {
                    data: data.clone(),
                    ..Default::default()
                },
            )
            .await?;
            let preview: Value = serde_json::from_slice(&preview.data)?;
            ensure!(
                preview.get("intent").and_then(Value::as_str) == Some(intent)
                    && preview.get("maximum_debit").and_then(Value::as_u64) == Some(maximum_debit),
                "funding changed after confirmation"
            );
            let reply = dainet_api::local_store_request(
                &config,
                "public_fund",
                dainet_store::rpc::Request {
                    data,
                    ..Default::default()
                },
            )
            .await?;
            Ok(json!({
                "version":1,
                "status":"included_not_finalized",
                "intent":intent,
                "maximum_debit":maximum_debit,
                "receipt":serde_json::from_slice::<Value>(&reply.data)?
            }))
        }
        "credits" => {
            let response = dainet_api::request(&config, "management_credits").await?;
            Ok(serde_json::from_slice(
                &response.store.context("missing credit report")?.data,
            )?)
        }
        "snapshot" => {
            let response = dainet_api::request(&config, "management_snapshot").await?;
            let mut value: Value = serde_json::from_slice(
                &response.store.context("missing management response")?.data,
            )?;
            value["saved_revision"] = json!(revision(&config)?);
            value["restart_pending"] = json!(value["saved_revision"] != value["running_revision"]);
            value["saved_resources"] = json!(config.resources);
            value["saved_storage_quota"] = json!(config.storage_quota);
            Ok(value)
        }
        "pause" | "resume" => {
            dainet_api::request(&config, action).await?;
            Ok(json!({"version":VERSION,"paused":action=="pause"}))
        }
        "hardware" => Ok(serde_json::to_value(
            dainet_resource_agent::inventory::inspect().await?,
        )?),
        "resource-preview" | "resource-apply" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(16385).read_to_end(&mut bytes)?;
            if bytes.len() > 16384 {
                bail!("request_too_large");
            }
            let edit: ResourceEdit = serde_json::from_slice(&bytes)?;
            let (updated, plan) = edit.plan(&config)?;
            if action == "resource-preview" {
                return Ok(serde_json::to_value(plan)?);
            }
            if plan.restart_required && !edit.accept_restart {
                bail!("restart_confirmation_required");
            }
            updated.save_if_current(path, &edit.expected_revision)?;
            let (restart_pending, restart_error) = restart_active(path, plan.restart_required);
            Ok(
                json!({"version":VERSION,"saved":true,"revision":plan.updated_revision,"restart_pending":restart_pending,"restart_error":restart_error}),
            )
        }
        "local-model-apply" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(16385).read_to_end(&mut bytes)?;
            if bytes.len() > 16384 {
                bail!("request_too_large");
            }
            let edit: LocalModelEdit = serde_json::from_slice(&bytes)?;
            let next = edit.plan(&config)?;
            let model = dainet_store::manifest::verify(
                &crate::models::manifest_bytes(&config, &edit.root, &[""]).await?,
            )?;
            if model.runtime != "smollm2-135m-instruct-v1" {
                bail!("unsupported local catalog model");
            }
            dainet_store::manifest::execution_artifacts(&model, 0)?;
            dainet_store::verify_artifacts(&config.cache_dir, &model)?;
            next.save_if_current(path, &edit.expected_revision)?;
            let changed = revision(&next)? != edit.expected_revision;
            let (restart_pending, restart_error) = restart_active(path, changed);
            Ok(
                json!({"version":VERSION,"root":edit.root,"local_authorized":true,"network_admitted":false,"restart_pending":restart_pending,"restart_error":restart_error}),
            )
        }
        _ => bail!("unsupported_management_operation"),
    }
}
pub async fn run(path: &Path, action: &str) -> Result<()> {
    match operation(path, action).await {
        Ok(value) => println!("{}", json!({"version":VERSION,"ok":true,"result":value})),
        Err(error) => {
            let detail = error.to_string();
            let code = match detail.as_str() {
                "configuration_changed"
                | "configuration_busy"
                | "unsupported_management_version"
                | "restart_confirmation_required"
                | "request_too_large"
                | "unsupported_management_operation" => detail.as_str(),
                _ => "management_failed",
            };
            println!(
                "{}",
                json!({"version":VERSION,"ok":false,"error":{"code":code,"message":detail}})
            );
            bail!("management operation failed");
        }
    }
    Ok(())
}

fn restart_active(path: &Path, changed: bool) -> (bool, Option<&'static str>) {
    let mut restart_pending = changed;
    let mut restart_error = None;
    if changed && path == Path::new("/etc/dainet/config.toml") && dainet_api::is_root() {
        // Never enable a service that the operator stopped.
        let mut failed = false;
        let mut daemon_restarted = false;
        for service in ["dainet-runtime.service", "dainet.service"] {
            match std::process::Command::new("/usr/bin/systemctl")
                .args(["is-active", "--quiet", service])
                .status()
            {
                Ok(active) if active.success() => {
                    match std::process::Command::new("/usr/bin/systemctl")
                        .args(["restart", service])
                        .status()
                    {
                        Ok(result) if result.success() => {
                            if service == "dainet.service" {
                                daemon_restarted = true;
                            }
                        }
                        _ => failed = true,
                    }
                }
                Ok(_) => {}
                Err(_) => failed = true,
            }
        }
        restart_pending = failed || !daemon_restarted;
        if failed {
            restart_error = Some("configuration_saved_service_restart_failed");
        }
    }
    (restart_pending, restart_error)
}
