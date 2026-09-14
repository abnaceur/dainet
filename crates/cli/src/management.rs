use anyhow::{bail, Context, Result};
use dainet_api::{
    management::{revision, LocalModelEdit, ResourceEdit, VERSION},
    Config,
};
use serde_json::{json, Value};
use std::{io::Read, path::Path};

async fn operation(path: &Path, action: &str) -> Result<Value> {
    let config = Config::load(path)?;
    match action {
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
