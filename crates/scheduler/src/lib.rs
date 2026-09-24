//! Bounded work negotiation and durable job evidence. Credits are provisional.
use anyhow::{bail, ensure, Context, Result};
use dainet_identity::Identity;
use dainet_protocol::{SignedEnvelope, VerifiedEnvelope};
use prost::Message;
use rusqlite::{params, Connection, OpenFlags};
use serde::Serialize;
use std::{os::unix::fs::PermissionsExt, path::Path};
pub fn now() -> Result<u64> {
    Ok(std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs())
}
pub fn id() -> String {
    hex::encode(rand::random::<[u8; 16]>())
}
pub fn hash(bytes: &[u8]) -> Vec<u8> {
    blake3::derive_key("dainet/work-commitment/v1", bytes).to_vec()
}
pub fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
#[derive(Clone, PartialEq, Message)]
pub struct Spec {
    #[prost(string, tag = "9")]
    pub policy: String,
    #[prost(uint32, tag = "7")]
    pub verification: u32,
    #[prost(string, tag = "8")]
    pub strategy: String,
    #[prost(string, tag = "1")]
    pub job: String,
    #[prost(string, tag = "2")]
    pub model: String,
    #[prost(bytes = "vec", tag = "3")]
    pub input: Vec<u8>,
    #[prost(uint32, tag = "4")]
    pub tokens: u32,
    #[prost(uint64, tag = "5")]
    pub budget: u64,
    #[prost(uint64, tag = "6")]
    pub deadline: u64,
}
impl Spec {
    pub fn validate(&self, at: u64) -> Result<()> {
        dainet_store::manifest::validate_hash(&self.model)?;
        if !self.policy.is_empty() {
            dainet_store::manifest::validate_hash(&self.policy)?;
        }
        if self.verification != 1
            || !matches!(self.strategy.as_str(), "whole" | "stage1" | "stage2")
            || (self.strategy != "whole" && self.tokens != 1)
            || !valid_id(&self.job)
            || self.input.len() != 32
            || !(1..=32).contains(&self.tokens)
            || self.budget > 1000000
            || self.deadline <= at
            || self.deadline > at + 600
        {
            bail!("invalid job specification");
        }
        Ok(())
    }
}
#[derive(Clone, PartialEq, Message)]
pub struct Offer {
    #[prost(bytes = "vec", tag = "1")]
    pub request: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub price: u64,
    #[prost(uint64, tag = "3")]
    pub expires: u64,
    #[prost(uint64, tag = "4")]
    pub memory: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct Acceptance {
    #[prost(string, tag = "5")]
    pub assistant_prefix: String,
    #[prost(bytes = "vec", tag = "4")]
    pub stage_input: Vec<u8>,
    #[prost(bytes = "vec", tag = "1")]
    pub request: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub offer: Vec<u8>,
    #[prost(string, tag = "3")]
    pub prompt: String,
}
#[derive(Clone, PartialEq, Message)]
pub struct Receipt {
    #[prost(string, tag = "12")]
    pub policy: String,
    #[prost(string, tag = "1")]
    pub job: String,
    #[prost(string, tag = "2")]
    pub model: String,
    #[prost(bytes = "vec", tag = "3")]
    pub requester: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub provider: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub input: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub output: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub offer: Vec<u8>,
    #[prost(uint32, tag = "8")]
    pub units: u32,
    #[prost(uint64, tag = "9")]
    pub price: u64,
    #[prost(string, tag = "10")]
    pub work: String,
    #[prost(uint32, tag = "11")]
    pub pricing_version: u32,
}
#[derive(Clone, PartialEq, Message)]
pub struct Ack {
    #[prost(string, tag = "1")]
    pub job: String,
    #[prost(bytes = "vec", tag = "2")]
    pub receipt: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Poll {
    #[prost(message, repeated, tag = "1")]
    pub events: Vec<dainet_protocol::runtime::Event>,
    #[prost(bytes = "vec", tag = "2")]
    pub receipt: Vec<u8>,
    #[prost(string, tag = "3")]
    pub state: String,
}
#[derive(Clone, PartialEq, Message)]
pub struct Settlement {
    #[prost(bytes = "vec", tag = "1")]
    pub receipt: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub ack: Vec<u8>,
}
pub fn decode<T: Message + Default>(bytes: &[u8]) -> Result<T> {
    let value = T::decode(bytes)?;
    if value.encode_to_vec() != bytes {
        bail!("noncanonical work payload");
    }
    Ok(value)
}
pub fn archived(bytes: &[u8], kind: u32) -> Result<VerifiedEnvelope> {
    let envelope = SignedEnvelope::decode(bytes)?;
    let issued = envelope.body.context("work envelope body")?.issued_at;
    dainet_protocol::verify(bytes, kind, issued)
}
pub fn receipt(bytes: &[u8]) -> Result<Receipt> {
    let signed = archived(bytes, 6)?;
    let value: Receipt = decode(&signed.body().payload)?;
    if !valid_id(&value.job)
        || value.provider != signed.body().issuer
        || value.provider.len() != 32
        || value.requester.len() != 32
        || value.requester == value.provider
        || value.input.len() != 32
        || value.output.len() != 32
        || value.offer.len() != 32
        || !(1..=32).contains(&value.units)
        || value.price != u64::from(value.units)
        || !matches!(value.work.as_str(), "whole-inference" | "stage1" | "stage2")
        || (value.work != "whole-inference" && value.units != 1)
        || !matches!(value.pricing_version, 1 | 2)
    {
        bail!("invalid work receipt");
    }
    dainet_store::manifest::validate_hash(&value.model)?;
    if value.pricing_version == 2 {
        dainet_store::manifest::validate_hash(&value.policy)?;
    }
    Ok(value)
}
pub fn settlement(value: &Settlement) -> Result<Receipt> {
    let receipt = receipt(&value.receipt)?;
    let signed = archived(&value.ack, 7)?;
    let ack: Ack = decode(&signed.body().payload)?;
    if signed.body().issuer != receipt.requester
        || ack.job != receipt.job
        || ack.receipt != hash(&value.receipt)
    {
        bail!("receipt acknowledgment binding");
    }
    Ok(receipt)
}
#[derive(Clone, Debug, Serialize)]
pub struct Job {
    pub id: String,
    pub model: String,
    pub role: String,
    pub state: String,
    pub deadline: u64,
    pub attempts: u32,
    pub provisional_units: u64,
}
pub fn transition(from: &str, to: &str) -> bool {
    if from == to {
        return true;
    }
    if matches!(
        from,
        "SETTLED" | "CANCELLED" | "EXPIRED" | "FAILED" | "DISPUTED"
    ) {
        return false;
    }
    if matches!(to, "CANCELLED" | "EXPIRED" | "FAILED" | "DISPUTED") {
        return true;
    }
    matches!(
        (from, to),
        ("CREATED", "ADVERTISED")
            | ("ADVERTISED", "OFFERED")
            | ("OFFERED", "RESERVED")
            | ("RESERVED", "RUNNING")
            | ("RUNNING", "VERIFYING")
            | ("VERIFYING", "SETTLED")
            | ("OFFERED" | "RESERVED" | "RUNNING", "ADVERTISED")
    )
}
pub struct Journal(Connection);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettlementInboxItem {
    pub id: Vec<u8>,
    pub operation: u32,
    pub issuer: Vec<u8>,
    pub intent: Vec<u8>,
    pub artifact: Vec<u8>,
    pub received: u64,
    pub expires: u64,
}
impl Journal {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        if path != Path::new(":memory:") {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        db.busy_timeout(std::time::Duration::from_secs(1))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
   CREATE TABLE IF NOT EXISTS work_metadata(version INTEGER PRIMARY KEY);INSERT OR IGNORE INTO work_metadata VALUES(1);
   CREATE TABLE IF NOT EXISTS work_sequences(kind INTEGER PRIMARY KEY,seq INTEGER NOT NULL);
   CREATE TABLE IF NOT EXISTS work_seen(issuer BLOB NOT NULL,kind INTEGER NOT NULL,seq INTEGER NOT NULL,nonce BLOB NOT NULL,id BLOB NOT NULL,expires INTEGER NOT NULL,UNIQUE(issuer,kind,seq),UNIQUE(issuer,nonce));
   CREATE TABLE IF NOT EXISTS jobs(id TEXT PRIMARY KEY,model TEXT NOT NULL,role TEXT NOT NULL,state TEXT NOT NULL,deadline INTEGER NOT NULL,attempts INTEGER NOT NULL DEFAULT 0,units INTEGER NOT NULL DEFAULT 0,spec BLOB NOT NULL);
   CREATE TABLE IF NOT EXISTS job_events(id INTEGER PRIMARY KEY,job TEXT NOT NULL,state TEXT NOT NULL,at INTEGER NOT NULL);
   CREATE TRIGGER IF NOT EXISTS work_no_update BEFORE UPDATE ON job_events BEGIN SELECT RAISE(ABORT,'append only'); END;
   CREATE TRIGGER IF NOT EXISTS work_no_delete BEFORE DELETE ON job_events BEGIN SELECT RAISE(ABORT,'append only'); END;
   CREATE TABLE IF NOT EXISTS work_receipts(job TEXT PRIMARY KEY,receipt BLOB NOT NULL,ack BLOB NOT NULL);
   CREATE TABLE IF NOT EXISTS settlement_inbox(id BLOB PRIMARY KEY,operation INTEGER NOT NULL,issuer BLOB NOT NULL,intent BLOB NOT NULL,artifact BLOB NOT NULL,received INTEGER NOT NULL,expires INTEGER NOT NULL);
   CREATE TABLE IF NOT EXISTS settlement_outbox(operation INTEGER NOT NULL,intent BLOB NOT NULL,artifact BLOB NOT NULL,envelope BLOB NOT NULL,expires INTEGER NOT NULL,PRIMARY KEY(operation,intent,artifact));
   CREATE TABLE IF NOT EXISTS settlement_provider_evidence(intent BLOB PRIMARY KEY CHECK(length(intent)=32),artifact BLOB NOT NULL CHECK(length(artifact)<=49152),created INTEGER NOT NULL);
   CREATE TABLE IF NOT EXISTS settlement_deliveries(operation INTEGER NOT NULL,intent BLOB NOT NULL CHECK(length(intent)=32),peer TEXT NOT NULL,artifact_hash BLOB NOT NULL CHECK(length(artifact_hash)=32),delivered INTEGER NOT NULL,PRIMARY KEY(operation,intent,peer,artifact_hash));
   CREATE TABLE IF NOT EXISTS settlement_votes(intent BLOB NOT NULL,phase INTEGER NOT NULL,work_id BLOB NOT NULL,start_nonce BLOB NOT NULL,artifact BLOB NOT NULL,created INTEGER NOT NULL,PRIMARY KEY(intent,phase,work_id));
   CREATE TABLE IF NOT EXISTS settlement_vote_attempts(intent BLOB NOT NULL,phase INTEGER NOT NULL,work_id BLOB NOT NULL,start_nonce BLOB NOT NULL,state TEXT NOT NULL,started INTEGER NOT NULL,PRIMARY KEY(intent,phase,work_id));")?;
        let version: u32 =
            db.query_row("SELECT max(version) FROM work_metadata", [], |r| r.get(0))?;
        if version != 1 {
            bail!("unsupported work journal version");
        }
        Ok(Self(db))
    }
    pub fn sign<T: Message>(
        &mut self,
        key: &Identity,
        kind: u32,
        expires: u64,
        value: &T,
    ) -> Result<Vec<u8>> {
        let tx = self.0.transaction()?;
        let previous: u64 = tx.query_row(
            "SELECT COALESCE((SELECT seq FROM work_sequences WHERE kind=?1),0)",
            [kind],
            |r| r.get(0),
        )?;
        let next = previous
            .checked_add(1)
            .filter(|n| *n <= i64::MAX as u64)
            .context("work sequence exhausted")?;
        tx.execute("INSERT INTO work_sequences VALUES(?1,?2) ON CONFLICT(kind) DO UPDATE SET seq=excluded.seq",params![kind,next])?;
        tx.commit()?;
        dainet_protocol::sign(key, kind, next, now()?, expires, value.encode_to_vec())
    }
    pub fn sign_settlement(
        &mut self,
        key: &Identity,
        operation: u32,
        at: u64,
        artifact: &dainet_protocol::settlement::Artifact,
    ) -> Result<Vec<u8>> {
        let kind = dainet_protocol::settlement::envelope_kind(operation)?;
        let expected_artifact_kind = kind - dainet_protocol::settlement::FIRST_ENVELOPE_KIND + 1;
        let artifact_bytes = artifact.encode_to_vec();
        ensure!(
            artifact.kind == expected_artifact_kind
                && artifact.intent.len() == 32
                && !artifact_bytes.is_empty()
                && artifact_bytes.len() <= 49_152,
            "invalid settlement outbox artifact"
        );
        let expires = at.checked_add(300).context("settlement expiry overflow")?;
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM settlement_outbox WHERE expires<=?1", [at])?;
        let existing: Option<Vec<u8>> = tx
            .query_row(
                "SELECT envelope FROM settlement_outbox WHERE operation=?1 AND intent=?2 AND artifact=?3",
                params![operation, artifact.intent, artifact_bytes],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(envelope) = existing {
            tx.commit()?;
            return Ok(envelope);
        }
        let count: u64 = tx.query_row("SELECT count(*) FROM settlement_outbox", [], |row| {
            row.get(0)
        })?;
        ensure!(count < 1024, "settlement outbox capacity");
        let previous: u64 = tx.query_row(
            "SELECT COALESCE((SELECT seq FROM work_sequences WHERE kind=?1),0)",
            [kind],
            |row| row.get(0),
        )?;
        let next = previous
            .checked_add(1)
            .filter(|value| *value <= i64::MAX as u64)
            .context("work sequence exhausted")?;
        let envelope = dainet_protocol::sign(key, kind, next, at, expires, artifact_bytes.clone())?;
        tx.execute("INSERT INTO work_sequences VALUES(?1,?2) ON CONFLICT(kind) DO UPDATE SET seq=excluded.seq",params![kind,next])?;
        tx.execute(
            "INSERT INTO settlement_outbox VALUES(?1,?2,?3,?4,?5)",
            params![
                operation,
                artifact.intent,
                artifact_bytes,
                envelope,
                expires
            ],
        )?;
        tx.commit()?;
        Ok(envelope)
    }
    /// Retain exactly one provider evidence artifact per funded intent before
    /// result submission. A retry may repeat the same bytes; replacement would
    /// conceal provider equivocation and is therefore rejected.
    pub fn save_provider_evidence(
        &mut self,
        intent: &[u8],
        artifact: &[u8],
        at: u64,
    ) -> Result<()> {
        ensure!(
            intent.len() == 32 && !artifact.is_empty() && artifact.len() <= 49_152,
            "invalid provider evidence"
        );
        let tx = self.0.transaction()?;
        let existing: Option<Vec<u8>> = tx
            .query_row(
                "SELECT artifact FROM settlement_provider_evidence WHERE intent=?1",
                [intent],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(existing) = existing {
            ensure!(existing == artifact, "conflicting provider evidence");
            tx.commit()?;
            return Ok(());
        }
        let count: u64 = tx.query_row(
            "SELECT count(*) FROM settlement_provider_evidence",
            [],
            |row| row.get(0),
        )?;
        ensure!(count < 1024, "provider evidence capacity");
        tx.execute(
            "INSERT INTO settlement_provider_evidence VALUES(?1,?2,?3)",
            params![intent, artifact, at],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn provider_evidence(&self, intent: &[u8]) -> Result<Option<Vec<u8>>> {
        ensure!(intent.len() == 32, "invalid provider evidence intent");
        Ok(self
            .0
            .query_row(
                "SELECT artifact FROM settlement_provider_evidence WHERE intent=?1",
                [intent],
                |row| row.get(0),
            )
            .optional()?)
    }
    pub fn settlement_delivered(
        &self,
        operation: u32,
        intent: &[u8],
        peer: &str,
        artifact_hash: &[u8; 32],
    ) -> Result<bool> {
        ensure!(
            (60..=66).contains(&operation)
                && intent.len() == 32
                && !peer.is_empty()
                && peer.len() <= 128,
            "invalid settlement delivery"
        );
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM settlement_deliveries WHERE operation=?1 AND intent=?2 AND peer=?3 AND artifact_hash=?4)",
            params![operation, intent, peer, artifact_hash],
            |row| row.get(0),
        )?)
    }
    pub fn save_settlement_delivery(
        &mut self,
        operation: u32,
        intent: &[u8],
        peer: &str,
        artifact_hash: &[u8; 32],
        at: u64,
    ) -> Result<()> {
        ensure!(
            (60..=66).contains(&operation)
                && intent.len() == 32
                && !peer.is_empty()
                && peer.len() <= 128,
            "invalid settlement delivery"
        );
        let tx = self.0.transaction()?;
        let count: u64 = tx.query_row("SELECT count(*) FROM settlement_deliveries", [], |row| {
            row.get(0)
        })?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM settlement_deliveries WHERE operation=?1 AND intent=?2 AND peer=?3 AND artifact_hash=?4)",
            params![operation, intent, peer, artifact_hash],
            |row| row.get(0),
        )?;
        ensure!(exists || count < 4096, "settlement delivery capacity");
        tx.execute(
            "INSERT OR IGNORE INTO settlement_deliveries VALUES(?1,?2,?3,?4,?5)",
            params![operation, intent, peer, artifact_hash, at],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn accept(&mut self, bytes: &[u8], kind: u32, at: u64) -> Result<VerifiedEnvelope> {
        let value = dainet_protocol::verify(bytes, kind, at)?;
        let b = value.body();
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM work_seen WHERE expires<=?1", [at])?;
        let seen: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM work_seen WHERE id=?1)",
            [value.id().as_slice()],
            |r| r.get(0),
        )?;
        if !seen {
            let count: u64 = tx.query_row("SELECT count(*) FROM work_seen", [], |r| r.get(0))?;
            if count >= 8192 {
                bail!("work replay cache full");
            }
            tx.execute(
                "INSERT INTO work_seen VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    b.issuer,
                    b.kind,
                    b.sequence,
                    b.nonce,
                    value.id().as_slice(),
                    b.expires_at
                ],
            )?;
        }
        tx.commit()?;
        Ok(value)
    }
    pub fn accept_settlement(
        &mut self,
        bytes: &[u8],
        kind: u32,
        operation: u32,
        intent: &[u8],
        artifact: &[u8],
        at: u64,
    ) -> Result<VerifiedEnvelope> {
        if !(60..=66).contains(&operation)
            || intent.len() != 32
            || artifact.is_empty()
            || artifact.len() > 49_152
        {
            bail!("invalid settlement inbox item");
        }
        let value = dainet_protocol::verify(bytes, kind, at)?;
        let body = value.body();
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM work_seen WHERE expires<=?1", [at])?;
        tx.execute("DELETE FROM settlement_inbox WHERE expires<=?1", [at])?;
        let existing: Option<(u32, Vec<u8>, Vec<u8>)> = tx
            .query_row(
                "SELECT operation,intent,artifact FROM settlement_inbox WHERE id=?1",
                [value.id().as_slice()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        if let Some(existing) = existing {
            ensure!(
                existing.0 == operation && existing.1 == intent && existing.2 == artifact,
                "conflicting settlement replay"
            );
            tx.commit()?;
            return Ok(value);
        }
        let replay_count: u64 =
            tx.query_row("SELECT count(*) FROM work_seen", [], |row| row.get(0))?;
        let inbox_count: u64 =
            tx.query_row("SELECT count(*) FROM settlement_inbox", [], |row| {
                row.get(0)
            })?;
        ensure!(
            replay_count < 8192 && inbox_count < 1024,
            "settlement replay or inbox capacity"
        );
        tx.execute(
            "INSERT INTO work_seen VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                body.issuer,
                body.kind,
                body.sequence,
                body.nonce,
                value.id().as_slice(),
                body.expires_at
            ],
        )?;
        tx.execute(
            "INSERT INTO settlement_inbox VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                value.id().as_slice(),
                operation,
                body.issuer,
                intent,
                artifact,
                at,
                body.expires_at
            ],
        )?;
        tx.commit()?;
        Ok(value)
    }
    pub fn settlement_inbox(&mut self, at: u64) -> Result<Vec<SettlementInboxItem>> {
        self.0
            .execute("DELETE FROM settlement_inbox WHERE expires<=?1", [at])?;
        let mut query = self.0.prepare(
            "SELECT id,operation,issuer,intent,artifact,received,expires FROM settlement_inbox ORDER BY received,id LIMIT 1024",
        )?;
        let values = query
            .query_map([], |row| {
                Ok(SettlementInboxItem {
                    id: row.get(0)?,
                    operation: row.get(1)?,
                    issuer: row.get(2)?,
                    intent: row.get(3)?,
                    artifact: row.get(4)?,
                    received: row.get(5)?,
                    expires: row.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(values)
    }
    /// Return a previously completed local committee vote. Unlike transport
    /// envelopes this record does not expire: recomputation is one funded work
    /// action and must not be repeated merely because the daemon restarted.
    pub fn settlement_vote(
        &self,
        intent: &[u8],
        phase: u32,
        work_id: &[u8],
        start_nonce: &[u8],
    ) -> Result<Option<Vec<u8>>> {
        ensure!(
            intent.len() == 32
                && matches!(phase, 1 | 2)
                && work_id.len() == 32
                && start_nonce.len() == 32,
            "invalid settlement vote key"
        );
        let value: Option<(Vec<u8>, Vec<u8>)> = self
            .0
            .query_row(
                "SELECT start_nonce,artifact FROM settlement_votes WHERE intent=?1 AND phase=?2 AND work_id=?3",
                params![intent, phase, work_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if let Some((stored_nonce, artifact)) = value {
            ensure!(
                stored_nonce == start_nonce,
                "conflicting finalized role start"
            );
            return Ok(Some(artifact));
        }
        Ok(None)
    }
    pub fn settlement_vote_counts(&self) -> Result<(u64, u64)> {
        let attempts: u64 =
            self.0
                .query_row("SELECT count(*) FROM settlement_vote_attempts", [], |row| {
                    row.get(0)
                })?;
        let completed: u64 = self.0.query_row(
            "SELECT count(*) FROM settlement_vote_attempts WHERE state='completed'",
            [],
            |row| row.get(0),
        )?;
        ensure!(completed <= attempts, "settlement vote journal corruption");
        Ok((attempts, completed))
    }
    /// Durably consume the one local execution opportunity attached to a funded
    /// committee start. `false` means this exact role work was already attempted;
    /// crashes and runtime failures intentionally do not trigger automatic reruns.
    pub fn begin_settlement_vote(
        &mut self,
        intent: &[u8],
        phase: u32,
        work_id: &[u8],
        start_nonce: &[u8],
        at: u64,
    ) -> Result<bool> {
        ensure!(
            intent.len() == 32
                && matches!(phase, 1 | 2)
                && work_id.len() == 32
                && start_nonce.len() == 32,
            "invalid settlement vote attempt"
        );
        let tx = self.0.transaction()?;
        let existing: Option<Vec<u8>> = tx
            .query_row(
                "SELECT start_nonce FROM settlement_vote_attempts WHERE intent=?1 AND phase=?2 AND work_id=?3",
                params![intent, phase, work_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(stored_nonce) = existing {
            ensure!(
                stored_nonce == start_nonce,
                "conflicting finalized role start"
            );
            tx.commit()?;
            return Ok(false);
        }
        let count: u64 =
            tx.query_row("SELECT count(*) FROM settlement_vote_attempts", [], |row| {
                row.get(0)
            })?;
        ensure!(count < 1024, "settlement vote attempt capacity");
        tx.execute(
            "INSERT INTO settlement_vote_attempts VALUES(?1,?2,?3,?4,'started',?5)",
            params![intent, phase, work_id, start_nonce, at],
        )?;
        tx.commit()?;
        Ok(true)
    }
    pub fn save_settlement_vote(
        &mut self,
        intent: &[u8],
        phase: u32,
        work_id: &[u8],
        start_nonce: &[u8],
        artifact: &[u8],
        at: u64,
    ) -> Result<()> {
        ensure!(
            intent.len() == 32
                && matches!(phase, 1 | 2)
                && work_id.len() == 32
                && start_nonce.len() == 32
                && !artifact.is_empty()
                && artifact.len() <= 49_152,
            "invalid settlement vote"
        );
        let tx = self.0.transaction()?;
        let existing: Option<(Vec<u8>, Vec<u8>)> = tx
            .query_row(
                "SELECT start_nonce,artifact FROM settlement_votes WHERE intent=?1 AND phase=?2 AND work_id=?3",
                params![intent, phase, work_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if let Some((stored_nonce, stored_artifact)) = existing {
            ensure!(
                stored_nonce == start_nonce && stored_artifact == artifact,
                "conflicting durable settlement vote"
            );
            tx.commit()?;
            return Ok(());
        }
        let count: u64 = tx.query_row("SELECT count(*) FROM settlement_votes", [], |row| {
            row.get(0)
        })?;
        ensure!(count < 1024, "settlement vote capacity");
        let attempted: Option<Vec<u8>> = tx
            .query_row(
                "SELECT start_nonce FROM settlement_vote_attempts WHERE intent=?1 AND phase=?2 AND work_id=?3",
                params![intent, phase, work_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(attempted_nonce) = attempted {
            ensure!(
                attempted_nonce == start_nonce,
                "conflicting settlement vote attempt"
            );
            tx.execute(
                "UPDATE settlement_vote_attempts SET state='completed' WHERE intent=?1 AND phase=?2 AND work_id=?3",
                params![intent, phase, work_id],
            )?;
        } else {
            let attempt_count: u64 =
                tx.query_row("SELECT count(*) FROM settlement_vote_attempts", [], |row| {
                    row.get(0)
                })?;
            ensure!(attempt_count < 1024, "settlement vote attempt capacity");
            tx.execute(
                "INSERT INTO settlement_vote_attempts VALUES(?1,?2,?3,?4,'completed',?5)",
                params![intent, phase, work_id, start_nonce, at],
            )?;
        }
        tx.execute(
            "INSERT INTO settlement_votes VALUES(?1,?2,?3,?4,?5,?6)",
            params![intent, phase, work_id, start_nonce, artifact, at],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn create(&mut self, spec: &Spec, role: &str) -> Result<()> {
        spec.validate(now()?)?;
        if !matches!(
            role,
            "local" | "requester" | "provider" | "pipeline" | "hybrid"
        ) {
            bail!("job role");
        }
        let tx = self.0.transaction()?;
        let count: u64 = tx.query_row("SELECT count(*) FROM jobs", [], |r| r.get(0))?;
        if count >= 4096 {
            bail!("job journal full");
        }
        tx.execute(
            "INSERT INTO jobs(id,model,role,state,deadline,spec) VALUES(?1,?2,?3,'CREATED',?4,?5)",
            params![
                spec.job,
                spec.model,
                role,
                spec.deadline,
                spec.encode_to_vec()
            ],
        )?;
        tx.execute(
            "INSERT INTO job_events(job,state,at) VALUES(?1,'CREATED',?2)",
            params![spec.job, now()?],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn set(&mut self, id: &str, state: &str) -> Result<()> {
        let tx = self.0.transaction()?;
        let old: String = tx.query_row("SELECT state FROM jobs WHERE id=?1", [id], |r| r.get(0))?;
        if !transition(&old, state) {
            bail!("invalid job transition");
        }
        if old != state {
            if state == "ADVERTISED" {
                let attempts: u32 =
                    tx.query_row("SELECT attempts FROM jobs WHERE id=?1", [id], |r| r.get(0))?;
                if attempts >= 3 {
                    bail!("job retry limit");
                }
            }
            tx.execute("UPDATE jobs SET state=?2,attempts=attempts+CASE WHEN ?2='ADVERTISED' THEN 1 ELSE 0 END WHERE id=?1",params![id,state])?;
            tx.execute(
                "INSERT INTO job_events(job,state,at) VALUES(?1,?2,?3)",
                params![id, state, now()?],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn get(&self, id: &str) -> Result<Job> {
        Ok(self.0.query_row(
            "SELECT id,model,role,state,deadline,attempts,units FROM jobs WHERE id=?1",
            [id],
            |r| {
                Ok(Job {
                    id: r.get(0)?,
                    model: r.get(1)?,
                    role: r.get(2)?,
                    state: r.get(3)?,
                    deadline: r.get(4)?,
                    attempts: r.get(5)?,
                    provisional_units: r.get(6)?,
                })
            },
        )?)
    }
    pub fn list(&self) -> Result<Vec<Job>> {
        let mut q = self
            .0
            .prepare("SELECT id FROM jobs ORDER BY rowid DESC LIMIT 128")?;
        let ids = q
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        ids.iter().map(|id| self.get(id)).collect()
    }
    pub fn recover(&mut self) -> Result<()> {
        let mut q=self.0.prepare("SELECT id FROM jobs WHERE state NOT IN ('SETTLED','CANCELLED','EXPIRED','FAILED','DISPUTED') LIMIT 4096")?;
        let ids = q
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        drop(q);
        for id in ids {
            let completed: bool = self.0.query_row(
                "SELECT EXISTS(SELECT 1 FROM work_receipts WHERE job=?1)",
                [&id],
                |r| r.get(0),
            )?;
            if !completed {
                self.set(&id, "FAILED")?;
            }
        }
        Ok(())
    }
    pub fn save_receipt(&mut self, bytes: &[u8], ack: &[u8]) -> Result<()> {
        let r = receipt(bytes)?;
        if !ack.is_empty() {
            settlement(&Settlement {
                receipt: bytes.to_vec(),
                ack: ack.to_vec(),
            })?;
        }
        let tx = self.0.transaction()?;
        let existing: Option<Vec<u8>> = tx
            .query_row(
                "SELECT receipt FROM work_receipts WHERE job=?1",
                [&r.job],
                |row| row.get(0),
            )
            .optional()?;
        if existing.as_ref().is_some_and(|old| old != bytes) {
            bail!("conflicting work receipt");
        }
        tx.execute("INSERT INTO work_receipts VALUES(?1,?2,?3) ON CONFLICT(job) DO UPDATE SET ack=CASE WHEN length(work_receipts.ack)=0 THEN excluded.ack ELSE work_receipts.ack END",params![r.job,bytes,ack])?;
        if !ack.is_empty() {
            let state: String =
                tx.query_row("SELECT state FROM jobs WHERE id=?1", [&r.job], |row| {
                    row.get(0)
                })?;
            if !matches!(state.as_str(), "VERIFYING" | "SETTLED") {
                bail!("work no longer awaiting acknowledgment");
            }
            tx.execute(
                "UPDATE jobs SET units=?2,state='SETTLED' WHERE id=?1",
                params![r.job, r.price],
            )?;
            if state != "SETTLED" {
                tx.execute(
                    "INSERT INTO job_events(job,state,at) VALUES(?1,'SETTLED',?2)",
                    params![r.job, now()?],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn receipts(&self) -> Result<Vec<Settlement>> {
        let mut q = self
            .0
            .prepare("SELECT receipt,ack FROM work_receipts ORDER BY rowid DESC LIMIT 4096")?;
        let rows = q
            .query_map([], |r| {
                Ok(Settlement {
                    receipt: r.get(0)?,
                    ack: r.get(1)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}
use rusqlite::OptionalExtension;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transitions_bound_retries_and_terminal_states() {
        assert!(transition("CREATED", "ADVERTISED"));
        assert!(!transition("CREATED", "RUNNING"));
        assert!(!transition("SETTLED", "RUNNING"));
        let mut j = Journal::open(Path::new(":memory:")).unwrap();
        let s = Spec {
            policy: String::new(),
            verification: 1,
            strategy: "whole".into(),
            job: id(),
            model: format!("blake3:{}", "0".repeat(64)),
            input: vec![0; 32],
            tokens: 4,
            budget: 4,
            deadline: now().unwrap() + 60,
        };
        j.create(&s, "requester").unwrap();
        for _ in 0..3 {
            j.set(&s.job, "ADVERTISED").unwrap();
            j.set(&s.job, "OFFERED").unwrap();
        }
        assert!(j.set(&s.job, "ADVERTISED").is_err());
        j.recover().unwrap();
        assert_eq!(j.get(&s.job).unwrap().state, "FAILED");
    }
    #[test]
    fn receipts_require_both_correct_parties() {
        let provider = Identity::generate();
        let requester = Identity::generate();
        let mut j = Journal::open(Path::new(":memory:")).unwrap();
        let r = Receipt {
            policy: String::new(),
            job: id(),
            model: format!("blake3:{}", "0".repeat(64)),
            requester: requester.public_key().to_vec(),
            provider: provider.public_key().to_vec(),
            input: vec![1; 32],
            output: vec![2; 32],
            offer: vec![3; 32],
            units: 4,
            price: 4,
            work: "whole-inference".into(),
            pricing_version: 1,
        };
        let bytes = j.sign(&provider, 6, now().unwrap() + 86400, &r).unwrap();
        let value = Ack {
            job: r.job,
            receipt: hash(&bytes),
        };
        let ack = j
            .sign(&requester, 7, now().unwrap() + 86400, &value)
            .unwrap();
        settlement(&Settlement {
            receipt: bytes.clone(),
            ack,
        })
        .unwrap();
        let wrong = j
            .sign(&provider, 7, now().unwrap() + 86400, &value)
            .unwrap();
        assert!(settlement(&Settlement {
            receipt: bytes,
            ack: wrong
        })
        .is_err());
    }
}
#[cfg(test)]
mod evidence_tests {
    use super::*;
    #[test]
    fn acknowledged_work_is_atomic_idempotent_and_survives_recovery() {
        let mut j = Journal::open(Path::new(":memory:")).unwrap();
        let provider = Identity::generate();
        let requester = Identity::generate();
        let spec = Spec {
            policy: String::new(),
            verification: 1,
            strategy: "whole".into(),
            job: id(),
            model: format!("blake3:{}", "0".repeat(64)),
            input: vec![0; 32],
            tokens: 4,
            budget: 4,
            deadline: now().unwrap() + 60,
        };
        j.create(&spec, "requester").unwrap();
        for state in ["ADVERTISED", "OFFERED", "RESERVED", "RUNNING", "VERIFYING"] {
            j.set(&spec.job, state).unwrap();
        }
        let receipt = Receipt {
            policy: String::new(),
            job: spec.job.clone(),
            model: spec.model,
            requester: requester.public_key().to_vec(),
            provider: provider.public_key().to_vec(),
            input: spec.input,
            output: vec![1; 32],
            offer: vec![2; 32],
            units: 4,
            price: 4,
            work: "whole-inference".into(),
            pricing_version: 1,
        };
        let bytes = j
            .sign(&provider, 6, now().unwrap() + 86400, &receipt)
            .unwrap();
        let ack = j
            .sign(
                &requester,
                7,
                now().unwrap() + 86400,
                &Ack {
                    job: spec.job.clone(),
                    receipt: hash(&bytes),
                },
            )
            .unwrap();
        j.save_receipt(&bytes, &ack).unwrap();
        j.save_receipt(&bytes, &ack).unwrap();
        j.recover().unwrap();
        let job = j.get(&spec.job).unwrap();
        assert_eq!(job.state, "SETTLED");
        assert_eq!(job.provisional_units, 4);
        assert_eq!(j.receipts().unwrap().len(), 1);
    }
    #[test]
    fn replay_cache_allows_reordered_unique_work_but_rejects_expiry() {
        let mut j = Journal::open(Path::new(":memory:")).unwrap();
        let key = Identity::generate();
        let at = now().unwrap();
        let value = Ack {
            job: id(),
            receipt: vec![],
        };
        let first = j.sign(&key, 8, at + 30, &value).unwrap();
        let second = j.sign(&key, 8, at + 30, &value).unwrap();
        j.accept(&second, 8, at).unwrap();
        j.accept(&first, 8, at).unwrap();
        j.accept(&first, 8, at).unwrap();
        assert!(j.accept(&first, 8, at + 30).is_err());
        assert!(j.accept(&first, 7, at).is_err());
    }

    #[test]
    fn settlement_inbox_is_bounded_context_after_signature_and_idempotent() {
        let mut journal = Journal::open(Path::new(":memory:")).unwrap();
        let key = Identity::generate();
        let at = now().unwrap();
        let intent = vec![3; 32];
        let artifact = dainet_protocol::settlement::Artifact {
            version: 1,
            kind: 1,
            network_id: "test".into(),
            profile_fingerprint: "11".repeat(32),
            intent: intent.clone(),
            payload: vec![4; 32],
            payer: vec![5; 32],
        }
        .encode_to_vec();
        let envelope = journal.sign(&key, 13, at + 30, &artifact).unwrap();
        journal
            .accept_settlement(&envelope, 13, 60, &intent, &artifact, at)
            .unwrap();
        journal
            .accept_settlement(&envelope, 13, 60, &intent, &artifact, at)
            .unwrap();
        assert!(journal
            .accept_settlement(&envelope, 13, 61, &intent, &artifact, at)
            .is_err());
        assert!(journal
            .accept_settlement(&envelope, 13, 60, &[0; 31], &artifact, at)
            .is_err());
    }

    #[test]
    fn settlement_outbox_reuses_exact_envelope_until_expiry() {
        let path = std::env::temp_dir().join(format!(
            "dainet-settlement-outbox-{}-{}.sqlite3",
            std::process::id(),
            hex::encode(rand::random::<[u8; 16]>())
        ));
        let key = Identity::generate();
        let at = now().unwrap();
        let artifact = dainet_protocol::settlement::Artifact {
            version: 1,
            kind: 3,
            network_id: "test".into(),
            profile_fingerprint: "11".repeat(32),
            intent: vec![3; 32],
            payload: vec![4; 32],
            payer: vec![5; 32],
        };
        let first = Journal::open(&path)
            .unwrap()
            .sign_settlement(&key, 62, at, &artifact)
            .unwrap();
        let retry = Journal::open(&path)
            .unwrap()
            .sign_settlement(&key, 62, at + 1, &artifact)
            .unwrap();
        assert_eq!(first, retry);
        let renewed = Journal::open(&path)
            .unwrap()
            .sign_settlement(&key, 62, at + 300, &artifact)
            .unwrap();
        assert_ne!(first, renewed);
        dainet_protocol::verify(&renewed, 15, at + 300).unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn completed_settlement_vote_survives_restart_and_rejects_conflicts() {
        let path = std::env::temp_dir().join(format!(
            "dainet-settlement-vote-{}-{}.sqlite3",
            std::process::id(),
            hex::encode(rand::random::<[u8; 16]>())
        ));
        let intent = [1; 32];
        let work_id = [2; 32];
        let nonce = [3; 32];
        let artifact = [4; 128];
        let mut initial = Journal::open(&path).unwrap();
        assert!(initial
            .begin_settlement_vote(&intent, 1, &work_id, &nonce, 6)
            .unwrap());
        assert_eq!(initial.settlement_vote_counts().unwrap(), (1, 0));
        assert!(!initial
            .begin_settlement_vote(&intent, 1, &work_id, &nonce, 7)
            .unwrap());
        initial
            .save_settlement_vote(&intent, 1, &work_id, &nonce, &artifact, 7)
            .unwrap();
        assert_eq!(initial.settlement_vote_counts().unwrap(), (1, 1));
        drop(initial);
        let mut restarted = Journal::open(&path).unwrap();
        assert!(!restarted
            .begin_settlement_vote(&intent, 1, &work_id, &nonce, 8)
            .unwrap());
        assert!(restarted
            .begin_settlement_vote(&intent, 1, &work_id, &[8; 32], 8)
            .is_err());
        assert_eq!(
            restarted
                .settlement_vote(&intent, 1, &work_id, &nonce)
                .unwrap(),
            Some(artifact.to_vec())
        );
        assert!(restarted
            .save_settlement_vote(&intent, 1, &work_id, &[8; 32], &artifact, 8)
            .is_err());
        assert!(restarted
            .save_settlement_vote(&intent, 1, &work_id, &nonce, &[9; 128], 8)
            .is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn provider_evidence_and_delivery_receipt_survive_restart() {
        let path = std::env::temp_dir().join(format!(
            "dainet-provider-evidence-{}-{}.sqlite3",
            std::process::id(),
            hex::encode(rand::random::<[u8; 16]>())
        ));
        let intent = [1; 32];
        let evidence = [2; 256];
        let digest: [u8; 32] = blake3::hash(&evidence).into();
        let peer = "12D3KooWJ7uY7h1Y5yP2xYQeXKJfVh8z6RTgKpSkAfakePeer";
        let mut initial = Journal::open(&path).unwrap();
        initial
            .save_provider_evidence(&intent, &evidence, 10)
            .unwrap();
        initial
            .save_provider_evidence(&intent, &evidence, 11)
            .unwrap();
        assert!(initial
            .save_provider_evidence(&intent, &[3; 256], 11)
            .is_err());
        assert!(!initial
            .settlement_delivered(61, &intent, peer, &digest)
            .unwrap());
        initial
            .save_settlement_delivery(61, &intent, peer, &digest, 12)
            .unwrap();
        drop(initial);

        let restarted = Journal::open(&path).unwrap();
        assert_eq!(
            restarted.provider_evidence(&intent).unwrap(),
            Some(evidence.to_vec())
        );
        assert!(restarted
            .settlement_delivered(61, &intent, peer, &digest)
            .unwrap());
        std::fs::remove_file(path).unwrap();
    }
}
