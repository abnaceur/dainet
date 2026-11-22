//! Generated storage content and signed local participants for the loopback
//! integration campaign. Registry votes are synthetic fixtures, not ML validation.
//! No independent operators are claimed.
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use dainet_store::{
    manifest::{self, Artifact, Chunk, Manifest},
    Store,
};
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};
fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("catalog-assignment") {
        use prost::Message;
        let args: Vec<_> = std::env::args().collect();
        ensure!(
            args.len() == 5,
            "catalog-assignment GENESIS NEW_OUTPUT POLICY"
        );
        let app =
            dainet_public_application::reference::Application::from_genesis(&fs::read(&args[2])?)?;
        let mut assignment = app.assignment().clone();
        assignment.policy = hex::decode(&args[4])?;
        assignment.runtime = dainet_settlement::service_work::transfer_runtime().to_vec();
        assignment.suite = dainet_settlement::service_work::transfer_suite().to_vec();
        assignment.validate()?;
        use std::io::Write;
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&args[3])?
            .write_all(&assignment.encode_to_vec())?;
        println!(
            "{}",
            serde_json::json!({"assignment":hex::encode(assignment.id()?)})
        );
        return Ok(());
    }
    let base = PathBuf::from(std::env::args().nth(1).context("new fixture directory")?);
    ensure!(!base.exists(), "preserve existing fixture");
    fs::create_dir(&base)?;
    fs::set_permissions(&base, fs::Permissions::from_mode(0o700))?;
    let peers = if std::env::args().any(|a| a == "--extra-peer") {
        13
    } else {
        12
    };
    let mut keys = Vec::new();
    for i in 0..peers {
        let path = base.join(format!("node-{i}"));
        fs::create_dir(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
        keys.push(Identity::load_or_create(&path.join("identity.key"))?);
    }
    let large = std::env::args().any(|a| a == "--large");
    let custody = std::env::args().any(|a| a == "--custody");
    let size = if large { 4 * 1024 * 1024 } else { 70001 };
    let chunk_size = if large { 1024 * 1024 } else { 32768 };
    let data: Vec<_> = (0..size).map(|i| (i % 251) as u8).collect();
    let chunks: Vec<_> = data
        .chunks(chunk_size)
        .map(|b| Chunk {
            hash: manifest::hash("dainet/chunk/v1", b),
            size: b.len() as u64,
        })
        .collect();
    let model = Manifest {
        version: 1,
        name: "funded-transfer-local-fixture".into(),
        model_version: "1".into(),
        source: "generated storage bytes".into(),
        author: "local campaign".into(),
        license: "Apache-2.0".into(),
        architecture: "fixture".into(),
        task: "integrity".into(),
        quantization: "none".into(),
        runtime: "none".into(),
        runtime_version: "1".into(),
        strategies: vec!["whole".into()],
        stage_boundaries: vec![],
        minimum_ram: 0,
        minimum_vram: 0,
        tested_compatibility: "storage only, not ML validation".into(),
        validation_suite: "store-v1".into(),
        chunk_size: chunk_size as u64,
        artifacts: vec![Artifact {
            path: "fixture.bin".into(),
            hash: manifest::hash("dainet/artifact/v1", &data),
            size: data.len() as u64,
            chunks: chunks.clone(),
        }],
        merkle_root: manifest::merkle(&chunks)?,
        total_size: data.len() as u64,
        proposer: keys[1].public_key().to_vec(),
        remote_code: false,
        weight_format: "safetensors".into(),
    };
    let signed = model.clone().sign(&keys[1])?;
    let policy = dainet_registry::Policy {
        network: if custody {
            "controlled-custody-loopback"
        } else {
            "controlled-transfer-loopback"
        }
        .into(),
        proposers: vec![keys[1].node_id()],
        validators: keys[2..6].iter().map(Identity::node_id).collect(),
        quorum: 3,
        allow_validation: true,
    };
    let now = dainet_scheduler::now()?;
    let mut records = vec![dainet_registry::sign(
        &keys[1],
        &policy,
        &model,
        1,
        1,
        now,
        "proposal-v1",
    )?];
    for key in &keys[2..5] {
        records.push(dainet_registry::sign(
            key,
            &policy,
            &model,
            2,
            1,
            now,
            dainet_registry::GPT2_VALIDATION_EVIDENCE,
        )?);
    }
    for i in 0..peers {
        let path = base.join(format!("node-{i}"));
        let mut store = Store::open(&path.join("store"), 16 * 1024 * 1024)?;
        store.add_manifest(&signed)?;
        if i == 1 {
            for (chunk, bytes) in chunks.iter().zip(data.chunks(chunk_size)) {
                for (index, frame) in bytes.chunks(dainet_store::RANGE).enumerate() {
                    store.append(&chunk.hash, (index * dainet_store::RANGE) as u64, frame)?;
                }
            }
        }
        let mut registry =
            dainet_registry::Registry::open(&path.join("registry.sqlite3"), policy.clone())?;
        for record in &records {
            registry.ingest(&model, record, now)?;
        }
        ensure!(
            registry.status(&model, now)?.state == "admitted",
            "fixture admission"
        );
    }
    println!(
        "{}",
        serde_json::json!({"root":model.id()?,"chunks":chunks,"bytes":data.len(),"registry":policy,
        "runtime":hex::encode(if custody { dainet_settlement::custody_work::custody_runtime() } else { dainet_settlement::service_work::transfer_runtime() }),
        "suite":hex::encode(if custody { dainet_settlement::custody_work::custody_suite() } else { dainet_settlement::service_work::transfer_suite() }),
        "custody_runtime":hex::encode(dainet_settlement::custody_work::custody_runtime()),
        "custody_suite":hex::encode(dainet_settlement::custody_work::custody_suite()),
        "identities":keys.iter().map(|k|Ok(serde_json::json!({"node_id":k.node_id(),"peer_id":k.peer_id()?}))).collect::<Result<Vec<_>>>()?})
    );
    Ok(())
}
