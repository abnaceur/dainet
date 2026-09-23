//! Controlled-quorum registry. Durable decisions are not expiring transport records.
use anyhow::{bail, Context, Result};
use dainet_identity::Identity;
use dainet_store::manifest::{validate_hash, Manifest};
use ed25519_dalek::{Signature, VerifyingKey};
use prost::Message;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
const DOMAIN: &[u8] = b"dainet/model-registry/1\0";
pub const MAX_RECORD: usize = 2048;
pub const GPT2_VALIDATION_EVIDENCE: &str = "tiny-gpt2-greedy-v1:3,3,3,3";
pub const SMOLLM2_VALIDATION_EVIDENCE: &str =
    "smollm2-pinned-greedy-v1:504,3575,282,4649,314,7042,30,2";
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub network: String,
    pub proposers: Vec<String>,
    pub validators: Vec<String>,
    pub quorum: u32,
    #[serde(default)]
    pub allow_validation: bool,
}
impl Policy {
    pub fn validate(&self) -> Result<()> {
        if self.network.is_empty()
            || self.network.len() > 64
            || !self
                .network
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
            || self.proposers.is_empty()
            || self.proposers.len() > 32
            || self.validators.len() > 16
            || self.quorum < 2
            || self.quorum as usize > self.validators.len()
        {
            bail!("invalid registry policy");
        }
        for group in [&self.proposers, &self.validators] {
            let mut seen = BTreeSet::new();
            for key in group {
                public(key)?;
                if !seen.insert(key) {
                    bail!("duplicate policy identity");
                }
            }
        }
        Ok(())
    }
    pub fn id(&self) -> Result<String> {
        self.validate()?;
        let mut proposers = self.proposers.clone();
        proposers.sort();
        let mut validators = self.validators.clone();
        validators.sort();
        Ok(format!(
            "blake3:{}",
            hex::encode(blake3::derive_key(
                "dainet/registry-policy/v1",
                &serde_json::to_vec(&(&self.network, proposers, validators, self.quorum))?
            ))
        ))
    }
}
fn public(id: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(id.strip_prefix("ed25519:").context("registry identity")?)?;
    let key: [u8; 32] = bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("registry key length"))?;
    VerifyingKey::from_bytes(&key)?;
    if id != format!("ed25519:{}", hex::encode(key)) {
        bail!("noncanonical identity");
    }
    Ok(key)
}
fn node(key: &[u8]) -> String {
    format!("ed25519:{}", hex::encode(key))
}
#[derive(Clone, PartialEq, Message)]
pub struct Body {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(string, tag = "2")]
    pub policy: String,
    #[prost(string, tag = "3")]
    pub root: String,
    #[prost(bytes = "vec", tag = "4")]
    pub proposer: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub issuer: Vec<u8>,
    /// 1 proposal, 2 approval, 3 rejection, 4 revocation of this validator's vote.
    #[prost(uint32, tag = "6")]
    pub kind: u32,
    #[prost(uint64, tag = "7")]
    pub sequence: u64,
    #[prost(uint64, tag = "8")]
    pub issued_at: u64,
    #[prost(bytes = "vec", tag = "9")]
    pub nonce: Vec<u8>,
    #[prost(string, tag = "10")]
    pub evidence: String,
}
#[derive(Clone, PartialEq, Message)]
pub struct Record {
    #[prost(message, optional, tag = "1")]
    pub body: Option<Body>,
    #[prost(bytes = "vec", tag = "2")]
    pub signature: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Bundle {
    #[prost(bytes = "vec", repeated, tag = "1")]
    pub records: Vec<Vec<u8>>,
}
fn signing(body: &Body) -> Vec<u8> {
    let mut result = DOMAIN.to_vec();
    result.extend(body.encode_to_vec());
    result
}
pub fn sign(
    key: &Identity,
    policy: &Policy,
    model: &Manifest,
    kind: u32,
    sequence: u64,
    now: u64,
    evidence: &str,
) -> Result<Vec<u8>> {
    let body = Body {
        version: 1,
        policy: policy.id()?,
        root: model.id()?,
        proposer: model.proposer.clone(),
        issuer: key.public_key().to_vec(),
        kind,
        sequence,
        issued_at: now,
        nonce: rand::random::<[u8; 32]>().to_vec(),
        evidence: evidence.into(),
    };
    let bytes = Record {
        signature: key.sign(&signing(&body)).to_vec(),
        body: Some(body),
    }
    .encode_to_vec();
    verify(&bytes, policy, now)?;
    Ok(bytes)
}
pub fn verify(bytes: &[u8], policy: &Policy, now: u64) -> Result<Body> {
    if bytes.is_empty() || bytes.len() > MAX_RECORD {
        bail!("registry record size");
    }
    let record = Record::decode(bytes)?;
    if record.encode_to_vec() != bytes {
        bail!("noncanonical registry record");
    }
    let body = record.body.context("registry body")?;
    if body.version != 1
        || body.policy != policy.id()?
        || body.proposer.len() != 32
        || body.issuer.len() != 32
        || !(1..=4).contains(&body.kind)
        || body.sequence == 0
        || body.sequence > i64::MAX as u64
        || body.issued_at > now.saturating_add(120)
        || body.nonce.len() != 32
        || body.evidence.len() > 128
    {
        bail!("registry record bounds or policy");
    }
    validate_hash(&body.root)?;
    let proposer = node(&body.proposer);
    let issuer = node(&body.issuer);
    if !policy.proposers.contains(&proposer)
        || (body.kind == 1
            && (body.issuer != body.proposer
                || body.sequence != 1
                || body.evidence != "proposal-v1"))
        || (body.kind != 1
            && (!policy.validators.contains(&issuer) || body.issuer == body.proposer))
    {
        bail!("registry role not eligible; proposer cannot validate itself");
    }
    if body.kind == 2
        && !matches!(
            body.evidence.as_str(),
            GPT2_VALIDATION_EVIDENCE | SMOLLM2_VALIDATION_EVIDENCE
        )
    {
        bail!("unsupported validation evidence");
    }
    let key: [u8; 32] = body.issuer.as_slice().try_into()?;
    VerifyingKey::from_bytes(&key)?
        .verify_strict(&signing(&body), &Signature::from_slice(&record.signature)?)?;
    Ok(body)
}
#[derive(Clone, Debug, Serialize)]
pub struct View {
    pub root: String,
    pub state: String,
    pub approvals: usize,
    pub rejections: usize,
    pub revocations: usize,
    pub conflicts: usize,
    pub records: usize,
}
pub fn view(
    policy: &Policy,
    root: &str,
    proposer: &[u8],
    records: &[Vec<u8>],
    now: u64,
) -> Result<View> {
    validate_hash(root)?;
    if records.len() > 64 {
        bail!("registry history bound");
    }
    type LatestVotes = BTreeMap<Vec<u8>, (u64, u32, BTreeSet<Vec<u8>>)>;
    let mut latest: LatestVotes = BTreeMap::new();
    let mut proposal = false;
    let mut nonces: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
    let mut sequences: BTreeMap<(Vec<u8>, u64), BTreeSet<Vec<u8>>> = BTreeMap::new();
    for bytes in records {
        let b = verify(bytes, policy, now)?;
        if b.root != root || b.proposer != proposer {
            bail!("registry model binding");
        }
        let mut nonce_key = b.issuer.clone();
        nonce_key.extend(&b.nonce);
        let object = blake3::hash(bytes).as_bytes().to_vec();
        if nonces
            .insert(nonce_key, object.clone())
            .is_some_and(|old| old != object)
        {
            bail!("registry nonce reuse");
        }
        if b.kind == 1 {
            proposal = true;
            continue;
        }
        sequences
            .entry((b.issuer.clone(), b.sequence))
            .or_default()
            .insert(blake3::hash(bytes).as_bytes().to_vec());
        let entry = latest.entry(b.issuer).or_insert((0, 0, BTreeSet::new()));
        if b.sequence > entry.0 {
            *entry = (b.sequence, b.kind, BTreeSet::new());
        }
        if b.sequence == entry.0 {
            entry.2.insert(blake3::hash(bytes).as_bytes().to_vec());
        }
    }
    let mut v = View {
        root: root.into(),
        state: "unproposed".into(),
        approvals: 0,
        rejections: 0,
        revocations: 0,
        conflicts: 0,
        records: records.len(),
    };
    for (issuer, (_, kind, ids)) in &latest {
        if ids.len() != 1
            || sequences
                .iter()
                .any(|((key, _), ids)| key == issuer && ids.len() > 1)
        {
            v.conflicts += 1;
        } else {
            match kind {
                2 => v.approvals += 1,
                3 => v.rejections += 1,
                4 => v.revocations += 1,
                _ => {}
            }
        }
    }
    if proposal {
        v.state = if v.conflicts > 0 {
            "disputed"
        } else if v.approvals >= policy.quorum as usize {
            "admitted"
        } else if v.revocations > 0 {
            "revoked"
        } else if v.rejections > 0 {
            "rejected"
        } else {
            "pending"
        }
        .into();
    }
    Ok(v)
}
pub struct Registry {
    db: Connection,
    pub policy: Policy,
}
impl Registry {
    pub fn open(path: &Path, policy: Policy) -> Result<Self> {
        policy.validate()?;
        let parent = path.parent().context("registry parent")?;
        let meta = fs::symlink_metadata(parent)?;
        if !meta.is_dir()
            || meta.uid() != rustix::process::getuid().as_raw()
            || meta.mode() & 0o077 != 0
        {
            bail!("registry parent permissions");
        }
        if !path.exists() {
            fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(path)?;
        }
        let meta = fs::symlink_metadata(path)?;
        if !meta.is_file()
            || meta.uid() != rustix::process::getuid().as_raw()
            || meta.mode() & 0o777 != 0o600
        {
            bail!("registry permissions");
        }
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(1))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; CREATE TABLE IF NOT EXISTS registry_metadata(version INTEGER NOT NULL, policy TEXT NOT NULL); CREATE TABLE IF NOT EXISTS registry_records(id TEXT PRIMARY KEY, root TEXT NOT NULL, object BLOB NOT NULL, issuer BLOB NOT NULL, nonce BLOB NOT NULL, UNIQUE(issuer,nonce)); CREATE INDEX IF NOT EXISTS registry_root ON registry_records(root); CREATE TRIGGER IF NOT EXISTS registry_no_update BEFORE UPDATE ON registry_records BEGIN SELECT RAISE(ABORT,'append only'); END; CREATE TRIGGER IF NOT EXISTS registry_no_delete BEFORE DELETE ON registry_records BEGIN SELECT RAISE(ABORT,'append only'); END;")?;
        let count: u64 =
            db.query_row("SELECT count(*) FROM registry_metadata", [], |r| r.get(0))?;
        if count == 0 {
            db.execute("INSERT INTO registry_metadata VALUES(1,?1)", [policy.id()?])?;
        } else {
            let (version, id): (u32, String) =
                db.query_row("SELECT version,policy FROM registry_metadata", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?;
            if count != 1 || version != 1 || id != policy.id()? {
                bail!("registry policy or schema change requires explicit migration");
            }
        }
        Ok(Self { db, policy })
    }
    pub fn records(&self, root: &str) -> Result<Vec<Vec<u8>>> {
        validate_hash(root)?;
        let mut q = self
            .db
            .prepare("SELECT object FROM registry_records WHERE root=?1 ORDER BY id LIMIT 65")?;
        let rows = q
            .query_map([root], |r| r.get(0))?
            .collect::<std::result::Result<Vec<Vec<u8>>, _>>()?;
        if rows.len() > 64 {
            bail!("registry history bound");
        }
        Ok(rows)
    }
    pub fn ingest(&mut self, model: &Manifest, bytes: &[u8], now: u64) -> Result<()> {
        let body = verify(bytes, &self.policy, now)?;
        if body.root != model.id()? || body.proposer != model.proposer {
            bail!("registry artifact binding");
        }
        let id = hex::encode(blake3::hash(bytes).as_bytes());
        let tx = self.db.transaction()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM registry_records WHERE id=?1)",
            [&id],
            |r| r.get(0),
        )?;
        if !exists {
            let total: u64 =
                tx.query_row("SELECT count(*) FROM registry_records", [], |r| r.get(0))?;
            let local: u64 = tx.query_row(
                "SELECT count(*) FROM registry_records WHERE root=?1",
                [&body.root],
                |r| r.get(0),
            )?;
            if total >= 8192 || local >= 64 {
                bail!("registry capacity reached");
            }
            tx.execute(
                "INSERT INTO registry_records VALUES(?1,?2,?3,?4,?5)",
                params![id, body.root, bytes, body.issuer, body.nonce],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn status(&self, model: &Manifest, now: u64) -> Result<View> {
        view(
            &self.policy,
            &model.id()?,
            &model.proposer,
            &self.records(&model.id()?)?,
            now,
        )
    }
    pub fn next_sequence(&self, root: &str, key: &Identity, now: u64) -> Result<u64> {
        let mut maximum = 0;
        for bytes in self.records(root)? {
            let body = verify(&bytes, &self.policy, now)?;
            if body.issuer == key.public_key() {
                maximum = maximum.max(body.sequence);
            }
        }
        maximum.checked_add(1).context("registry sequence overflow")
    }
    pub fn page(&self, root: &str, offset: u64) -> Result<dainet_store::rpc::Response> {
        let records = self.records(root)?;
        if offset > records.len() as u64 {
            bail!("registry offset");
        }
        let selected: Vec<_> = records
            .iter()
            .skip(offset as usize)
            .take(8)
            .cloned()
            .collect();
        Ok(dainet_store::rpc::Response {
            ids: vec![root.into()],
            total: records.len() as u64,
            next_offset: offset + selected.len() as u64,
            data: Bundle { records: selected }.encode_to_vec(),
            ..Default::default()
        })
    }
}

pub fn admitted_certificate(
    policy: &Policy,
    model: &Manifest,
    bytes: &[u8],
    now: u64,
) -> Result<()> {
    if bytes.len() > 49152 {
        bail!("certificate size");
    }
    let bundle = Bundle::decode(bytes)?;
    if bundle.encode_to_vec() != bytes {
        bail!("noncanonical certificate");
    }
    if view(policy, &model.id()?, &model.proposer, &bundle.records, now)?.state != "admitted" {
        bail!("model not admitted");
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn model(key: &Identity) -> Manifest {
        use dainet_store::manifest::{hash, merkle, Artifact, Chunk};
        let chunk = Chunk {
            hash: hash("dainet/chunk/v1", b"unit"),
            size: 4,
        };
        let m = Manifest {
            version: 1,
            name: "unit".into(),
            model_version: "1".into(),
            source: "unit".into(),
            author: "unit".into(),
            license: "Apache-2.0".into(),
            architecture: "gpt2".into(),
            task: "text-generation".into(),
            quantization: "float32".into(),
            runtime: "gpt2-reference-v1".into(),
            runtime_version: "1".into(),
            strategies: vec!["whole".into()],
            stage_boundaries: vec![],
            minimum_ram: 536870912,
            minimum_vram: 0,
            tested_compatibility: "unit only".into(),
            validation_suite: "gpt2-reference-v1".into(),
            chunk_size: 4096,
            artifacts: vec![Artifact {
                path: "model.safetensors".into(),
                hash: hash("dainet/artifact/v1", b"unit"),
                size: 4,
                chunks: vec![chunk.clone()],
            }],
            merkle_root: merkle(&[chunk]).unwrap(),
            total_size: 4,
            proposer: vec![],
            remote_code: false,
            weight_format: "safetensors".into(),
        };
        dainet_store::manifest::verify(&m.sign(key).unwrap()).unwrap()
    }
    fn setup() -> (Identity, Identity, Identity, Policy, Manifest) {
        let p = Identity::generate();
        let a = Identity::generate();
        let b = Identity::generate();
        let policy = Policy {
            network: "unit".into(),
            proposers: vec![p.node_id()],
            validators: vec![p.node_id(), a.node_id(), b.node_id()],
            quorum: 2,
            allow_validation: true,
        };
        let m = model(&p);
        (p, a, b, policy, m)
    }
    #[test]
    fn independent_quorum_signatures_and_revocation() {
        let (p, a, b, policy, m) = setup();
        let root = m.id().unwrap();
        let proposal = sign(&p, &policy, &m, 1, 1, 1000, "proposal-v1").unwrap();
        assert!(sign(&p, &policy, &m, 2, 2, 1000, "tiny-gpt2-greedy-v1:3,3,3,3").is_err());
        let approval = sign(&a, &policy, &m, 2, 1, 1000, "tiny-gpt2-greedy-v1:3,3,3,3").unwrap();
        let mut records = vec![proposal, approval.clone(), approval];
        assert_eq!(
            view(&policy, &root, &m.proposer, &records, 1000)
                .unwrap()
                .state,
            "pending"
        );
        records.push(sign(&b, &policy, &m, 2, 1, 1000, "tiny-gpt2-greedy-v1:3,3,3,3").unwrap());
        assert_eq!(
            view(&policy, &root, &m.proposer, &records, 1000)
                .unwrap()
                .state,
            "admitted"
        );
        records.push(sign(&a, &policy, &m, 4, 2, 1000, "owner-revoked-v1").unwrap());
        assert_eq!(
            view(&policy, &root, &m.proposer, &records, 1000)
                .unwrap()
                .state,
            "revoked"
        );
        let mut bad = records[0].clone();
        let end = bad.len() - 1;
        bad[end] ^= 1;
        assert!(verify(&bad, &policy, 1000).is_err());
        assert!(verify(&records[0], &policy, 800).is_err());
        let mut different = policy.clone();
        different.network = "other".into();
        assert!(verify(&records[0], &different, 1000).is_err());
    }
    #[test]
    fn trained_model_evidence_is_exact_and_bounded() {
        let (_, a, _, policy, m) = setup();
        assert!(sign(&a, &policy, &m, 2, 1, 1000, SMOLLM2_VALIDATION_EVIDENCE).is_ok());
        assert!(sign(
            &a,
            &policy,
            &m,
            2,
            1,
            1000,
            "smollm2-pinned-greedy-v1:504,3575,282,4649,314,7042,30"
        )
        .is_err());
    }
    #[test]
    fn equivocation_remains_disputed_after_later_vote() {
        let (p, a, b, policy, m) = setup();
        let mut records = vec![
            sign(&p, &policy, &m, 1, 1, 1000, "proposal-v1").unwrap(),
            sign(&a, &policy, &m, 2, 1, 1000, "tiny-gpt2-greedy-v1:3,3,3,3").unwrap(),
            sign(&a, &policy, &m, 3, 1, 1000, "failure").unwrap(),
            sign(&b, &policy, &m, 2, 1, 1000, "tiny-gpt2-greedy-v1:3,3,3,3").unwrap(),
            sign(&a, &policy, &m, 2, 2, 1000, "tiny-gpt2-greedy-v1:3,3,3,3").unwrap(),
        ];
        assert_eq!(
            view(&policy, &m.id().unwrap(), &m.proposer, &records, 1000)
                .unwrap()
                .state,
            "disputed"
        );
        records.reverse();
        assert_eq!(
            view(&policy, &m.id().unwrap(), &m.proposer, &records, 1000)
                .unwrap()
                .state,
            "disputed"
        );
    }
    #[test]
    fn journal_is_durable_idempotent_and_append_only() {
        use std::os::unix::fs::PermissionsExt;
        let (p, _, _, policy, m) = setup();
        let dir = std::env::temp_dir().join(format!(
            "dainet-registry-{}",
            hex::encode(rand::random::<[u8; 16]>())
        ));
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.join("registry.sqlite3");
        let record = sign(&p, &policy, &m, 1, 1, 1000, "proposal-v1").unwrap();
        {
            let mut registry = Registry::open(&path, policy.clone()).unwrap();
            registry.ingest(&m, &record, 1000).unwrap();
            registry.ingest(&m, &record, 1000).unwrap();
            assert_eq!(registry.records(&m.id().unwrap()).unwrap().len(), 1);
            let mut replay = Record::decode(record.as_slice()).unwrap();
            replay.body.as_mut().unwrap().issued_at = 1001;
            replay.signature = p.sign(&signing(replay.body.as_ref().unwrap())).to_vec();
            assert!(registry.ingest(&m, &replay.encode_to_vec(), 1001).is_err());
            assert!(registry
                .db
                .execute("DELETE FROM registry_records", [])
                .is_err());
        }
        {
            let registry = Registry::open(&path, policy.clone()).unwrap();
            assert_eq!(registry.status(&m, 1000).unwrap().state, "pending");
        }
        let mut changed = policy;
        changed.network = "other".into();
        assert!(Registry::open(&path, changed).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
