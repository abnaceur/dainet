use super::*;
use manifest::{Artifact, Manifest};
use prost::Message;
fn fixture() -> (Vec<u8>, Vec<u8>) {
    let bytes: Vec<u8> = (0..9000).map(|i| (i % 251) as u8).collect();
    let chunks: Vec<_> = bytes
        .chunks(4096)
        .map(|b| Chunk {
            hash: manifest::hash("dainet/chunk/v1", b),
            size: b.len() as u64,
        })
        .collect();
    let m = Manifest {
        version: 1,
        name: "integrity-fixture".into(),
        model_version: "1".into(),
        source: "project generated fixture".into(),
        author: "dainet tests".into(),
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
        tested_compatibility: "integrity fixture only; not executable".into(),
        validation_suite: "store-v1".into(),
        chunk_size: 4096,
        artifacts: vec![Artifact {
            path: "weights.safetensors".into(),
            hash: manifest::hash("dainet/artifact/v1", &bytes),
            size: bytes.len() as u64,
            chunks: chunks.clone(),
        }],
        merkle_root: manifest::merkle(&chunks).unwrap(),
        total_size: bytes.len() as u64,
        proposer: vec![],
        remote_code: false,
        weight_format: "safetensors".into(),
    };
    (
        m.sign(&dainet_identity::Identity::generate()).unwrap(),
        bytes,
    )
}
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!(
            "dainet-store-test-{}",
            hex::encode(rand::random::<[u8; 16]>())
        )))
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn canonical_manifest_identity_signature_and_merkle_integrity() {
    let (signed, _) = fixture();
    let model = manifest::verify(&signed).unwrap();
    assert_eq!(
        model.id().unwrap(),
        manifest::verify(&signed).unwrap().id().unwrap()
    );
    let mut bad = signed.clone();
    bad.extend_from_slice(&[0xf8, 0x07, 1]);
    assert!(manifest::verify(&bad).is_err());
    let mut envelope = manifest::SignedManifest::decode(signed.as_slice()).unwrap();
    envelope.signature[0] ^= 1;
    assert!(manifest::verify(&envelope.encode_to_vec()).is_err());
    let mut changed = model.clone();
    changed.name = "changed".into();
    assert_ne!(model.id().unwrap(), changed.id().unwrap());
    changed.artifacts[0].chunks[0].size -= 1;
    assert!(changed.validate().is_err());
    changed = model.clone();
    changed.artifacts[0].path = "../escape".into();
    assert!(changed.validate().is_err());
    changed = model.clone();
    changed.merkle_root = manifest::hash("wrong", b"");
    assert!(changed.validate().is_err());
    let mut chunks = model.chunks();
    chunks.reverse();
    assert_ne!(manifest::merkle(&chunks).unwrap(), model.merkle_root);
}
#[test]
fn resume_corruption_quota_and_protected_gc() {
    let dir = Directory::new();
    let (signed, bytes) = fixture();
    let model = manifest::verify(&signed).unwrap();
    let mut store = Store::open(&dir.0, 100000).unwrap();
    let root = store.add_manifest(&signed).unwrap();
    let first = &model.chunks()[0];
    assert!(store.range(&first.hash, 0).is_err());
    store.append(&first.hash, 0, &bytes[..1000]).unwrap();
    drop(store);
    let mut store = Store::open(&dir.0, 100000).unwrap();
    assert_eq!(store.offset(&first.hash).unwrap(), 1000);
    assert!(store.append(&first.hash, 0, &bytes[..1000]).is_err());
    let corrupt = vec![0; 3096];
    assert!(store.append(&first.hash, 1000, &corrupt).is_err());
    assert_eq!(store.offset(&first.hash).unwrap(), 0);
    assert!(store.inventory(&root).unwrap().is_empty());
    // A full partial left before publication is synchronized and verified on recovery.
    fs::write(store.path("partial", &first.hash).unwrap(), &bytes[..4096]).unwrap();
    assert_eq!(store.offset(&first.hash).unwrap(), 4096);
    assert!(store.valid_chunk(&first.hash).unwrap());
    store.gc(0).unwrap();
    store.append(&first.hash, 0, &bytes[..4096]).unwrap();
    assert_eq!(store.range(&first.hash, 0).unwrap(), bytes[..4096]);
    store.pin(&root, true).unwrap();
    assert!(store.gc(10).unwrap().is_empty());
    store.pin(&root, false).unwrap();
    store
        .lease(&root, &manifest::hash("lease", b"a"), 20, 10)
        .unwrap();
    assert!(store.gc(19).unwrap().is_empty());
    assert_eq!(store.gc(20).unwrap(), vec![first.hash.clone()]);
    assert!(store.inventory(&root).unwrap().is_empty());
    store.append(&first.hash, 0, &bytes[..4096]).unwrap();
    fs::write(
        store.path("chunks", &first.hash).unwrap(),
        b"disk corruption",
    )
    .unwrap();
    assert!(store.inventory(&root).unwrap().is_empty());
    drop(store);
    let mut store = Store::open(&dir.0, 2000).unwrap();
    assert!(store.offset(&model.chunks()[1].hash).is_err());
}

