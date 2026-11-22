use anyhow::{bail, ensure, Context, Result};
use dainet_api::{
    management::{
        revision, LocalModelEdit, NetworkJoinEdit, PublicPricingEdit, ResourceEdit, SharingEdit,
        VERSION,
    },
    Config,
};
use serde_json::{json, Value};
use std::{fs, io::Read, path::Path};

async fn operation(path: &Path, action: &str) -> Result<Value> {
    let config = Config::load(path)?;
    match action {
        "gpu-preview" | "gpu-apply" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(2049).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 2048, "GPU request too large");
            let edit: dainet_api::management::GpuEdit = serde_json::from_slice(&bytes)?;
            let inventory = dainet_resource_agent::inventory::inspect().await?;
            let updated = edit.plan(&config, &inventory)?;
            let next_revision = revision(&updated)?;
            let changed = next_revision != edit.expected_revision;
            let mut result = json!({"version":VERSION,"revision":edit.expected_revision,"updated_revision":next_revision,"selected":edit.selected,"restart_required":changed,"whole_device":true,"temperature_limit_c":updated.resources.max_gpu_temperature_c,"system_ram_bytes":updated.resources.ram_bytes});
            if action == "gpu-apply" {
                ensure!(
                    !changed || edit.accept_restart,
                    "GPU allocation restart confirmation required"
                );
                updated.save_if_current(path, &edit.expected_revision)?;
                let (pending, error) = restart_active(path, changed);
                result["saved"] = json!(true);
                result["restart_pending"] = json!(pending);
                result["restart_error"] = json!(error);
            }
            Ok(result)
        }
        "recovery-preview" | "recovery-apply" | "recovery-status" | "recovery-discard" => {
            crate::trust_recovery::operation(path, &config, action).await
        }
        "public-model-preview" => crate::public_models::preview(&config, None).await,
        "public-model-catalog" => crate::public_models::list(&config).await,
        "public-model-select" => {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Selection {
                assignment: String,
            }
            let mut bytes = Vec::new();
            std::io::stdin().take(257).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 256, "model selection size");
            let selected: Selection = serde_json::from_slice(&bytes)?;
            ensure!(selected.assignment.len() == 64, "model assignment length");
            crate::public_models::preview(&config, Some(&selected.assignment)).await
        }
        "web-ui-url" => {
            let reply = dainet_api::request(&config, "management_web_ui_url").await?;
            Ok(serde_json::from_slice(
                &reply.store.context("missing web URL response")?.data,
            )?)
        }
        "public-requests" => {
            let reply = dainet_api::request(&config, "public_requests").await?;
            Ok(serde_json::from_slice(
                &reply.store.context("public requests response")?.data,
            )?)
        }
        "public-request-status" => {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Query {
                intent: String,
            }
            let mut bytes = Vec::new();
            std::io::stdin().take(257).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 256, "request_too_large");
            let query: Query = serde_json::from_slice(&bytes)?;
            let intent = hex::decode(query.intent)?;
            ensure!(intent.len() == 32, "invalid public intent");
            let reply = dainet_api::local_store_request(
                &config,
                "public_request_status",
                dainet_store::rpc::Request {
                    data: intent,
                    ..Default::default()
                },
            )
            .await?;
            Ok(serde_json::from_slice(&reply.data)?)
        }
        "public-pipeline-preview"
        | "public-pipeline-approve"
        | "public-pipeline-list"
        | "public-pipeline-status"
        | "public-pipeline-stop" => {
            let mut bytes = Vec::new();
            if action == "public-pipeline-list" {
                bytes.extend_from_slice(b"{}");
            } else {
                std::io::stdin().take(16385).read_to_end(&mut bytes)?;
            }
            ensure!(bytes.len() <= 16384, "pipeline request too large");
            let reply = dainet_api::local_store_request_timeout(
                &config,
                &action.replace('-', "_"),
                dainet_store::rpc::Request {
                    data: bytes,
                    ..Default::default()
                },
                std::time::Duration::from_secs(45),
            )
            .await?;
            Ok(serde_json::from_slice(&reply.data)?)
        }
        "public-replica-preview"
        | "public-replica-approve"
        | "public-replica-stop"
        | "public-replica-status"
        | "public-replica-list" => {
            let mut bytes = Vec::new();
            if action != "public-replica-list" {
                std::io::stdin().take(8193).read_to_end(&mut bytes)?;
            }
            ensure!(bytes.len() <= 8192, "replica request too large");
            let reply = dainet_api::local_store_request_timeout(
                &config,
                &action.replace('-', "_"),
                dainet_store::rpc::Request {
                    data: bytes,
                    ..Default::default()
                },
                std::time::Duration::from_secs(45),
            )
            .await?;
            Ok(serde_json::from_slice(&reply.data)?)
        }
        "public-quote"
        | "public-quote-submit"
        | "public-transfer-quote"
        | "public-validation-quote"
        | "public-validation-submit"
        | "public-custody-quote"
        | "public-custody-submit"
        | "public-transfer-submit"
        | "public-cancel" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(55001).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 55_000, "request_too_large");
            let (command, data) = if action == "public-cancel" {
                #[derive(serde::Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Cancellation {
                    intent: String,
                    accept: bool,
                }
                let request: Cancellation = serde_json::from_slice(&bytes)?;
                ensure!(
                    request.accept && request.intent.len() == 64,
                    "confirmed cancellation required"
                );
                ("public_cancel", hex::decode(request.intent)?)
            } else if action == "public-validation-submit" {
                ("public_validation_submit", bytes)
            } else if action == "public-validation-quote" {
                ("public_validation_quote", bytes)
            } else if action == "public-custody-submit" {
                ("public_custody_submit", bytes)
            } else if action == "public-custody-quote" {
                ("public_custody_quote", bytes)
            } else if action == "public-transfer-quote" {
                ("public_transfer_quote", bytes)
            } else if action == "public-transfer-submit" {
                ("public_transfer_submit", bytes)
            } else if action == "public-quote" {
                ("public_quote", bytes)
            } else {
                ("public_quote_submit", bytes)
            };
            let reply = dainet_api::local_store_request_timeout(
                &config,
                command,
                dainet_store::rpc::Request {
                    data,
                    ..Default::default()
                },
                std::time::Duration::from_secs(45),
            )
            .await?;
            Ok(serde_json::from_slice(&reply.data)?)
        }
        "storage-sharing-preview"
        | "storage-sharing-apply"
        | "public-cache-preview"
        | "public-cache-apply" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(4097).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 4096, "request_too_large");
            let (updated, expected_revision, accept_restart) = if action
                .starts_with("storage-sharing")
            {
                let edit: dainet_api::management::StorageSharingEdit =
                    serde_json::from_slice(&bytes)?;
                (
                    edit.plan(&config)?,
                    edit.expected_revision,
                    edit.accept_restart,
                )
            } else {
                let edit: dainet_api::management::PublicCacheEdit = serde_json::from_slice(&bytes)?;
                (
                    edit.plan(&config)?,
                    edit.expected_revision,
                    edit.accept_restart,
                )
            };
            let next_revision = revision(&updated)?;
            let changed = next_revision != expected_revision;
            let mut result = json!({"version":VERSION,"revision":expected_revision,"updated_revision":next_revision,
                "restart_required":changed,"storage_serving":updated.network.as_ref().is_some_and(|n| n.serve_storage),
                "cache_repair":updated.replication,"spends_credits":false,"creates_credits":false});
            if action.ends_with("preview") {
                return Ok(result);
            }
            ensure!(!changed || accept_restart, "restart_confirmation_required");
            updated.save_if_current(path, &expected_revision)?;
            let (pending, error) = restart_active(path, changed);
            result["saved"] = json!(true);
            result["revision"] = json!(next_revision);
            result["restart_pending"] = json!(pending);
            result["restart_error"] = json!(error);
            Ok(result)
        }
        "public-transfer-pricing-preview" | "public-transfer-pricing-apply" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(2049).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 2048, "request_too_large");
            let edit: dainet_api::management::TransferPricingEdit = serde_json::from_slice(&bytes)?;
            let updated = edit.plan(&config)?;
            let updated_revision = revision(&updated)?;
            let changed = updated_revision != edit.expected_revision;
            if action.ends_with("preview") {
                return Ok(
                    json!({"version":VERSION,"pricing":updated.public_transfer_pricing,"revision":edit.expected_revision,"updated_revision":updated_revision,"restart_required":changed}),
                );
            }
            ensure!(
                !changed || edit.accept_restart,
                "restart_confirmation_required"
            );
            updated.save_if_current(path, &edit.expected_revision)?;
            let (restart_pending, restart_error) = restart_active(path, changed);
            Ok(
                json!({"version":VERSION,"saved":true,"pricing":updated.public_transfer_pricing,"revision":updated_revision,"restart_pending":restart_pending,"restart_error":restart_error}),
            )
        }
        "public-custody-pricing-preview" | "public-custody-pricing-apply" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(2049).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 2048, "request_too_large");
            let edit: dainet_api::management::CustodyPricingEdit = serde_json::from_slice(&bytes)?;
            let updated = edit.plan(&config)?;
            let updated_revision = revision(&updated)?;
            let changed = updated_revision != edit.expected_revision;
            if action.ends_with("preview") {
                return Ok(
                    json!({"version":VERSION,"pricing":updated.public_custody_pricing,"revision":edit.expected_revision,"updated_revision":updated_revision,"restart_required":changed}),
                );
            }
            ensure!(
                !changed || edit.accept_restart,
                "restart_confirmation_required"
            );
            updated.save_if_current(path, &edit.expected_revision)?;
            let (restart_pending, restart_error) = restart_active(path, changed);
            Ok(
                json!({"version":VERSION,"saved":true,"pricing":updated.public_custody_pricing,"revision":updated_revision,"restart_pending":restart_pending,"restart_error":restart_error}),
            )
        }
        "public-validation-consent-preview" | "public-validation-consent-apply" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(2049).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 2048, "request_too_large");
            let edit: dainet_api::management::ValidationConsentEdit =
                serde_json::from_slice(&bytes)?;
            let updated = edit.plan(&config)?;
            let updated_revision = revision(&updated)?;
            let changed = updated_revision != edit.expected_revision;
            let mut result = json!({"version":VERSION,"enabled":updated.registry.as_ref().is_some_and(|p|p.allow_validation),
                "revision":edit.expected_revision,"updated_revision":updated_revision,"restart_required":changed,
                "grants_registry_votes":false,"enables_sharing":false});
            if action.ends_with("preview") {
                return Ok(result);
            }
            ensure!(
                !changed || edit.accept_restart,
                "restart_confirmation_required"
            );
            updated.save_if_current(path, &edit.expected_revision)?;
            let (pending, error) = restart_active(path, changed);
            result["saved"] = json!(true);
            result["revision"] = json!(updated_revision);
            result["restart_pending"] = json!(pending);
            result["restart_error"] = json!(error);
            Ok(result)
        }
        "public-validation-pricing-preview" | "public-validation-pricing-apply" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(2049).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 2048, "request_too_large");
            let edit: dainet_api::management::ValidationPricingEdit =
                serde_json::from_slice(&bytes)?;
            let updated = edit.plan(&config)?;
            let updated_revision = revision(&updated)?;
            let changed = updated_revision != edit.expected_revision;
            if action.ends_with("preview") {
                return Ok(
                    json!({"version":VERSION,"pricing":updated.public_validation_pricing,"revision":edit.expected_revision,"updated_revision":updated_revision,"restart_required":changed}),
                );
            }
            ensure!(
                !changed || edit.accept_restart,
                "restart_confirmation_required"
            );
            updated.save_if_current(path, &edit.expected_revision)?;
            let (restart_pending, restart_error) = restart_active(path, changed);
            Ok(
                json!({"version":VERSION,"saved":true,"pricing":updated.public_validation_pricing,"revision":updated_revision,"restart_pending":restart_pending,"restart_error":restart_error}),
            )
        }
        "public-pipeline-pricing-preview" | "public-pipeline-pricing-apply" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(2049).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 2048, "request_too_large");
            let edit: dainet_api::management::PipelinePricingEdit = serde_json::from_slice(&bytes)?;
            let updated = edit.plan(&config)?;
            let updated_revision = revision(&updated)?;
            let changed = updated_revision != edit.expected_revision;
            if action.ends_with("preview") {
                return Ok(
                    json!({"version":VERSION,"pricing":updated.public_pipeline_pricing,"revision":edit.expected_revision,"updated_revision":updated_revision,"restart_required":changed}),
                );
            }
            ensure!(
                !changed || edit.accept_restart,
                "restart_confirmation_required"
            );
            updated.save_if_current(path, &edit.expected_revision)?;
            let (restart_pending, restart_error) = restart_active(path, changed);
            Ok(
                json!({"version":VERSION,"saved":true,"pricing":updated.public_pipeline_pricing,"revision":updated_revision,"restart_pending":restart_pending,"restart_error":restart_error}),
            )
        }
        "public-pricing-preview" | "public-pricing-apply" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(2049).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 2048, "request_too_large");
            let edit: PublicPricingEdit = serde_json::from_slice(&bytes)?;
            let updated = edit.plan(&config)?;
            let updated_revision = revision(&updated)?;
            let changed = updated_revision != edit.expected_revision;
            if action == "public-pricing-preview" {
                return Ok(
                    json!({"version":VERSION,"pricing":updated.public_pricing,"revision":edit.expected_revision,"updated_revision":updated_revision,"restart_required":changed}),
                );
            }
            ensure!(
                !changed || edit.accept_restart,
                "restart_confirmation_required"
            );
            updated.save_if_current(path, &edit.expected_revision)?;
            let (restart_pending, restart_error) = restart_active(path, changed);
            Ok(
                json!({"version":VERSION,"saved":true,"pricing":updated.public_pricing,"revision":updated_revision,"restart_pending":restart_pending,"restart_error":restart_error}),
            )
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
                "status":"submitted_not_finalized",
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
            value["saved_sharing"] = json!(config.sharing);
            value["saved_public_pricing"] = json!(config.public_pricing);
            value["saved_public_transfer_pricing"] = json!(config.public_transfer_pricing);
            value["saved_public_custody_pricing"] = json!(config.public_custody_pricing);
            value["saved_public_validation_pricing"] = json!(config.public_validation_pricing);
            value["saved_public_pipeline_pricing"] = json!(config.public_pipeline_pricing);
            value["saved_validation_consent"] =
                json!(config.registry.as_ref().is_some_and(|p| p.allow_validation));
            value["saved_storage_serving"] =
                json!(config.network.as_ref().is_some_and(|n| n.serve_storage));
            value["saved_cache_repair"] = json!(config.replication);
            value["network_join_available"] = json!(
                config.mode == "private" && config.network.is_none() && config.registry.is_none()
            );
            Ok(value)
        }
        "pause" | "resume" => {
            dainet_api::request(&config, action).await?;
            Ok(json!({"version":VERSION,"paused":action=="pause"}))
        }
        "hardware" => Ok(serde_json::to_value(
            dainet_resource_agent::inventory::inspect().await?,
        )?),
        "network-join-preview" | "network-join-apply" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(32769).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 32768, "request_too_large");
            let edit: NetworkJoinEdit = serde_json::from_slice(&bytes)?;
            let updated = edit.plan(&config)?;
            if !edit.profile.invited_nodes.is_empty() {
                let response = dainet_api::request(&config, "management_snapshot").await?;
                let snapshot: Value = serde_json::from_slice(
                    &response.store.context("missing management response")?.data,
                )?;
                let local = snapshot["node_id"]
                    .as_str()
                    .context("missing local identity")?;
                ensure!(
                    edit.profile.invited_nodes.iter().any(|node| node == local),
                    "this node has no invitation in the pinned profile"
                );
            }
            // A removed configuration is not permission to abandon an old pin.
            for name in [
                "public-finality.sqlite3",
                "public-finality.sqlite3-wal",
                "public-finality.sqlite3-shm",
                "public-finality.json",
                "public-finality-status.json",
                "public-submission.json",
                "public-finality-watch.json",
            ] {
                match fs::symlink_metadata(config.data_dir.join(name)) {
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error.into()),
                    Ok(_) => bail!(
                        "existing public state requires authenticated recovery, not first join"
                    ),
                }
            }
            let updated_revision = revision(&updated)?;
            if action == "network-join-preview" {
                return Ok(
                    json!({"version":VERSION,"revision":edit.expected_revision,"updated_revision":updated_revision,"network_id":edit.profile.network_id,"profile_fingerprint":edit.expected_fingerprint,"checkpoint_height":edit.profile.checkpoint_height,"finality_peers":edit.profile.finality_peers,"bootstrap":edit.profile.bootstrap,"relays":edit.profile.relays,"restart_required":true,"sharing":false,"production_enabled":updated.production_enabled,"mode":updated.mode}),
                );
            }
            ensure!(edit.accept_restart, "restart_confirmation_required");
            updated.save_if_current(path, &edit.expected_revision)?;
            let (restart_pending, restart_error) = restart_active(path, true);
            Ok(
                json!({"version":VERSION,"saved":true,"revision":updated_revision,"restart_pending":restart_pending,"restart_error":restart_error,"sharing":false,"production_enabled":updated.production_enabled,"mode":updated.mode}),
            )
        }
        "sharing-preview" | "sharing-apply" => {
            let mut bytes = Vec::new();
            std::io::stdin().take(2049).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 2048, "request_too_large");
            let edit: SharingEdit = serde_json::from_slice(&bytes)?;
            let updated = edit.plan(&config)?;
            let updated_revision = revision(&updated)?;
            let changed = updated_revision != edit.expected_revision;
            if action == "sharing-preview" {
                return Ok(
                    json!({"version":VERSION,"enabled":updated.sharing,"revision":edit.expected_revision,"updated_revision":updated_revision,"restart_required":changed,"mode":updated.mode}),
                );
            }
            ensure!(
                !changed || edit.accept_restart,
                "restart_confirmation_required"
            );
            updated.save_if_current(path, &edit.expected_revision)?;
            let (restart_pending, restart_error) = restart_active(path, changed);
            Ok(
                json!({"version":VERSION,"saved":true,"enabled":updated.sharing,"revision":updated_revision,"restart_pending":restart_pending,"restart_error":restart_error}),
            )
        }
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
