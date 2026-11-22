//! Immutable signed observations, never authority to restart a timed lease.
use crate::Journal;
use anyhow::{ensure, Result};
use dainet_settlement::custody_work::ReviewEvidence;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS settlement_custody_reviews(intent BLOB NOT NULL CHECK(length(intent)=32),work_id BLOB NOT NULL CHECK(length(work_id)=32),payload BLOB NOT NULL CHECK(length(payload)>0 AND length(payload)<=20000),PRIMARY KEY(intent,work_id));
        CREATE TRIGGER IF NOT EXISTS settlement_custody_reviews_no_update BEFORE UPDATE ON settlement_custody_reviews BEGIN SELECT RAISE(ABORT,'immutable custody observation'); END;
        CREATE TRIGGER IF NOT EXISTS settlement_custody_reviews_no_delete BEFORE DELETE ON settlement_custody_reviews WHEN NOT EXISTS(SELECT 1 FROM settlement_retirement_permit WHERE intent=OLD.intent) BEGIN SELECT RAISE(ABORT,'preserve custody observation'); END;")?;
    Ok(())
}
impl Journal {
    /// Caller obtains these bytes from the private completed observer or verifies
    /// their original funded historical scope. Saving supplies no execution grant.
    pub fn save_custody_review(&mut self, intent: &[u8], bytes: &[u8]) -> Result<()> {
        let evidence = ReviewEvidence::decode_canonical(bytes)?;
        let c = evidence.validate()?;
        ensure!(
            intent.len() == 32 && c.offer.as_ref().is_some_and(|o| o.intent == intent),
            "custody history intent mismatch"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let old: Option<Vec<u8>> = tx
            .query_row(
                "SELECT payload FROM settlement_custody_reviews WHERE intent=?1 AND work_id=?2",
                params![intent, c.work_id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(old) = old {
            ensure!(old == bytes, "custody history changed");
        } else {
            let count: u64 =
                tx.query_row("SELECT count(*) FROM settlement_custody_reviews", [], |r| {
                    r.get(0)
                })?;
            let scoped: u64 = tx.query_row(
                "SELECT count(*) FROM settlement_custody_reviews WHERE intent=?1",
                [intent],
                |r| r.get(0),
            )?;
            ensure!(
                count < 4096 && scoped < 16,
                "custody history capacity; preserve observations"
            );
            tx.execute(
                "INSERT INTO settlement_custody_reviews VALUES(?1,?2,?3)",
                params![intent, c.work_id, bytes],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn custody_reviews(&self, intent: &[u8]) -> Result<Vec<Vec<u8>>> {
        ensure!(intent.len() == 32, "custody history intent");
        let mut q = self.0.prepare("SELECT payload FROM settlement_custody_reviews WHERE intent=?1 ORDER BY work_id LIMIT 17")?;
        let values = q
            .query_map([intent], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<Vec<u8>>>>()?;
        ensure!(values.len() <= 16, "custody history count");
        for bytes in &values {
            ReviewEvidence::decode_canonical(bytes)?;
        }
        Ok(values)
    }
}