#[test]
fn inventory_pages_bound_verification_work() {
    let dir = Directory::new();
    let (signed, _) = fixture();
    let mut model = manifest::verify(&signed).unwrap();
    model.chunk_size = manifest::MAX_CHUNK;
    let chunks = vec![
        Chunk {
            hash: manifest::hash("dainet/chunk/v1", b"missing-a"),
            size: manifest::MAX_CHUNK,
        },
        Chunk {
            hash: manifest::hash("dainet/chunk/v1", b"missing-b"),
            size: manifest::MAX_CHUNK,
        },
    ];
    model.artifacts[0].chunks = chunks.clone();
    model.artifacts[0].size = 2 * manifest::MAX_CHUNK;
    model.total_size = model.artifacts[0].size;
    model.merkle_root = manifest::merkle(&chunks).unwrap();
    let signed = model.sign(&dainet_identity::Identity::generate()).unwrap();
    let mut store = Store::open(&dir.0, 100000).unwrap();
    let root = store.add_manifest(&signed).unwrap();
    let reply = crate::rpc::execute(
        &mut store,
        &crate::rpc::Request {
            operation: 3,
            id: root,
            ..Default::default()
        },
        false,
    )
    .unwrap();
    assert_eq!(reply.total, 2);
    assert_eq!(reply.next_offset, 1);
    assert!(reply.ids.is_empty());
}

#[test]
fn local_chunk_import_is_bounded_private_resumable_and_verified_before_publication() {
    let dir = Directory::new();
    let (signed, bytes) = fixture();
    let model = manifest::verify(&signed).unwrap();
    let mut store = Store::open(&dir.0, 100000).unwrap();
    let root = store.add_manifest(&signed).unwrap();
    let source = dir.0.join("source");
    fs::write(&source, &bytes).unwrap();
    let hash = model.chunks()[0].hash.clone();
    let mut request = rpc::Request {
        operation: 18,
        id: hash.clone(),
        path: source.to_str().unwrap().into(),
        ..Default::default()
    };
    assert!(rpc::execute(&mut store, &request, false).is_err());
    request.data = vec![1];
    assert!(rpc::execute(&mut store, &request, true).is_err());
    request.data.clear();
    let link = dir.0.join("link");
    std::os::unix::fs::symlink(&source, &link).unwrap();
    assert!(store.import_local_chunk(&hash, &link, 0).is_err());
    let fifo = dir.0.join("fifo");
    assert!(std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap()
        .success());
    assert!(store.import_local_chunk(&hash, &fifo, 0).is_err());
    fs::remove_file(fifo).unwrap();
    fs::remove_file(link).unwrap();
    assert!(store.import_local_chunk(&hash, &source, u64::MAX).is_err());
    assert!(store
        .import_local_chunk(&hash, &source, bytes.len() as u64)
        .is_err());
    assert!(store.inventory(&root).unwrap().is_empty());
    store.append(&hash, 0, &bytes[..1000]).unwrap();
    assert!(store.inventory(&root).unwrap().is_empty());
    drop(store);
    let mut store = Store::open(&dir.0, 100000).unwrap();
    assert_eq!(
        rpc::execute(&mut store, &request, true).unwrap().total,
        4096
    );
    assert_eq!(store.range(&hash, 0).unwrap(), bytes[..4096]);
    assert_eq!(
        rpc::execute(&mut store, &request, true).unwrap().total,
        4096
    );
    let second = &model.chunks()[1];
    let corrupt = dir.0.join("corrupt");
    fs::write(&corrupt, vec![0; 4096]).unwrap();
    assert!(store.import_local_chunk(&second.hash, &corrupt, 0).is_err());
    assert!(!store.valid_chunk(&second.hash).unwrap());
    assert_eq!(store.offset(&second.hash).unwrap(), 0);
    assert_eq!(
        store
            .import_local_chunk(&second.hash, &source, 4096)
            .unwrap(),
        4096
    );
    assert_eq!(store.range(&second.hash, 0).unwrap(), bytes[4096..8192]);
    let tiny = Directory::new();
    let mut limited = Store::open(&tiny.0, 2000).unwrap();
    limited.add_manifest(&signed).unwrap();
    assert!(limited.import_local_chunk(&hash, &source, 0).is_err());
    assert!(limited.inventory(&root).unwrap().is_empty());
}

#[test]
fn verified_range_snapshot_rejects_replacement_and_in_place_corruption() {
    let dir = Directory::new();
    let (signed, bytes) = fixture();
    let model = manifest::verify(&signed).unwrap();
    let chunk = &model.chunks()[0];
    let mut store = Store::open(&dir.0, 100000).unwrap();
    store.add_manifest(&signed).unwrap();
    store.append(&chunk.hash, 0, &bytes[..4096]).unwrap();
    assert_eq!(store.range(&chunk.hash, 0).unwrap(), bytes[..4096]);
    assert_eq!(store.range(&chunk.hash, 1000).unwrap(), bytes[1000..4096]);
    let path = store.path("chunks", &chunk.hash).unwrap();
    // Same-size corruption must invalidate a warm cache and retain quarantine.
    fs::write(&path, vec![0; 4096]).unwrap();
    assert!(store.range(&chunk.hash, 0).is_err());
    assert!(!path.exists());
    store.append(&chunk.hash, 0, &bytes[..4096]).unwrap();
    assert_eq!(store.range(&chunk.hash, 0).unwrap(), bytes[..4096]);
    let replacement = dir.0.join("replacement");
    fs::write(&replacement, vec![1; 4096]).unwrap();
    fs::rename(&replacement, &path).unwrap();
    assert!(store.range(&chunk.hash, 0).is_err());
    assert!(!path.exists());
    store.append(&chunk.hash, 0, &bytes[..4096]).unwrap();
    assert!(store.range(&chunk.hash, 4096).is_err());
    fs::remove_file(&path).unwrap();
    fs::write(&replacement, &bytes[..4096]).unwrap();
    std::os::unix::fs::symlink(&replacement, &path).unwrap();
    assert!(store.range(&chunk.hash, 0).is_err());
}
