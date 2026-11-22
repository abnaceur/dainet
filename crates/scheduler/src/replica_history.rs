//! Signed local consent history. Never peer execution or finality authority.
use crate::{public_replicas::Record, Journal};
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use ed25519_dalek::{Signature, VerifyingKey};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const DOMAIN: &[u8] = b"dainet/local-custody-consent-history/v1\0";
const BATCH_BYTES: usize = 1_048_576;
pub const MAX_EXPORT: usize = 68 * 1024 * 1024;
type Head = (Vec<u8>, u64, u64, Vec<u8>, u64);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    version: u32,
    owner: String,
    ordinal: u64,
    previous: String,
    clock: u64,
    retired_policies: u64,
    policies: Vec<Record>,
}
#[derive(Serialize)]
pub struct Summary {
    pub retained_batches: usize,
    pub latest_ordinal: u64,
    pub retired_policies: u64,
    pub checksum: String,
}
pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS replica_history_head(id INTEGER PRIMARY KEY CHECK(id=1),owner BLOB NOT NULL CHECK(length(owner)=32),clock INTEGER NOT NULL,ordinal INTEGER NOT NULL,digest BLOB NOT NULL CHECK(length(digest)=32),retired INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS replica_history_archives(ordinal INTEGER PRIMARY KEY,payload BLOB NOT NULL CHECK(length(payload)<=1048576),signature BLOB NOT NULL CHECK(length(signature)=64));
    CREATE TABLE IF NOT EXISTS replica_history_permit(id TEXT PRIMARY KEY);
    CREATE TRIGGER IF NOT EXISTS replica_history_head_no_delete BEFORE DELETE ON replica_history_head BEGIN SELECT RAISE(ABORT,'preserve consent replay floor'); END;
    CREATE TRIGGER IF NOT EXISTS replica_history_head_monotonic BEFORE UPDATE ON replica_history_head WHEN NEW.owner!=OLD.owner OR NEW.clock<OLD.clock OR NEW.ordinal<OLD.ordinal OR NEW.retired<OLD.retired BEGIN SELECT RAISE(ABORT,'consent history rollback'); END;
    CREATE TRIGGER IF NOT EXISTS replica_history_archive_no_update BEFORE UPDATE ON replica_history_archives BEGIN SELECT RAISE(ABORT,'immutable consent archive'); END;
    CREATE TRIGGER IF NOT EXISTS replica_history_archive_no_delete BEFORE DELETE ON replica_history_archives WHEN OLD.ordinal>(SELECT ordinal-32 FROM replica_history_head WHERE id=1) BEGIN SELECT RAISE(ABORT,'retained consent archive'); END;
    DROP TRIGGER replica_policy_preserved;
    CREATE TRIGGER replica_policy_preserved BEFORE DELETE ON public_replica_policies WHEN NOT EXISTS(SELECT 1 FROM replica_history_permit WHERE id=OLD.id) BEGIN SELECT RAISE(ABORT,'preserve replica ceiling'); END;
    DROP TRIGGER replica_attempt_preserved;
    CREATE TRIGGER replica_attempt_preserved BEFORE DELETE ON public_replica_attempts WHEN NOT EXISTS(SELECT 1 FROM replica_history_permit WHERE id=OLD.id) BEGIN SELECT RAISE(ABORT,'preserve replica attempt'); END;")?;
    Ok(())
}
fn head(db: &Connection) -> Result<Option<Head>> {
    Ok(db
        .query_row(
            "SELECT owner,clock,ordinal,digest,retired FROM replica_history_head WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?)
}
/// Called inside the same transaction as every spending-consent mutation.
pub(super) fn touch(db: &Connection, owner: &[u8], at: u64) -> Result<()> {
    ensure!(
        owner.len() == 32 && at <= i64::MAX as u64,
        "consent history clock/owner"
    );
    let existing_floor: u64 = db.query_row(
        "SELECT coalesce(max(clock_floor),0) FROM public_replica_policies",
        [],
        |r| r.get(0),
    )?;
    ensure!(at >= existing_floor, "consent history clock rollback");
    db.execute(
        "INSERT OR IGNORE INTO replica_history_head VALUES(1,?1,?2,0,?3,0)",
        params![owner, at, [0u8; 32].as_slice()],
    )?;
    let (key, floor, _, _, _) = head(db)?.context("consent history head")?;
    ensure!(
        key == owner && at >= floor,
        "consent history owner or clock rollback"
    );
    db.execute("UPDATE replica_history_head SET clock=?1 WHERE id=1", [at])?;
    Ok(())
}
fn eligible(record: &Record, at: u64) -> bool {
    at >= record.clock_floor
        && at.saturating_sub(record.policy.created) > 300
        && record.attempts.iter().all(|a| a.outcome.is_some())
        && (record.stopped
            || at >= record.policy.expires
            || record.attempts.len() >= record.policy.maximum_attempts as usize
            || record
                .allocated_ceiling
                .checked_add(record.policy.attempt_debit)
                .is_some_and(|n| n > record.policy.maximum_debit))
}
fn verify_batch(payload: &[u8], signature: &[u8], owner: &[u8; 32]) -> Result<Batch> {
    ensure!(payload.len() <= BATCH_BYTES, "consent archive batch size");
    VerifyingKey::from_bytes(owner)?.verify_strict(
        &[DOMAIN, payload].concat(),
        &Signature::from_slice(signature)?,
    )?;
    let batch: Batch = serde_json::from_slice(payload)?;
    ensure!(
        serde_json::to_vec(&batch)? == payload
            && batch.version == 1
            && batch.owner == hex::encode(owner)
            && batch.ordinal > 0
            && (1..=16).contains(&batch.policies.len())
            && batch.retired_policies >= batch.policies.len() as u64,
        "consent archive scope or bounds"
    );
    let mut ids = std::collections::BTreeSet::new();
    for record in &batch.policies {
        ensure!(
            record.policy.id()? == record.id
                && ids.insert(&record.id)
                && record.policy.payer == batch.owner
                && record.attempts.len() <= 32
                && record.allocated_ceiling <= record.policy.maximum_debit
                && eligible(record, batch.clock),
            "consent archive policy scope"
        );
    }
    Ok(batch)
}
pub fn verify_export(bytes: &[u8], owner: &[u8; 32]) -> Result<Summary> {
    ensure!(bytes.len() <= MAX_EXPORT, "consent archive export size");
    let value: Value = serde_json::from_slice(bytes)?;
    ensure!(
        value["version"] == 1 && value["owner"] == hex::encode(owner),
        "consent archive owner/version"
    );
    let ordinal = value["ordinal"]
        .as_u64()
        .context("consent archive ordinal")?;
    let rows = value["records"]
        .as_array()
        .context("consent archive records")?;
    ensure!(
        rows.len() as u64 == ordinal.min(32),
        "consent archive retained interval"
    );
    let mut previous = None;
    let mut clock = 0;
    let mut retired = 0;
    for (index, row) in rows.iter().enumerate() {
        let payload = hex::decode(row["payload"].as_str().context("consent payload")?)?;
        let signature = hex::decode(row["signature"].as_str().context("consent signature")?)?;
        let batch = verify_batch(&payload, &signature, owner)?;
        ensure!(
            batch.ordinal == ordinal.saturating_sub(32) + index as u64 + 1 && batch.clock >= clock,
            "consent archive order"
        );
        if let Some(ref digest) = previous {
            ensure!(
                batch.previous == *digest
                    && batch.retired_policies == retired + batch.policies.len() as u64,
                "consent archive chain/count"
            );
        } else if batch.ordinal == 1 {
            ensure!(
                batch.previous == hex::encode([0u8; 32]),
                "consent archive origin"
            );
        }
        clock = batch.clock;
        retired = batch.retired_policies;
        previous = Some(blake3::hash(&payload).to_hex().to_string());
    }
    let checksum = previous.unwrap_or_else(|| hex::encode([0u8; 32]));
    ensure!(value["digest"] == checksum, "consent archive head mismatch");
    Ok(Summary {
        retained_batches: rows.len(),
        latest_ordinal: ordinal,
        retired_policies: retired,
        checksum,
    })
}
impl Journal {
    pub fn export_replica_history(&self, owner: &[u8; 32]) -> Result<Vec<u8>> {
        let (key, _, ordinal, digest, retired) = head(&self.0)?.context("no consent history")?;
        ensure!(key == owner, "consent archive owner");
        let mut q = self.0.prepare(
            "SELECT payload,signature FROM replica_history_archives ORDER BY ordinal LIMIT 33",
        )?;
        let rows = q
            .query_map([], |r| {
                Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let bytes = serde_json::to_vec(
            &json!({"version":1,"owner":hex::encode(owner),"ordinal":ordinal,"digest":hex::encode(digest),"records":rows.into_iter().map(|(payload,signature)|json!({"payload":hex::encode(payload),"signature":hex::encode(signature)})).collect::<Vec<_>>()}),
        )?;
        ensure!(
            verify_export(&bytes, owner)?.retired_policies == retired,
            "consent archive cumulative count"
        );
        Ok(bytes)
    }
    pub fn retire_replica_history(&mut self, owner: &Identity, at: u64) -> Result<usize> {
        let rows = self.replica_policies()?;
        if rows.len() < 64 {
            return Ok(0);
        }
        let ids = rows
            .into_iter()
            .skip(16)
            .filter(|r| eligible(r, at))
            .rev()
            .take(16)
            .map(|r| r.id)
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Ok(0);
        }
        if head(&self.0)?.is_none() {
            let tx = self
                .0
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            touch(&tx, &owner.public_key(), at)?;
            tx.commit()?;
        }
        // Verify retained signatures and root before advancing them.
        self.export_replica_history(&owner.public_key())?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        touch(&tx, &owner.public_key(), at)?;
        let (_, _, ordinal, previous, retired) = head(&tx)?.context("consent history head")?;
        let mut policies = vec![];
        for id in ids {
            let (terms,stopped,allocated_ceiling,clock_floor,status):(Vec<u8>,bool,u64,u64,String)=tx.query_row("SELECT terms,stopped,allocated,clock_floor,status FROM public_replica_policies WHERE id=?1",[&id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
            let mut q=tx.prepare("SELECT slot,intent,provider,created,outcome FROM public_replica_attempts WHERE id=?1 ORDER BY rowid")?;
            let rows = q
                .query_map([&id], |r| {
                    Ok((
                        r.get(0)?,
                        r.get::<_, Vec<u8>>(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get::<_, Vec<u8>>(4)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let attempts = rows
                .into_iter()
                .map(|(slot, intent, provider, created, outcome)| {
                    Ok(crate::public_replicas::Attempt {
                        slot,
                        intent: hex::encode(intent),
                        provider,
                        created,
                        outcome: if outcome.is_empty() {
                            None
                        } else {
                            Some(serde_json::from_slice(&outcome)?)
                        },
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            let record = Record {
                id,
                policy: serde_json::from_slice(&terms)?,
                stopped,
                allocated_ceiling,
                clock_floor,
                status,
                attempts,
            };
            ensure!(
                eligible(&record, at) && record.policy.payer == hex::encode(owner.public_key()),
                "consent retirement stale or foreign"
            );
            policies.push(record);
        }
        let count = policies.len();
        let batch = Batch {
            version: 1,
            owner: hex::encode(owner.public_key()),
            ordinal: ordinal.checked_add(1).context("consent ordinal overflow")?,
            previous: hex::encode(previous),
            clock: at,
            retired_policies: retired
                .checked_add(count as u64)
                .context("consent count overflow")?,
            policies,
        };
        let payload = serde_json::to_vec(&batch)?;
        let signature = owner.sign(&[DOMAIN, payload.as_slice()].concat());
        verify_batch(&payload, &signature, &owner.public_key())?;
        tx.execute(
            "INSERT INTO replica_history_archives VALUES(?1,?2,?3)",
            params![batch.ordinal, payload, signature],
        )?;
        tx.execute(
            "UPDATE replica_history_head SET ordinal=?1,digest=?2,retired=?3 WHERE id=1",
            params![
                batch.ordinal,
                blake3::hash(&payload).as_bytes().as_slice(),
                batch.retired_policies
            ],
        )?;
        for record in &batch.policies {
            tx.execute(
                "INSERT INTO replica_history_permit VALUES(?1)",
                [&record.id],
            )?;
            tx.execute(
                "DELETE FROM public_replica_attempts WHERE id=?1",
                [&record.id],
            )?;
            tx.execute(
                "DELETE FROM public_replica_policies WHERE id=?1",
                [&record.id],
            )?;
        }
        tx.execute("DELETE FROM replica_history_permit", [])?;
        tx.execute(
            "DELETE FROM replica_history_archives WHERE ordinal<=?1",
            [batch.ordinal.saturating_sub(32)],
        )?;
        tx.commit()?;
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_consent_history_preserves_spending_and_rejects_retired_replay() {
        let owner = Identity::generate();
        let (mut policy, mut plan, mut funding) = crate::public_replicas::tests::fixture();
        policy.payer = hex::encode(owner.public_key());
        policy.maximum_attempts = 1;
        let spec = plan.specification.as_mut().unwrap();
        spec.payer = owner.public_key().to_vec();
        let job = spec.custody.as_mut().unwrap();
        job.payer = spec.payer.clone();
        spec.job = job.commitment().unwrap().to_vec();
        spec.intent = spec.scoped_intent().unwrap();
        funding.payer = spec.payer.clone();
        funding.job = spec.job.clone();
        funding.intent = spec.intent.clone();
        let path = std::env::temp_dir().join(format!("dainet-consent-history-{}", crate::id()));
        let mut j = Journal::open(&path).unwrap();
        let mut replay = None;
        for n in 0..81u64 {
            policy.nonce = blake3::hash(&n.to_le_bytes()).to_hex().to_string();
            let id = j.approve_replica_policy(&policy, 100).unwrap();
            if n == 0 {
                j.approve_replica_attempt(&id, 0, &plan, &funding, 100)
                    .unwrap();
            } else {
                j.stop_replica_policy(&id).unwrap();
            }
            if n == 1 {
                replay = Some(policy.clone());
            }
        }
        assert_eq!(j.retire_replica_history(&owner, 400).unwrap(), 0);
        assert_eq!(j.retire_replica_history(&owner, 401).unwrap(), 16);
        assert_eq!(j.replica_policies().unwrap().len(), 65);
        let pending = j.public_request(&funding.intent).unwrap();
        assert!(pending.outcome.is_empty() && !pending.cancel);
        let old = replay.unwrap();
        assert!(j
            .replica_policies()
            .unwrap()
            .iter()
            .all(|r| r.id != old.id().unwrap()));
        assert!(j.approve_replica_policy(&old, 200).is_err());
        assert!(j.approve_replica_policy(&old, 401).is_err());
        j.finish_public_request(
            &funding.intent,
            br#"{"status":"CANCELLED_BEFORE_SIGNING","finality":false,"charged":0,"refunded":0}"#,
        )
        .unwrap();
        assert_eq!(j.retire_replica_history(&owner, 402).unwrap(), 16);
        assert!(!j
            .public_request(&funding.intent)
            .unwrap()
            .outcome
            .is_empty());
        for round in 0..33u64 {
            let at = 1000 + round * 400;
            policy.created = at;
            policy.expires = at + 400;
            for n in 0..16u64 {
                policy.nonce = blake3::hash(&(100 + round * 16 + n).to_le_bytes())
                    .to_hex()
                    .to_string();
                let id = j.approve_replica_policy(&policy, at).unwrap();
                j.stop_replica_policy(&id).unwrap();
            }
            assert_eq!(j.retire_replica_history(&owner, at + 301).unwrap(), 16);
        }
        let bytes = j.export_replica_history(&owner.public_key()).unwrap();
        let summary = verify_export(&bytes, &owner.public_key()).unwrap();
        assert_eq!(summary.retained_batches, 32);
        assert_eq!(summary.latest_ordinal, 35);
        assert_eq!(summary.retired_policies, 560);
        assert!(verify_export(&bytes, &Identity::generate().public_key()).is_err());
        let mut damaged: Value = serde_json::from_slice(&bytes).unwrap();
        damaged["records"][0]["signature"] = json!("00".repeat(64));
        assert!(
            verify_export(&serde_json::to_vec(&damaged).unwrap(), &owner.public_key()).is_err()
        );
        assert!(j.0.execute("DELETE FROM replica_history_head", []).is_err());
        assert!(j
            .0
            .execute("UPDATE replica_history_head SET clock=0", [])
            .is_err());
        drop(j);
        let mut reopened = Journal::open(&path).unwrap();
        assert_eq!(
            reopened
                .export_replica_history(&owner.public_key())
                .unwrap(),
            bytes
        );
        assert!(reopened.approve_replica_policy(&old, 200).is_err());
        assert!(!reopened
            .public_request(&funding.intent)
            .unwrap()
            .outcome
            .is_empty());
        drop(reopened);
        std::fs::remove_file(path).unwrap();
    }
}
