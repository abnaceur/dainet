//! Bounded local activity only; these records never authorize payment.
use crate::{Journal, Spec};
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use ed25519_dalek::{Signature, VerifyingKey};
use prost::Message;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use std::io::Read;

const DOMAIN: &[u8] = b"dainet/uncharged-local-history/v1\0";
const MAX_BYTES: usize = 131072;
type Head = (Vec<u8>, u64, u64, Vec<u8>);
#[derive(serde::Serialize)]
pub struct LocalHistorySummary {
    pub batches: u64,
    pub latest_ordinal: u64,
    pub checksum: String,
}
pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE local_history_head(id INTEGER PRIMARY KEY CHECK(id=1),owner BLOB NOT NULL CHECK(length(owner)=32),clock INTEGER NOT NULL CHECK(clock>=0),ordinal INTEGER NOT NULL CHECK(ordinal>=0),digest BLOB NOT NULL CHECK(length(digest)=32));
        CREATE TABLE local_history_archives(ordinal INTEGER PRIMARY KEY,payload BLOB NOT NULL CHECK(length(payload)<=131072),signature BLOB NOT NULL CHECK(length(signature)=64));
        CREATE TABLE local_history_permit(job TEXT PRIMARY KEY);
        CREATE TRIGGER local_history_head_no_delete BEFORE DELETE ON local_history_head BEGIN SELECT RAISE(ABORT,'local history floor'); END;
        CREATE TRIGGER local_history_head_monotonic BEFORE UPDATE ON local_history_head WHEN NEW.owner!=OLD.owner OR NEW.clock<OLD.clock OR NEW.ordinal<OLD.ordinal BEGIN SELECT RAISE(ABORT,'local history rollback'); END;
        CREATE TRIGGER local_history_archive_no_update BEFORE UPDATE ON local_history_archives BEGIN SELECT RAISE(ABORT,'immutable local history'); END;
        CREATE TRIGGER local_history_archive_no_delete BEFORE DELETE ON local_history_archives WHEN OLD.ordinal>(SELECT ordinal-32 FROM local_history_head WHERE id=1) BEGIN SELECT RAISE(ABORT,'retained local history'); END;
        DROP TRIGGER work_no_delete;
        CREATE TRIGGER work_no_delete BEFORE DELETE ON job_events WHEN NOT EXISTS(SELECT 1 FROM local_history_permit WHERE job=OLD.job) BEGIN SELECT RAISE(ABORT,'preserve job evidence'); END;
        CREATE TRIGGER jobs_no_delete BEFORE DELETE ON jobs WHEN NOT EXISTS(SELECT 1 FROM local_history_permit WHERE job=OLD.id) BEGIN SELECT RAISE(ABORT,'preserve job'); END;
        CREATE TRIGGER local_history_admission BEFORE INSERT ON jobs WHEN NEW.role='local' AND NEW.deadline<=(SELECT clock FROM local_history_head WHERE id=1) BEGIN SELECT RAISE(ABORT,'expired local admission'); END;
        CREATE INDEX jobs_local_retention ON jobs(role,state,deadline);")?;
    Ok(())
}
fn head(db: &Connection) -> Result<Option<Head>> {
    Ok(db
        .query_row(
            "SELECT owner,clock,ordinal,digest FROM local_history_head WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?)
}
fn verify_record(
    payload: &[u8],
    signature: &[u8],
    owner: &[u8; 32],
    ordinal: u64,
    previous: Option<&[u8]>,
) -> Result<(Vec<u8>, u64)> {
    ensure!(payload.len() <= MAX_BYTES, "local history record size");
    VerifyingKey::from_bytes(owner)?.verify_strict(
        &[DOMAIN, payload].concat(),
        &Signature::from_slice(signature)?,
    )?;
    let value: Value = serde_json::from_slice(payload)?;
    ensure!(
        serde_json::to_vec(&value)? == payload
            && value["version"] == 1
            && value["ordinal"] == ordinal
            && value["owner"] == hex::encode(owner),
        "local history record scope"
    );
    if let Some(previous) = previous {
        ensure!(
            value["previous"] == hex::encode(previous),
            "local history chain"
        );
    } else if ordinal == 1 {
        ensure!(
            value["previous"] == hex::encode([0; 32]),
            "local history origin"
        );
    }
    let jobs = value["jobs"].as_array().context("local history jobs")?;
    ensure!(
        !jobs.is_empty() && jobs.len() <= 32,
        "local history batch bound"
    );
    Ok((
        blake3::hash(payload).as_bytes().to_vec(),
        value["clock"].as_u64().context("local history clock")?,
    ))
}
fn records(db: &Connection, owner: &[u8; 32]) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
    let (key, clock, ordinal, digest) = head(db)?.context("local history not initialized")?;
    ensure!(key == owner, "local history identity changed");
    let count: u64 = db.query_row("SELECT count(*) FROM local_history_archives", [], |r| {
        r.get(0)
    })?;
    ensure!(count == ordinal.min(32), "local history interval bound");
    let mut query = db
        .prepare("SELECT ordinal,payload,signature FROM local_history_archives ORDER BY ordinal")?;
    let rows = query
        .query_map([], |r| {
            Ok((
                r.get::<_, u64>(0)?,
                r.get::<_, Vec<u8>>(1)?,
                r.get::<_, Vec<u8>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(
        rows.len() as u64 == ordinal.min(32),
        "local history interval"
    );
    let mut previous = None;
    let mut last_clock = 0;
    let mut result = Vec::new();
    for (index, (number, payload, signed)) in rows.into_iter().enumerate() {
        ensure!(
            number == ordinal.saturating_sub(32) + index as u64 + 1,
            "local history ordinal"
        );
        let (hash, at) = verify_record(&payload, &signed, owner, number, previous.as_deref())?;
        ensure!(at >= last_clock && at <= clock, "local history clock order");
        previous = Some(hash);
        last_clock = at;
        result.push((payload, signed));
    }
    ensure!(
        previous.unwrap_or_else(|| vec![0; 32]) == digest,
        "local history head mismatch"
    );
    Ok(result)
}
impl Journal {
    pub fn configure_local_history(&mut self, owner: &Identity, at: u64) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT OR IGNORE INTO local_history_head VALUES(1,?1,0,0,?2)",
            params![owner.public_key().as_slice(), [0u8; 32].as_slice()],
        )?;
        records(&tx, &owner.public_key())?;
        let (_, clock, _, _) = head(&tx)?.context("local history head")?;
        ensure!(at >= clock, "local history clock rollback");
        tx.execute("UPDATE local_history_head SET clock=?1 WHERE id=1", [at])?;
        tx.commit()?;
        Ok(())
    }
    pub fn archive_local_jobs(&mut self, owner: &Identity, at: u64) -> Result<u64> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (key, clock, ordinal, previous) = head(&tx)?.context("local history not configured")?;
        ensure!(
            key == owner.public_key() && at >= clock,
            "local history key or clock rollback"
        );
        let ids: Vec<String> = {
            let mut query=tx.prepare("SELECT id FROM jobs WHERE role='local' AND units=0 AND deadline<?1 AND state IN ('SETTLED','CANCELLED','EXPIRED','FAILED') AND NOT EXISTS(SELECT 1 FROM work_receipts WHERE job=jobs.id) AND id NOT IN (SELECT id FROM jobs WHERE role='local' AND state IN ('SETTLED','CANCELLED','EXPIRED','FAILED','DISPUTED') ORDER BY rowid DESC LIMIT 256) ORDER BY rowid LIMIT 32")?;
            let rows = query.query_map([at], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        tx.execute("UPDATE local_history_head SET clock=?1 WHERE id=1", [at])?;
        if ids.is_empty() {
            tx.commit()?;
            return Ok(0);
        }
        records(&tx, &owner.public_key())?;
        let mut jobs = Vec::new();
        for id in &ids {
            let (model, state, deadline, attempts, spec): (String, String, u64, u32, Vec<u8>) = tx
                .query_row(
                    "SELECT model,state,deadline,attempts,spec FROM jobs WHERE id=?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )?;
            let decoded = Spec::decode(spec.as_slice())?;
            ensure!(
                decoded.encode_to_vec() == spec
                    && decoded.budget == 0
                    && decoded.job == *id
                    && decoded.deadline == deadline
                    && decoded.model == model,
                "local job scope/budget"
            );
            let events: Vec<(String, u64)> = {
                let mut query =
                    tx.prepare("SELECT state,at FROM job_events WHERE job=?1 ORDER BY id")?;
                let rows = query.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            ensure!(
                !events.is_empty() && events.len() <= 32,
                "local event bound"
            );
            jobs.push(json!({"id":id,"model":model,"state":state,"deadline":deadline,"attempts":attempts,"spec":hex::encode(spec),"events":events}));
        }
        let ordinal = ordinal
            .checked_add(1)
            .filter(|n| *n <= i64::MAX as u64)
            .context("local history ordinal exhausted")?;
        let payload = serde_json::to_vec(
            &json!({"version":1,"owner":hex::encode(&key),"ordinal":ordinal,"clock":at,"previous":hex::encode(previous),"jobs":jobs}),
        )?;
        ensure!(payload.len() <= MAX_BYTES, "local archive size");
        let signature = owner.sign(&[DOMAIN, &payload].concat());
        tx.execute(
            "INSERT INTO local_history_archives VALUES(?1,?2,?3)",
            params![ordinal, payload, signature.as_slice()],
        )?;
        tx.execute(
            "UPDATE local_history_head SET ordinal=?1,digest=?2 WHERE id=1",
            params![ordinal, blake3::hash(&payload).as_bytes().as_slice()],
        )?;
        for id in &ids {
            tx.execute("INSERT INTO local_history_permit VALUES(?1)", [id])?;
            tx.execute("DELETE FROM job_events WHERE job=?1", [id])?;
            tx.execute("DELETE FROM jobs WHERE id=?1", [id])?;
            tx.execute("DELETE FROM local_history_permit WHERE job=?1", [id])?;
        }
        tx.execute(
            "DELETE FROM local_history_archives WHERE ordinal<=?1",
            [ordinal.saturating_sub(32)],
        )?;
        tx.commit()?;
        Ok(ids.len() as u64)
    }
    pub fn export_local_history(
        &mut self,
        owner: &[u8; 32],
        output: &mut impl std::io::Write,
    ) -> Result<LocalHistorySummary> {
        let tx = self.0.transaction()?;
        let rows = records(&tx, owner)?;
        let (_, _, ordinal, digest) = head(&tx)?.context("local history head")?;
        let value = json!({"version":1,"owner":hex::encode(owner),"ordinal":ordinal,"digest":hex::encode(digest),"records":rows.iter().map(|(p,s)|json!({"payload":hex::encode(p),"signature":hex::encode(s)})).collect::<Vec<_>>()});
        let bytes = serde_json::to_vec(&value)?;
        let summary = verify_local_history(&mut bytes.as_slice(), owner)?;
        output.write_all(&bytes)?;
        tx.commit()?;
        Ok(summary)
    }
}
pub fn verify_local_history(
    input: &mut impl std::io::Read,
    owner: &[u8; 32],
) -> Result<LocalHistorySummary> {
    let mut bytes = Vec::new();
    input.take((9 * 1024 * 1024) + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 9 * 1024 * 1024, "local history export bound");
    let value: Value = serde_json::from_slice(&bytes)?;
    ensure!(
        serde_json::to_vec(&value)? == bytes
            && value["version"] == 1
            && value["owner"] == hex::encode(owner),
        "local history export scope"
    );
    let ordinal = value["ordinal"].as_u64().context("local history ordinal")?;
    let rows = value["records"]
        .as_array()
        .context("local history records")?;
    ensure!(
        rows.len() as u64 == ordinal.min(32),
        "local history export interval"
    );
    let mut previous = None;
    let mut clock = 0;
    for (index, row) in rows.iter().enumerate() {
        let payload = hex::decode(row["payload"].as_str().context("local payload")?)?;
        let signed = hex::decode(row["signature"].as_str().context("local signature")?)?;
        let (hash, at) = verify_record(
            &payload,
            &signed,
            owner,
            ordinal.saturating_sub(32) + index as u64 + 1,
            previous.as_deref(),
        )?;
        ensure!(at >= clock, "local history clock order");
        previous = Some(hash);
        clock = at;
    }
    ensure!(
        value["digest"] == hex::encode(previous.unwrap_or_else(|| vec![0; 32])),
        "local export head"
    );
    Ok(LocalHistorySummary {
        batches: rows.len() as u64,
        latest_ordinal: ordinal,
        checksum: blake3::hash(&bytes).to_hex().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_local_history_preserves_active_and_financial_records_and_rejects_stale_tampering() {
        let path = std::env::temp_dir().join(format!("dainet-local-history-{}", crate::id()));
        let owner = Identity::generate();
        let at = crate::now().unwrap();
        let mut journal = Journal::open(&path).unwrap();
        journal.configure_local_history(&owner, at - 100).unwrap();
        // Reconstruct elapsed local activity, not executed ML or payment proof.
        for index in 0..1300 {
            let spec = Spec {
                job: format!("{index:032x}"),
                model: format!("blake3:{}", "11".repeat(32)),
                input: vec![1; 32],
                tokens: 1,
                budget: 0,
                deadline: at - 1,
                verification: 1,
                strategy: "whole".into(),
                policy: String::new(),
            };
            journal.0.execute("INSERT INTO jobs(id,model,role,state,deadline,spec) VALUES(?1,?2,'local','SETTLED',?3,?4)",params![spec.job,spec.model,spec.deadline,spec.encode_to_vec()]).unwrap();
            journal
                .0
                .execute(
                    "INSERT INTO job_events(job,state,at) VALUES(?1,'SETTLED',?2)",
                    params![spec.job, at - 2],
                )
                .unwrap();
        }
        let spec = Spec {
            job: crate::id(),
            model: format!("blake3:{}", "11".repeat(32)),
            input: vec![1; 32],
            tokens: 1,
            budget: 0,
            deadline: at + 600,
            verification: 1,
            strategy: "whole".into(),
            policy: String::new(),
        };
        journal.create(&spec, "local").unwrap();
        let mut private = spec.clone();
        private.job = crate::id();
        private.budget = 1;
        journal.create(&private, "provider").unwrap();
        assert!(journal.create(&private, "local").is_err());
        // A pre-existing receipt-bearing local row is conservatively retained.
        let protected = format!("{:032x}", 0);
        journal
            .0
            .execute(
                "INSERT INTO work_receipts VALUES(?1,X'01',X'02')",
                [&protected],
            )
            .unwrap();
        let mut other = Journal::open(&path).unwrap();
        let mut retired = 0;
        loop {
            let count = journal.archive_local_jobs(&owner, at).unwrap();
            retired += count;
            if count == 0 {
                break;
            }
        }
        assert_eq!(retired, 1043);
        assert!(journal.get(&spec.job).is_ok());
        assert!(journal.get(&private.job).is_ok());
        assert!(journal.get(&protected).is_ok());
        assert!(other.set(&format!("{:032x}", 1), "RUNNING").is_err());
        assert!(other.archive_local_jobs(&owner, at - 1).is_err());
        assert!(other
            .configure_local_history(&Identity::generate(), at)
            .is_err());
        let mut bytes = Vec::new();
        let summary = journal
            .export_local_history(&owner.public_key(), &mut bytes)
            .unwrap();
        assert_eq!(summary.batches, 32);
        assert_eq!(summary.latest_ordinal, 33);
        assert_eq!(
            verify_local_history(&mut bytes.as_slice(), &owner.public_key())
                .unwrap()
                .checksum,
            summary.checksum
        );
        assert!(
            verify_local_history(&mut bytes.as_slice(), &Identity::generate().public_key())
                .is_err()
        );
        let mut trailing = bytes.clone();
        trailing.push(b' ');
        assert!(verify_local_history(&mut trailing.as_slice(), &owner.public_key()).is_err());
        drop(journal);
        drop(other);
        let mut journal = Journal::open(&path).unwrap();
        journal.configure_local_history(&owner, at).unwrap();
        let mut again = Vec::new();
        journal
            .export_local_history(&owner.public_key(), &mut again)
            .unwrap();
        assert_eq!(bytes, again);
        journal.0.execute_batch("DROP TRIGGER local_history_archive_no_update; UPDATE local_history_archives SET signature=zeroblob(64) WHERE ordinal=(SELECT min(ordinal) FROM local_history_archives)").unwrap();
        assert!(journal.configure_local_history(&owner, at).is_err());
        drop(journal);
        std::fs::remove_file(path).unwrap();
    }
}
