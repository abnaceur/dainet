//! Replay state for opt-in discovery epochs, never financial authority.
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use dainet_protocol::{VerifiedEnvelope, CAPABILITY_EPOCH_SECONDS};
use ed25519_dalek::{Signature, VerifyingKey};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
};

const DOMAIN: &[u8] = b"dainet/capability-epoch-archive/v1\0";
const MAX_ROWS: u64 = 4096;
const RETAINED: u64 = 32;

pub struct Journal(Connection);
struct Head {
    owner: Vec<u8>,
    clock: u64,
    epoch: u64,
    accepted: u64,
    digest: Vec<u8>,
    ordinal: u64,
    archive: Vec<u8>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    version: u32,
    owner: Vec<u8>,
    ordinal: u64,
    epoch: u64,
    closed_at: u64,
    accepted: u64,
    digest: Vec<u8>,
    previous: Vec<u8>,
}
fn head(db: &Connection) -> Result<Head> {
    Ok(db.query_row(
        "SELECT owner,clock,epoch,accepted,digest,ordinal,archive FROM head WHERE id=1",
        [],
        |r| {
            Ok(Head {
                owner: r.get(0)?,
                clock: r.get(1)?,
                epoch: r.get(2)?,
                accepted: r.get(3)?,
                digest: r.get(4)?,
                ordinal: r.get(5)?,
                archive: r.get(6)?,
            })
        },
    )?)
}
fn signing(payload: &[u8]) -> Vec<u8> {
    let mut value = DOMAIN.to_vec();
    value.extend_from_slice(payload);
    value
}
fn digest(payload: &[u8], signature: &[u8]) -> Vec<u8> {
    let mut value = signing(payload);
    value.extend_from_slice(signature);
    blake3::hash(&value).as_bytes().to_vec()
}
fn archives(db: &Connection, owner: &[u8; 32]) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
    let h = head(db)?;
    let mut query =
        db.prepare("SELECT ordinal,payload,signature FROM archives ORDER BY ordinal LIMIT 33")?;
    let rows = query
        .query_map([], |r| {
            Ok((
                r.get::<_, u64>(0)?,
                r.get::<_, Vec<u8>>(1)?,
                r.get::<_, Vec<u8>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    verify_records(&h, rows, owner)
}
fn verify_records(
    h: &Head,
    rows: Vec<(u64, Vec<u8>, Vec<u8>)>,
    owner: &[u8; 32],
) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
    ensure!(
        h.owner == owner && h.digest.len() == 32 && h.archive.len() == 32,
        "capability journal owner or head"
    );
    ensure!(
        rows.len() as u64 == h.ordinal.min(RETAINED),
        "capability archive interval"
    );
    let mut previous = None;
    let mut last_epoch = None;
    let mut last_clock = 0;
    let mut output = Vec::new();
    for (index, (ordinal, payload, signature)) in rows.into_iter().enumerate() {
        ensure!(
            payload.len() <= 2048 && signature.len() == 64,
            "capability archive bounds"
        );
        let record: Archive = serde_json::from_slice(&payload)?;
        ensure!(
            serde_json::to_vec(&record)? == payload
                && record.version == 1
                && record.owner == owner
                && ordinal == h.ordinal.saturating_sub(RETAINED) + index as u64 + 1
                && record.ordinal == ordinal
                && record.epoch < h.epoch
                && record.epoch < record.closed_at / CAPABILITY_EPOCH_SECONDS
                && last_epoch.is_none_or(|old| record.epoch > old)
                && record.closed_at >= last_clock
                && record.closed_at <= h.clock
                && record.accepted > 0
                && record.digest.len() == 32
                && record.previous.len() == 32
                && previous.as_ref().is_none_or(|old| old == &record.previous)
                && (ordinal != 1 || record.previous == vec![0; 32]),
            "capability archive scope or chain"
        );
        VerifyingKey::from_bytes(owner)?
            .verify_strict(&signing(&payload), &Signature::from_slice(&signature)?)?;
        last_epoch = Some(record.epoch);
        last_clock = record.closed_at;
        previous = Some(digest(&payload, &signature));
        output.push((payload, signature));
    }
    ensure!(
        previous.unwrap_or_else(|| vec![0; 32]) == h.archive,
        "capability archive head mismatch"
    );
    Ok(output)
}
impl Journal {
    pub fn open(path: &Path, owner: &Identity) -> Result<Self> {
        if path != Path::new(":memory:") {
            match std::fs::symlink_metadata(path) {
                Ok(m) => ensure!(
                    m.is_file()
                        && m.uid() == rustix::process::getuid().as_raw()
                        && m.nlink() == 1
                        && m.permissions().mode() & 0o777 == 0o600,
                    "capability journal permissions"
                ),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        if path != Path::new(":memory:") {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        db.busy_timeout(std::time::Duration::from_secs(3))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        let version: u32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        ensure!(version <= 1, "capability journal version");
        if version == 0 {
            db.execute_batch("BEGIN IMMEDIATE;
                CREATE TABLE head(id INTEGER PRIMARY KEY CHECK(id=1),owner BLOB NOT NULL,clock INTEGER NOT NULL,epoch INTEGER NOT NULL,accepted INTEGER NOT NULL,digest BLOB NOT NULL,ordinal INTEGER NOT NULL,archive BLOB NOT NULL);
                CREATE TABLE sequences(issuer BLOB PRIMARY KEY,last INTEGER NOT NULL);
                CREATE TABLE nonces(issuer BLOB NOT NULL,nonce BLOB NOT NULL,expires INTEGER NOT NULL,PRIMARY KEY(issuer,nonce));
                CREATE INDEX nonce_expiry ON nonces(expires);
                CREATE TABLE archives(ordinal INTEGER PRIMARY KEY,payload BLOB NOT NULL,signature BLOB NOT NULL);
                CREATE TRIGGER head_no_delete BEFORE DELETE ON head BEGIN SELECT RAISE(ABORT,'preserve capability floor'); END;
                CREATE TRIGGER head_monotonic BEFORE UPDATE ON head WHEN NEW.owner!=OLD.owner OR NEW.clock<OLD.clock OR NEW.epoch<OLD.epoch OR NEW.ordinal<OLD.ordinal OR (NEW.epoch=OLD.epoch AND NEW.accepted<OLD.accepted) BEGIN SELECT RAISE(ABORT,'capability rollback'); END;
                CREATE TRIGGER archive_no_update BEFORE UPDATE ON archives BEGIN SELECT RAISE(ABORT,'immutable capability archive'); END;
                CREATE TRIGGER archive_no_delete BEFORE DELETE ON archives WHEN OLD.ordinal>(SELECT ordinal-32 FROM head WHERE id=1) BEGIN SELECT RAISE(ABORT,'retained capability archive'); END;
                PRAGMA user_version=1;COMMIT;")?;
        }
        db.execute(
            "INSERT OR IGNORE INTO head VALUES(1,?1,0,0,0,?2,0,?2)",
            params![owner.public_key().as_slice(), [0u8; 32].as_slice()],
        )?;
        archives(&db, &owner.public_key())?;
        Ok(Self(db))
    }
    pub fn accept(
        &mut self,
        owner: &Identity,
        envelope: &VerifiedEnvelope,
        now: u64,
    ) -> Result<()> {
        let b = envelope.body();
        let epoch = now / CAPABILITY_EPOCH_SECONDS;
        ensure!(
            b.version == 2
                && b.kind == 1
                && now <= i64::MAX as u64
                && b.expires_at > now
                && b.issued_at / CAPABILITY_EPOCH_SECONDS == epoch,
            "capability acceptance scope or expiry"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut h = head(&tx)?;
        ensure!(
            h.owner == owner.public_key() && now >= h.clock && epoch >= h.epoch,
            "capability owner or clock rollback"
        );
        if epoch > h.epoch {
            archives(&tx, &owner.public_key())?;
            if h.accepted > 0 {
                h.ordinal = h
                    .ordinal
                    .checked_add(1)
                    .context("capability archive ordinal overflow")?;
                let record = Archive {
                    version: 1,
                    owner: h.owner.clone(),
                    ordinal: h.ordinal,
                    epoch: h.epoch,
                    closed_at: now,
                    accepted: h.accepted,
                    digest: h.digest.clone(),
                    previous: h.archive,
                };
                let payload = serde_json::to_vec(&record)?;
                let signature = owner.sign(&signing(&payload));
                h.archive = digest(&payload, &signature);
                tx.execute(
                    "INSERT INTO archives VALUES(?1,?2,?3)",
                    params![h.ordinal, payload, signature.as_slice()],
                )?;
            }
            h.epoch = epoch;
            h.accepted = 0;
            h.digest = vec![0; 32];
            tx.execute("UPDATE head SET clock=?1,epoch=?2,accepted=0,digest=?3,ordinal=?4,archive=?5 WHERE id=1",params![now,epoch,&h.digest,h.ordinal,&h.archive])?;
            tx.execute("DELETE FROM sequences", [])?;
            tx.execute("DELETE FROM nonces", [])?;
            tx.execute(
                "DELETE FROM archives WHERE ordinal<=?1",
                [h.ordinal.saturating_sub(RETAINED)],
            )?;
        }
        tx.execute("DELETE FROM nonces WHERE expires<=?1", [now])?;
        let count: u64 = tx.query_row("SELECT count(*) FROM nonces", [], |r| r.get(0))?;
        ensure!(count < MAX_ROWS, "capability nonce capacity");
        let last: Option<u64> = tx
            .query_row(
                "SELECT last FROM sequences WHERE issuer=?1",
                [&b.issuer],
                |r| r.get(0),
            )
            .optional()?;
        ensure!(
            last.is_none_or(|value| b.sequence > value),
            "capability replay or sequence rollback"
        );
        if last.is_none() {
            let count: u64 = tx.query_row("SELECT count(*) FROM sequences", [], |r| r.get(0))?;
            ensure!(count < MAX_ROWS, "capability issuer capacity");
        }
        tx.execute(
            "INSERT INTO nonces VALUES(?1,?2,?3)",
            params![&b.issuer, &b.nonce, b.expires_at],
        )?;
        tx.execute("INSERT INTO sequences VALUES(?1,?2) ON CONFLICT(issuer) DO UPDATE SET last=excluded.last",params![&b.issuer,b.sequence])?;
        let mut transcript = h.digest;
        transcript.extend_from_slice(&envelope.id());
        transcript.extend_from_slice(&now.to_be_bytes());
        let next = h
            .accepted
            .checked_add(1)
            .context("capability counter overflow")?;
        tx.execute(
            "UPDATE head SET clock=?1,accepted=?2,digest=?3 WHERE id=1",
            params![now, next, blake3::hash(&transcript).as_bytes().as_slice()],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn check_clock(&self, owner: &Identity, now: u64) -> Result<()> {
        let h = head(&self.0)?;
        ensure!(
            h.owner == owner.public_key() && now >= h.clock,
            "capability owner or clock rollback"
        );
        Ok(())
    }
    /// Signed aggregate telemetry only; no import or execution authority.
    pub fn export(&self, owner: &Identity) -> Result<Vec<u8>> {
        let tx = self.0.unchecked_transaction()?;
        let records = archives(&tx, &owner.public_key())?;
        let h = head(&tx)?;
        let payload = serde_json::to_vec(&Export {
            version: 1,
            owner: hex::encode(owner.public_key()),
            clock: h.clock,
            epoch: h.epoch,
            ordinal: h.ordinal,
            archive: hex::encode(h.archive),
            records: records
                .into_iter()
                .map(|(p, s)| Sealed {
                    payload: hex::encode(p),
                    signature: hex::encode(s),
                })
                .collect(),
        })?;
        let mut material = EXPORT_DOMAIN.to_vec();
        material.extend_from_slice(&payload);
        let output = serde_json::to_vec(&Sealed {
            payload: hex::encode(payload),
            signature: hex::encode(owner.sign(&material)),
        })?;
        ensure!(output.len() <= MAX_EXPORT, "capability export bound");
        tx.commit()?;
        Ok(output)
    }
}

pub const MAX_EXPORT: usize = 512 * 1024;
const EXPORT_DOMAIN: &[u8] = b"dainet/capability-epoch-export/v1\0";
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sealed {
    payload: String,
    signature: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    version: u32,
    owner: String,
    clock: u64,
    epoch: u64,
    ordinal: u64,
    archive: String,
    records: Vec<Sealed>,
}
#[derive(Serialize)]
pub struct ExportSummary {
    pub records: usize,
    pub latest_ordinal: u64,
    pub latest_epoch: u64,
    pub aggregate_only: bool,
}
pub fn verify_export(bytes: &[u8], owner: &[u8; 32]) -> Result<ExportSummary> {
    ensure!(bytes.len() <= MAX_EXPORT, "capability export bound");
    let sealed: Sealed = serde_json::from_slice(bytes)?;
    ensure!(
        serde_json::to_vec(&sealed)? == bytes,
        "noncanonical capability export"
    );
    let payload = hex::decode(&sealed.payload)?;
    let signature = hex::decode(&sealed.signature)?;
    let mut material = EXPORT_DOMAIN.to_vec();
    material.extend_from_slice(&payload);
    VerifyingKey::from_bytes(owner)?
        .verify_strict(&material, &Signature::from_slice(&signature)?)?;
    let value: Export = serde_json::from_slice(&payload)?;
    ensure!(
        serde_json::to_vec(&value)? == payload
            && value.version == 1
            && value.owner == hex::encode(owner)
            && value.clock <= i64::MAX as u64
            && value.epoch == value.clock / CAPABILITY_EPOCH_SECONDS
            && value.records.len() <= RETAINED as usize,
        "capability export scope"
    );
    let h = Head {
        owner: owner.to_vec(),
        clock: value.clock,
        epoch: value.epoch,
        accepted: 0,
        digest: vec![0; 32],
        ordinal: value.ordinal,
        archive: hex::decode(value.archive)?,
    };
    let rows = value
        .records
        .into_iter()
        .enumerate()
        .map(|(index, row)| {
            Ok((
                value.ordinal.saturating_sub(RETAINED) + index as u64 + 1,
                hex::decode(row.payload)?,
                hex::decode(row.signature)?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let records = verify_records(&h, rows, owner)?;
    Ok(ExportSummary {
        records: records.len(),
        latest_ordinal: h.ordinal,
        latest_epoch: h.epoch,
        aggregate_only: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn envelope(key: &Identity, sequence: u64, at: u64) -> VerifiedEnvelope {
        dainet_protocol::verify(
            &dainet_protocol::sign_capability(key, sequence, at, vec![1]).unwrap(),
            1,
            at,
        )
        .unwrap()
    }
    #[test]
    fn bounded_churn_rollover_restart_replay_clock_and_archive_tampering() {
        let owner = Identity::generate();
        let other = Identity::generate();
        let path = std::env::temp_dir().join(format!(
            "dainet-capability-{}.sqlite3",
            hex::encode(owner.public_key())
        ));
        let mut journal = Journal::open(&path, &owner).unwrap();
        let mut stale = Journal::open(&path, &owner).unwrap();
        let saved = envelope(&other, 1, 300);
        journal.accept(&owner, &saved, 300).unwrap();
        assert!(journal.accept(&owner, &saved, 300).is_err());
        for _ in 1..MAX_ROWS {
            let key = Identity::generate();
            journal
                .accept(&owner, &envelope(&key, 1, 300), 300)
                .unwrap();
        }
        assert!(journal
            .accept(&owner, &envelope(&Identity::generate(), 1, 361), 361)
            .is_err());
        journal
            .accept(&owner, &envelope(&other, 1, 600), 600)
            .unwrap();
        assert!(stale.accept(&owner, &saved, 301).is_err());
        assert!(journal.accept(&owner, &saved, 600).is_err());
        assert!(journal
            .accept(&Identity::generate(), &envelope(&other, 2, 600), 600)
            .is_err());
        for epoch in 3..=35 {
            let at = epoch * CAPABILITY_EPOCH_SECONDS;
            journal
                .accept(&owner, &envelope(&other, 1, at), at)
                .unwrap();
        }
        let h = head(&journal.0).unwrap();
        assert_eq!(h.ordinal, 34);
        assert_eq!(archives(&journal.0, &owner.public_key()).unwrap().len(), 32);
        let count: u64 = journal
            .0
            .query_row("SELECT count(*) FROM sequences", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
        assert!(journal.0.execute("UPDATE head SET clock=0", []).is_err());
        assert!(journal.0.execute("DELETE FROM archives", []).is_err());
        let exported = journal.export(&owner).unwrap();
        assert!(exported.len() < MAX_EXPORT);
        assert_eq!(
            verify_export(&exported, &owner.public_key())
                .unwrap()
                .records,
            32
        );
        assert!(verify_export(&exported, &Identity::generate().public_key()).is_err());
        let mut corrupt = exported.clone();
        corrupt.push(b' ');
        assert!(verify_export(&corrupt, &owner.public_key()).is_err());
        let mut forged: Sealed = serde_json::from_slice(&exported).unwrap();
        forged.signature = "00".repeat(64);
        assert!(verify_export(&serde_json::to_vec(&forged).unwrap(), &owner.public_key()).is_err());
        drop(stale);
        drop(journal);
        assert!(Journal::open(&path, &Identity::generate()).is_err());
        let journal = Journal::open(&path, &owner).unwrap();
        assert_eq!(exported, journal.export(&owner).unwrap());
        journal.0.execute_batch("DROP TRIGGER archive_no_update;UPDATE archives SET signature=zeroblob(64) WHERE ordinal=(SELECT max(ordinal) FROM archives);").unwrap();
        assert!(journal.export(&owner).is_err());
        drop(journal);
        assert!(Journal::open(&path, &owner).is_err());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn legacy_envelopes_and_reused_live_nonces_do_not_cross_domains() {
        use prost::Message;
        let owner = Identity::generate();
        let peer = Identity::generate();
        let mut journal = Journal::open(Path::new(":memory:"), &owner).unwrap();
        let legacy = dainet_protocol::verify(
            &dainet_protocol::sign(&peer, 1, 1, 300, 360, vec![]).unwrap(),
            1,
            300,
        )
        .unwrap();
        assert!(journal.accept(&owner, &legacy, 300).is_err());
        let original = dainet_protocol::sign_capability(&peer, 1, 300, vec![]).unwrap();
        let verified = dainet_protocol::verify(&original, 1, 300).unwrap();
        journal.accept(&owner, &verified, 300).unwrap();
        let mut old = crate::Journal::open(Path::new(":memory:")).unwrap();
        assert!(old.accept(&verified, 300).is_err());
        let mut changed = dainet_protocol::SignedEnvelope::decode(original.as_slice()).unwrap();
        let b = changed.body.as_mut().unwrap();
        b.sequence = 2;
        let mut material = b"dainet/capability-envelope/v2\0".to_vec();
        material.extend(b.encode_to_vec());
        changed.signature = peer.sign(&material).to_vec();
        let verified = dainet_protocol::verify(&changed.encode_to_vec(), 1, 300).unwrap();
        assert!(journal.accept(&owner, &verified, 300).is_err());
    }
}
