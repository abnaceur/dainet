//! Controlled-quorum registry. Durable decisions are not expiring transport records.
pub mod governed;
use anyhow::{bail, Context, Result};
use dainet_identity::Identity;
use dainet_store::manifest::{validate_hash, Manifest};
use ed25519_dalek::{Signature, VerifyingKey};
use prost::Message;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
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
type ModelAuthorityReader = dyn Fn(&str) -> Result<governed::GovernedPolicy> + Send + Sync;
pub struct Registry {
    model_authority: Option<Box<ModelAuthorityReader>>,
    db: Connection,
    policy: Policy,
    authority: Option<Box<dyn Fn() -> Result<governed::GovernedPolicy> + Send + Sync>>,
    initial_policy_id: String,
    initial_network: String,
    local_validation: bool,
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
        db.execute_batch("CREATE TABLE IF NOT EXISTS registry_scopes(policy TEXT PRIMARY KEY,description BLOB NOT NULL CHECK(length(description)>0 AND length(description)<=2048));
        CREATE TABLE IF NOT EXISTS registry_scoped_records(policy TEXT NOT NULL REFERENCES registry_scopes(policy),id TEXT PRIMARY KEY,root TEXT NOT NULL,object BLOB NOT NULL CHECK(length(object)>0 AND length(object)<=2048),issuer BLOB NOT NULL,nonce BLOB NOT NULL,UNIQUE(policy,issuer,nonce));
        CREATE INDEX IF NOT EXISTS registry_scoped_root ON registry_scoped_records(policy,root);
        CREATE TRIGGER IF NOT EXISTS registry_scope_no_update BEFORE UPDATE ON registry_scopes BEGIN SELECT RAISE(ABORT,'append only'); END;
        CREATE TRIGGER IF NOT EXISTS registry_scope_no_delete BEFORE DELETE ON registry_scopes BEGIN SELECT RAISE(ABORT,'append only'); END;
        CREATE TRIGGER IF NOT EXISTS registry_scoped_no_update BEFORE UPDATE ON registry_scoped_records BEGIN SELECT RAISE(ABORT,'append only'); END;
        CREATE TRIGGER IF NOT EXISTS registry_scoped_no_delete BEFORE DELETE ON registry_scoped_records BEGIN SELECT RAISE(ABORT,'append only'); END;")?;
        Ok(Self {
            initial_policy_id: policy.id()?,
            initial_network: policy.network.clone(),
            local_validation: policy.allow_validation,
            db,
            policy,
            authority: None,
            model_authority: None,
        })
    }
    /// Install a trusted, fresh authority reader. Failure never falls back to
    /// startup authority. Historical reads deliberately bypass current authority.
    pub fn set_authority_reader(
        &mut self,
        reader: impl Fn() -> Result<governed::GovernedPolicy> + Send + Sync + 'static,
    ) {
        self.authority = Some(Box::new(reader));
    }
    /// Model-specific current authority. Missing/stale/ambiguous roots must fail;
    /// this callback never grants historical funded execution authority.
    pub fn set_model_authority_reader(
        &mut self,
        reader: impl Fn(&str) -> Result<governed::GovernedPolicy> + Send + Sync + 'static,
    ) {
        self.model_authority = Some(Box::new(reader));
    }
    pub fn current_policy_for(&self, root: &str) -> Result<Policy> {
        validate_hash(root)?;
        let Some(reader) = &self.model_authority else {
            return self.current_policy();
        };
        let mut policy = reader(root)?.policy()?;
        if policy.network != self.initial_network {
            bail!("registry network switch rejected");
        }
        policy.allow_validation = self.local_validation;
        Ok(policy)
    }
    pub fn current_policy(&self) -> Result<Policy> {
        let mut policy = match &self.authority {
            Some(reader) => reader()?.policy()?,
            None => self.policy.clone(),
        };
        if policy.network != self.initial_network {
            bail!("registry network switch rejected");
        }
        policy.allow_validation = self.local_validation;
        Ok(policy)
    }
    /// Resolve exactly once so records and their verifier use the same authority.
    pub fn records_with_policy(&self, root: &str) -> Result<(Policy, Vec<Vec<u8>>)> {
        let policy = self.current_policy_for(root)?;
        let records = self.records_in_scope(root, &policy.id()?)?;
        Ok((policy, records))
    }
    /// Caller must authenticate this exact policy under fresh current assignment
    /// proofs before selecting it. Stored descriptions never select authority.
    /// The configured initial namespace and all its records stay unchanged.
    pub fn select_governed_policy(&mut self, description: &governed::GovernedPolicy) -> Result<()> {
        self.policy = self.register_governed_scope(description)?;
        Ok(())
    }
    fn register_governed_scope(
        &mut self,
        description: &governed::GovernedPolicy,
    ) -> Result<Policy> {
        let mut policy = description.policy()?;
        if policy.network != self.initial_network {
            bail!("registry network switch rejected");
        }
        policy.allow_validation = self.local_validation;
        let id = policy.id()?;
        if id != self.initial_policy_id {
            let bytes = description.encode_to_vec();
            let tx = self
                .db
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let existing: Option<Vec<u8>> = tx
                .query_row(
                    "SELECT description FROM registry_scopes WHERE policy=?1",
                    [&id],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(existing) = existing {
                if existing != bytes {
                    bail!("registry policy history conflict");
                }
            } else {
                let count: u64 =
                    tx.query_row("SELECT count(*) FROM registry_scopes", [], |row| row.get(0))?;
                if count >= 1023 {
                    bail!("registry policy history capacity reached");
                }
                tx.execute(
                    "INSERT INTO registry_scopes VALUES(?1,?2)",
                    params![id, bytes],
                )?;
            }
            tx.commit()?;
        }
        Ok(policy)
    }
    pub fn records(&self, root: &str) -> Result<Vec<Vec<u8>>> {
        self.records_with_policy(root).map(|(_, records)| records)
    }
    /// Read authenticated historical authority without switching shared current
    /// policy. The caller must verify this description's finalized funded scope.
    pub fn records_for_governed(
        &self,
        root: &str,
        description: &governed::GovernedPolicy,
    ) -> Result<Vec<Vec<u8>>> {
        let policy = description.policy()?;
        if policy.network != self.initial_network {
            bail!("registry network switch rejected");
        }
        let id = policy.id()?;
        if id != self.initial_policy_id {
            let stored: Vec<u8> = self
                .db
                .query_row(
                    "SELECT description FROM registry_scopes WHERE policy=?1",
                    [&id],
                    |r| r.get(0),
                )
                .context("historical registry scope unavailable")?;
            if stored != description.encode_to_vec() {
                bail!("historical registry description mismatch");
            }
        }
        self.records_in_scope(root, &id)
    }
    fn records_in_scope(&self, root: &str, id: &str) -> Result<Vec<Vec<u8>>> {
        validate_hash(root)?;
        let mut q = self.db.prepare(if id == self.initial_policy_id {
            "SELECT object FROM registry_records WHERE root=?1 AND ?2 IS NOT NULL ORDER BY id LIMIT 65"
        } else {
            "SELECT object FROM registry_scoped_records WHERE root=?1 AND policy=?2 ORDER BY id LIMIT 65"
        })?;
        let rows = q
            .query_map(params![root, id], |r| r.get(0))?
            .collect::<std::result::Result<Vec<Vec<u8>>, _>>()?;
        if rows.len() > 64 {
            bail!("registry history bound");
        }
        Ok(rows)
    }
    pub fn ingest(&mut self, model: &Manifest, bytes: &[u8], now: u64) -> Result<()> {
        let policy = self.current_policy_for(&model.id()?)?;
        self.ingest_for_governed(
            model,
            &[bytes.to_vec()],
            &governed::GovernedPolicy::from_policy(&policy)?,
            now,
        )
    }
    /// Import a complete signed historical batch after the caller authenticates
    /// the exact description from fresh funded proofs. Never selects current
    /// authority, and never leaves a partial batch if validation/storage fails.
    pub fn ingest_for_governed(
        &mut self,
        model: &Manifest,
        records: &[Vec<u8>],
        description: &governed::GovernedPolicy,
        now: u64,
    ) -> Result<()> {
        if records.is_empty() || records.len() > 64 {
            bail!("registry batch bounds");
        }
        let policy = description.policy()?;
        if policy.network != self.initial_network {
            bail!("registry network switch rejected");
        }
        let root = model.id()?;
        let bodies = records
            .iter()
            .map(|bytes| {
                let body = verify(bytes, &policy, now)?;
                if body.root != root || body.proposer != model.proposer {
                    bail!("registry artifact binding");
                }
                Ok(body)
            })
            .collect::<Result<Vec<_>>>()?;
        self.register_governed_scope(description)?;
        let policy_id = policy.id()?;
        let scoped = policy_id != self.initial_policy_id;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (bytes, body) in records.iter().zip(bodies) {
            let id = hex::encode(blake3::hash(bytes).as_bytes());
            let exists: bool = tx.query_row(
                if scoped {
                    "SELECT EXISTS(SELECT 1 FROM registry_scoped_records WHERE id=?1 AND policy=?2)"
                } else {
                    "SELECT EXISTS(SELECT 1 FROM registry_records WHERE id=?1 AND ?2 IS NOT NULL)"
                },
                params![id, policy_id],
                |r| r.get(0),
            )?;
            if !exists {
                let total: u64 =
                tx.query_row("SELECT (SELECT count(*) FROM registry_records)+(SELECT count(*) FROM registry_scoped_records)", [], |r| r.get(0))?;
                let local: u64 = tx.query_row(
                    if scoped {
                        "SELECT count(*) FROM registry_scoped_records WHERE root=?1 AND policy=?2"
                    } else {
                        "SELECT count(*) FROM registry_records WHERE root=?1 AND ?2 IS NOT NULL"
                    },
                    params![body.root, policy_id],
                    |r| r.get(0),
                )?;
                if total >= 8192 || local >= 64 {
                    bail!("registry capacity reached");
                }
                if scoped {
                    tx.execute(
                        "INSERT INTO registry_scoped_records VALUES(?1,?2,?3,?4,?5,?6)",
                        params![policy_id, id, body.root, bytes, body.issuer, body.nonce],
                    )?;
                } else {
                    tx.execute(
                        "INSERT INTO registry_records VALUES(?1,?2,?3,?4,?5)",
                        params![id, body.root, bytes, body.issuer, body.nonce],
                    )?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn status(&self, model: &Manifest, now: u64) -> Result<View> {
        let (policy, records) = self.records_with_policy(&model.id()?)?;
        view(&policy, &model.id()?, &model.proposer, &records, now)
    }
    pub fn next_sequence(&self, root: &str, key: &Identity, now: u64) -> Result<u64> {
        let (policy, records) = self.records_with_policy(root)?;
        let mut maximum = 0;
        for bytes in records {
            let body = verify(&bytes, &policy, now)?;
            if body.issuer == key.public_key() {
                maximum = maximum.max(body.sequence);
            }
        }
        maximum.checked_add(1).context("registry sequence overflow")
    }
    pub fn page(&self, root: &str, offset: u64) -> Result<dainet_store::rpc::Response> {
        self.page_for_policy(root, offset, &[])
    }
    /// A nonempty policy digest selects retained public records only, never
    /// execution authority. Empty means fresh current authority.
    pub fn page_for_policy(
        &self,
        root: &str,
        offset: u64,
        digest: &[u8],
    ) -> Result<dainet_store::rpc::Response> {
        let records = if digest.is_empty() {
            self.records(root)?
        } else {
            if digest.len() != 32 {
                bail!("registry policy digest length");
            }
            let id = format!("blake3:{}", hex::encode(digest));
            if id != self.initial_policy_id {
                let exists: bool = self.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM registry_scopes WHERE policy=?1)",
                    [&id],
                    |r| r.get(0),
                )?;
                if !exists {
                    // A newly selected current policy can have no records yet.
                    if self.current_policy_for(root)?.id()? != id {
                        bail!("registry policy history unavailable");
                    }
                }
            }
            self.records_in_scope(root, &id)?
        };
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
    #[test]
    fn governed_policy_preserves_ids_but_replacement_cannot_inherit_approval() {
        use governed::GovernedPolicy;
        let (p, a, b, policy, model) = setup();
        let governed = GovernedPolicy::from_policy(&policy).unwrap();
        assert_eq!(
            governed.policy().unwrap().id().unwrap(),
            policy.id().unwrap()
        );
        assert!(!governed.policy().unwrap().allow_validation);
        assert_eq!(
            GovernedPolicy::parse(&governed.encode_to_vec()).unwrap(),
            governed
        );
        let mut malformed = governed.clone();
        malformed.validators.reverse();
        assert!(GovernedPolicy::parse(&malformed.encode_to_vec()).is_err());
        let mut extended = governed.encode_to_vec();
        extended.extend([0x78, 1]);
        assert!(GovernedPolicy::parse(&extended).is_err());
        let bundle = Bundle {
            records: vec![
                sign(&p, &policy, &model, 1, 1, 1000, "proposal-v1").unwrap(),
                sign(&a, &policy, &model, 2, 1, 1000, GPT2_VALIDATION_EVIDENCE).unwrap(),
                sign(&b, &policy, &model, 2, 1, 1000, GPT2_VALIDATION_EVIDENCE).unwrap(),
            ],
        }
        .encode_to_vec();
        admitted_certificate(&governed.policy().unwrap(), &model, &bundle, 1000).unwrap();
        let mut replacement = policy.clone();
        replacement.validators = vec![
            Identity::generate().node_id(),
            Identity::generate().node_id(),
        ];
        let replacement = GovernedPolicy::from_policy(&replacement).unwrap();
        assert_ne!(replacement.digest().unwrap(), governed.digest().unwrap());
        assert!(
            admitted_certificate(&replacement.policy().unwrap(), &model, &bundle, 1000).is_err()
        );
    }
    #[test]
    fn historical_batches_are_atomic_and_never_select_current_authority() {
        use governed::GovernedPolicy;
        use std::os::unix::fs::PermissionsExt;
        let (p, _, _, initial, model) = setup();
        let c = Identity::generate();
        let d = Identity::generate();
        let mut historical = initial.clone();
        historical.validators = vec![c.node_id(), d.node_id()];
        let description = GovernedPolicy::from_policy(&historical).unwrap();
        let directory = std::env::temp_dir().join(format!(
            "dainet-registry-batch-{}",
            hex::encode(p.public_key())
        ));
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let path = directory.join("registry.sqlite");
        let mut registry = Registry::open(&path, initial.clone()).unwrap();
        registry.set_authority_reader(|| bail!("current authority retired"));
        let root = model.id().unwrap();
        let records = vec![
            sign(&p, &historical, &model, 1, 1, 1000, "proposal-v1").unwrap(),
            sign(
                &c,
                &historical,
                &model,
                2,
                1,
                1000,
                GPT2_VALIDATION_EVIDENCE,
            )
            .unwrap(),
            sign(
                &d,
                &historical,
                &model,
                2,
                1,
                1000,
                GPT2_VALIDATION_EVIDENCE,
            )
            .unwrap(),
        ];
        // Every signature is valid, but the last record violates the durable
        // nonce constraint. A partial import would leave a false admitted view.
        let approval = verify(&records[1], &historical, 1000).unwrap();
        let revocation = sign(&c, &historical, &model, 4, 2, 1000, "owner-revoked-v1").unwrap();
        let mut body = verify(&revocation, &historical, 1000).unwrap();
        body.nonce = approval.nonce;
        let conflicting = Record {
            signature: c.sign(&signing(&body)).to_vec(),
            body: Some(body),
        }
        .encode_to_vec();
        verify(&conflicting, &historical, 1000).unwrap();
        let mut invalid_batch = records.clone();
        invalid_batch.push(conflicting);
        assert!(registry
            .ingest_for_governed(&model, &invalid_batch, &description, 1000)
            .is_err());
        assert!(registry
            .records_for_governed(&root, &description)
            .unwrap()
            .is_empty());
        assert_eq!(registry.policy.id().unwrap(), initial.id().unwrap());
        assert!(registry.current_policy().is_err());
        let mut corrupt = records.clone();
        corrupt[2][0] ^= 1;
        assert!(registry
            .ingest_for_governed(&model, &corrupt, &description, 1000)
            .is_err());
        assert!(registry
            .records_for_governed(&root, &description)
            .unwrap()
            .is_empty());
        let original = GovernedPolicy::from_policy(&initial).unwrap();
        assert!(registry
            .ingest_for_governed(&model, &records, &original, 1000)
            .is_err());
        let mut foreign = description.clone();
        foreign.network = "foreign".into();
        assert!(registry
            .ingest_for_governed(&model, &records, &foreign, 1000)
            .is_err());
        registry
            .ingest_for_governed(&model, &records, &description, 1000)
            .unwrap();
        registry
            .ingest_for_governed(&model, &records, &description, 1000)
            .unwrap();
        let retained = registry.records_for_governed(&root, &description).unwrap();
        assert_eq!(retained.len(), 3);
        admitted_certificate(
            &historical,
            &model,
            &Bundle { records: retained }.encode_to_vec(),
            1000,
        )
        .unwrap();
        registry
            .ingest_for_governed(&model, &[revocation], &description, 1000)
            .unwrap();
        registry
            .ingest_for_governed(&model, &records, &description, 1000)
            .unwrap();
        let retained = registry.records_for_governed(&root, &description).unwrap();
        assert_eq!(retained.len(), 4);
        assert!(admitted_certificate(
            &historical,
            &model,
            &Bundle { records: retained }.encode_to_vec(),
            1000
        )
        .is_err());
        assert_eq!(registry.policy.id().unwrap(), initial.id().unwrap());
        assert!(registry.status(&model, 1000).is_err());
        assert!(registry.ingest(&model, &records[0], 1000).is_err());
        drop(registry);
        let registry = Registry::open(&path, initial).unwrap();
        assert_eq!(
            registry
                .records_for_governed(&root, &description)
                .unwrap()
                .len(),
            4
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn fresh_authority_rotation_fails_closed_and_keeps_history_readable() {
        use governed::GovernedPolicy;
        use std::os::unix::fs::PermissionsExt;
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc, Mutex,
        };
        let (p, a, b, mut initial, model) = setup();
        initial.allow_validation = false;
        let original = GovernedPolicy::from_policy(&initial).unwrap();
        let c = Identity::generate();
        let d = Identity::generate();
        let mut replacement = initial.clone();
        replacement.validators = vec![c.node_id(), d.node_id()];
        replacement.allow_validation = true;
        let rotated = GovernedPolicy::from_policy(&replacement).unwrap();
        let directory = std::env::temp_dir().join(format!(
            "dainet-registry-reader-{}",
            hex::encode(p.public_key())
        ));
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let path = directory.join("registry.sqlite");
        let root = model.id().unwrap();
        let authority = Arc::new(Mutex::new(Some(original.clone())));
        let calls = Arc::new(AtomicUsize::new(0));
        let attach = |registry: &mut Registry| {
            let state = authority.clone();
            let calls = calls.clone();
            registry.set_authority_reader(move || {
                calls.fetch_add(1, Ordering::SeqCst);
                state
                    .lock()
                    .unwrap()
                    .clone()
                    .context("retired, stale or missing authority")
            });
        };
        let mut registry = Registry::open(&path, initial.clone()).unwrap();
        attach(&mut registry);
        let old_records = vec![
            sign(&p, &initial, &model, 1, 1, 1000, "proposal-v1").unwrap(),
            sign(&a, &initial, &model, 2, 1, 1000, GPT2_VALIDATION_EVIDENCE).unwrap(),
            sign(&b, &initial, &model, 2, 1, 1000, GPT2_VALIDATION_EVIDENCE).unwrap(),
        ];
        for bytes in &old_records {
            registry.ingest(&model, bytes, 1000).unwrap();
        }
        calls.store(0, Ordering::SeqCst);
        assert_eq!(registry.status(&model, 1000).unwrap().state, "admitted");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        *authority.lock().unwrap() = Some(rotated.clone());
        assert!(!registry.current_policy().unwrap().allow_validation);
        assert!(registry.records(&root).unwrap().is_empty());
        assert_eq!(
            registry
                .page_for_policy(&root, 0, &rotated.digest().unwrap())
                .unwrap()
                .total,
            0
        );
        assert!(registry.ingest(&model, &old_records[0], 1000).is_err());
        for (key, kind, evidence) in [
            (&p, 1, "proposal-v1"),
            (&c, 2, GPT2_VALIDATION_EVIDENCE),
            (&d, 2, GPT2_VALIDATION_EVIDENCE),
        ] {
            registry
                .ingest(
                    &model,
                    &sign(key, &replacement, &model, kind, 1, 1000, evidence).unwrap(),
                    1000,
                )
                .unwrap();
        }
        assert_eq!(registry.status(&model, 1000).unwrap().state, "admitted");
        assert_eq!(registry.next_sequence(&root, &c, 1000).unwrap(), 2);
        let (policy, records) = registry.records_with_policy(&root).unwrap();
        admitted_certificate(&policy, &model, &Bundle { records }.encode_to_vec(), 1000).unwrap();
        drop(registry);
        let mut registry = Registry::open(&path, initial).unwrap();
        attach(&mut registry);
        assert_eq!(
            registry.current_policy().unwrap().id().unwrap(),
            replacement.id().unwrap()
        );
        assert_eq!(registry.status(&model, 1000).unwrap().state, "admitted");
        *authority.lock().unwrap() = None;
        assert!(registry.current_policy().is_err());
        assert!(registry.status(&model, 1000).is_err());
        assert!(registry.records(&root).is_err());
        assert!(registry.next_sequence(&root, &c, 1000).is_err());
        assert!(registry.ingest(&model, &old_records[0], 1000).is_err());
        assert!(registry.page(&root, 0).is_err());
        for description in [&original, &rotated] {
            assert_eq!(
                registry
                    .records_for_governed(&root, description)
                    .unwrap()
                    .len(),
                3
            );
            let page = registry
                .page_for_policy(&root, 0, &description.digest().unwrap())
                .unwrap();
            assert_eq!(page.total, 3);
            let bundle = Bundle::decode(page.data.as_slice()).unwrap();
            admitted_certificate(
                &description.policy().unwrap(),
                &model,
                &bundle.encode_to_vec(),
                1000,
            )
            .unwrap();
        }
        assert!(registry.page_for_policy(&root, 0, &[1; 31]).is_err());
        assert!(registry.page_for_policy(&root, 0, &[1; 32]).is_err());
        let mut foreign = rotated;
        foreign.network = "foreign".into();
        *authority.lock().unwrap() = Some(foreign);
        assert!(registry.current_policy().is_err());
        assert!(registry.records(&root).is_err());
        assert!(registry.ingest(&model, &old_records[0], 1000).is_err());
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn concurrent_model_authorities_do_not_cross_roots_or_fall_back_after_retirement() {
        use std::{
            os::unix::fs::PermissionsExt,
            sync::{Arc, Mutex},
        };
        let (proposer, a, b, mut initial, first) = setup();
        initial.allow_validation = false;
        let mut second = first.clone();
        second.name.push_str("-second");
        let c = Identity::generate();
        let d = Identity::generate();
        let mut alternate = initial.clone();
        alternate.validators = vec![c.node_id(), d.node_id()];
        alternate.allow_validation = true;
        let original = governed::GovernedPolicy::from_policy(&initial).unwrap();
        let replacement = governed::GovernedPolicy::from_policy(&alternate).unwrap();
        let first_root = first.id().unwrap();
        let second_root = second.id().unwrap();
        assert_ne!(first_root, second_root);
        let authorities = Arc::new(Mutex::new(BTreeMap::from([
            (first_root.clone(), original.clone()),
            (second_root.clone(), replacement.clone()),
        ])));
        let directory = std::env::temp_dir().join(format!(
            "dainet-registry-models-{}",
            hex::encode(proposer.public_key())
        ));
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let mut registry =
            Registry::open(&directory.join("registry.sqlite"), initial.clone()).unwrap();
        let choices = authorities.clone();
        registry.set_model_authority_reader(move |root| {
            choices
                .lock()
                .unwrap()
                .get(root)
                .cloned()
                .context("no fresh model authority")
        });
        for (model, policy, validators) in [
            (&first, &initial, [&a, &b]),
            (&second, &alternate, [&c, &d]),
        ] {
            registry
                .ingest(
                    model,
                    &sign(&proposer, policy, model, 1, 1, 1000, "proposal-v1").unwrap(),
                    1000,
                )
                .unwrap();
            for key in validators {
                registry
                    .ingest(
                        model,
                        &sign(key, policy, model, 2, 1, 1000, GPT2_VALIDATION_EVIDENCE).unwrap(),
                        1000,
                    )
                    .unwrap();
            }
            assert_eq!(registry.status(model, 1000).unwrap().state, "admitted");
            assert!(
                !registry
                    .current_policy_for(&model.id().unwrap())
                    .unwrap()
                    .allow_validation
            );
        }
        let wrong = sign(&a, &initial, &second, 2, 2, 1000, GPT2_VALIDATION_EVIDENCE).unwrap();
        assert!(registry.ingest(&second, &wrong, 1000).is_err());
        assert_eq!(
            registry
                .records_for_governed(&second_root, &original)
                .unwrap()
                .len(),
            0
        );
        authorities.lock().unwrap().remove(&first_root);
        assert!(registry.records(&first_root).is_err());
        assert!(registry.status(&first, 1000).is_err());
        assert!(registry
            .current_policy_for(&format!("blake3:{}", "99".repeat(32)))
            .is_err());
        assert_eq!(registry.status(&second, 1000).unwrap().state, "admitted");
        assert_eq!(
            registry
                .records_for_governed(&first_root, &original)
                .unwrap()
                .len(),
            3
        );
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn governed_journal_keeps_original_and_replacement_authority_separate_across_restart() {
        use governed::GovernedPolicy;
        use std::os::unix::fs::PermissionsExt;
        let (p, a, b, mut initial, model) = setup();
        initial.allow_validation = false;
        let original_description = GovernedPolicy::from_policy(&initial).unwrap();
        let c = Identity::generate();
        let d = Identity::generate();
        let mut replacement = initial.clone();
        replacement.validators = vec![c.node_id(), d.node_id()];
        replacement.allow_validation = true; // Remote consent cannot enable local execution.
        let replacement_description = GovernedPolicy::from_policy(&replacement).unwrap();
        let directory = std::env::temp_dir().join(format!(
            "dainet-registry-scopes-{}",
            hex::encode(p.public_key())
        ));
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let path = directory.join("registry.sqlite");
        let original_records = vec![
            sign(&p, &initial, &model, 1, 1, 1000, "proposal-v1").unwrap(),
            sign(&a, &initial, &model, 2, 1, 1000, GPT2_VALIDATION_EVIDENCE).unwrap(),
            sign(&b, &initial, &model, 2, 1, 1000, GPT2_VALIDATION_EVIDENCE).unwrap(),
        ];
        let root = model.id().unwrap();
        let mut registry = Registry::open(&path, initial.clone()).unwrap();
        for bytes in &original_records {
            registry.ingest(&model, bytes, 1000).unwrap();
        }
        assert_eq!(registry.status(&model, 1000).unwrap().state, "admitted");
        registry
            .select_governed_policy(&replacement_description)
            .unwrap();
        assert!(!registry.policy.allow_validation);
        assert!(registry.records(&root).unwrap().is_empty());
        assert_eq!(registry.next_sequence(&root, &c, 1000).unwrap(), 1);
        for bytes in &original_records {
            assert!(registry.ingest(&model, bytes, 1000).is_err());
        }
        let new_records = vec![
            sign(&p, &replacement, &model, 1, 1, 1000, "proposal-v1").unwrap(),
            sign(
                &c,
                &replacement,
                &model,
                2,
                1,
                1000,
                GPT2_VALIDATION_EVIDENCE,
            )
            .unwrap(),
            sign(
                &d,
                &replacement,
                &model,
                2,
                1,
                1000,
                GPT2_VALIDATION_EVIDENCE,
            )
            .unwrap(),
        ];
        for bytes in &new_records {
            registry.ingest(&model, bytes, 1000).unwrap();
        }
        registry.ingest(&model, &new_records[1], 1000).unwrap();
        assert_eq!(registry.records(&root).unwrap().len(), 3);
        assert_eq!(registry.status(&model, 1000).unwrap().state, "admitted");
        let conflict = sign(&c, &replacement, &model, 3, 1, 1000, "failed-validation").unwrap();
        registry.ingest(&model, &conflict, 1000).unwrap();
        assert_eq!(registry.status(&model, 1000).unwrap().state, "disputed");
        // Reusing a nonce with changed signed bytes cannot add a second record.
        let mut nonce_replay = Record::decode(new_records[1].as_slice()).unwrap();
        nonce_replay.body.as_mut().unwrap().sequence = 2;
        nonce_replay.signature = c
            .sign(&signing(nonce_replay.body.as_ref().unwrap()))
            .to_vec();
        assert!(registry
            .ingest(&model, &nonce_replay.encode_to_vec(), 1000)
            .is_err());
        let historical = registry
            .records_for_governed(&root, &original_description)
            .unwrap();
        admitted_certificate(
            &initial,
            &model,
            &Bundle {
                records: historical,
            }
            .encode_to_vec(),
            1000,
        )
        .unwrap();
        assert_eq!(registry.policy.id().unwrap(), replacement.id().unwrap());
        assert_eq!(registry.status(&model, 1000).unwrap().state, "disputed");
        let mut unknown = replacement_description.clone();
        unknown.quorum = 1;
        assert!(registry.records_for_governed(&root, &unknown).is_err());
        let mut foreign = replacement_description.clone();
        foreign.network = "foreign".into();
        assert!(registry.records_for_governed(&root, &foreign).is_err());
        assert!(registry.select_governed_policy(&foreign).is_err());
        assert_eq!(registry.policy.id().unwrap(), replacement.id().unwrap());
        for sql in [
            "DELETE FROM registry_scopes",
            "UPDATE registry_scopes SET description=x'00'",
            "DELETE FROM registry_scoped_records",
            "UPDATE registry_scoped_records SET root='bad'",
        ] {
            assert!(registry.db.execute(sql, []).is_err());
        }
        drop(registry);
        assert!(Registry::open(&path, replacement.clone()).is_err());
        let mut registry = Registry::open(&path, initial.clone()).unwrap();
        assert_eq!(registry.policy.id().unwrap(), initial.id().unwrap());
        assert_eq!(registry.status(&model, 1000).unwrap().state, "admitted");
        assert_eq!(registry.records(&root).unwrap().len(), 3);
        registry
            .select_governed_policy(&replacement_description)
            .unwrap();
        assert_eq!(registry.status(&model, 1000).unwrap().state, "disputed");
        assert_eq!(registry.next_sequence(&root, &c, 1000).unwrap(), 2);
        registry
            .select_governed_policy(&original_description)
            .unwrap();
        assert_eq!(registry.status(&model, 1000).unwrap().state, "admitted");
        assert_eq!(
            registry
                .db
                .query_row("SELECT count(*) FROM registry_records", [], |r| r
                    .get::<_, u64>(0))
                .unwrap(),
            3
        );
        assert_eq!(
            registry
                .db
                .query_row("SELECT count(*) FROM registry_scoped_records", [], |r| r
                    .get::<_, u64>(0))
                .unwrap(),
            4
        );
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }
}
