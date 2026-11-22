//! Read-only catalog projection. Peer metadata is checked against the exact
//! governed content identity before any desktop download is offered.
use anyhow::{ensure, Context, Result};
use dainet_api::Config;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Deserialize, Serialize)]
struct Catalog {
    version: u32,
    #[serde(default)]
    service: String,
    root: String,
    providers: Vec<String>,
    assignment: String,
    profile_fingerprint: String,
    runtime_commitment: String,
    suite_commitment: String,
    finalized_height: u64,
}
async fn catalog(config: &Config) -> Result<Vec<Catalog>> {
    let reply = dainet_api::request(config, "management_public_model_catalog").await?;
    let raw: Value = serde_json::from_slice(&reply.store.context("catalog response")?.data)?;
    let values: Vec<Catalog> = if raw["version"] == 1 {
        vec![serde_json::from_value(raw)?]
    } else {
        ensure!(raw["version"] == 2, "catalog response version");
        serde_json::from_value(raw["models"].clone())?
    };
    ensure!(values.len() <= 64, "catalog count");
    let mut assignments = std::collections::BTreeSet::new();
    for value in &values {
        ensure!(
            value.version == 1
                && value.providers.len() <= 8
                && assignments.insert(value.assignment.clone()),
            "catalog response bounds/duplicates"
        );
        dainet_store::manifest::validate_hash(&value.root)?;
        for key in [&value.assignment, &value.profile_fingerprint] {
            ensure!(
                key.len() == 64
                    && key
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "catalog commitment"
            );
        }
    }
    Ok(values)
}
pub async fn list(config: &Config) -> Result<Value> {
    Ok(json!({"version":1,"models":catalog(config).await?}))
}
fn select(mut models: Vec<Catalog>, assignment: Option<&str>) -> Result<Catalog> {
    if let Some(id) = assignment {
        models
            .into_iter()
            .find(|m| m.assignment == id)
            .context("selected current assignment unavailable")
    } else {
        ensure!(
            models.len() == 1,
            "select an assignment from public-model-catalog first"
        );
        Ok(models.remove(0))
    }
}
pub async fn preview(config: &Config, assignment: Option<&str>) -> Result<Value> {
    let before = select(catalog(config).await?, assignment)?;
    let peers: Vec<_> = std::iter::once("")
        .chain(before.providers.iter().map(String::as_str))
        .collect();
    let bytes = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        crate::models::manifest_bytes(config, &before.root, &peers),
    )
    .await??;
    let model = dainet_store::manifest::verify(&bytes)?;
    ensure!(
        model.id()? == before.root,
        "manifest differs from governed model"
    );
    let after = select(catalog(config).await?, Some(&before.assignment))?;
    ensure!(
        before.root == after.root
            && before.assignment == after.assignment
            && before.profile_fingerprint == after.profile_fingerprint,
        "model policy changed during preview; refresh the catalog"
    );
    Ok(
        json!({"version":1,"root":after.root,"assignment":after.assignment,
        "profile_fingerprint":after.profile_fingerprint,"providers":after.providers,
        "finalized_height":after.finalized_height,"runtime_commitment":after.runtime_commitment,
        "suite_commitment":after.suite_commitment,"name":model.name,"license":model.license,
        "total_size":model.total_size,"minimum_ram":model.minimum_ram,"minimum_vram":model.minimum_vram,
        "runtime":model.runtime,"tested_compatibility":model.tested_compatibility,
        "download_charge":0,"execution_authorized":false}),
    )
}
