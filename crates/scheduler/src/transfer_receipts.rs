//! Immutable exact transfer receipts. They never authorize another delivery.
use crate::Journal;
use anyhow::{ensure, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS settlement_transfer_receipts(intent BLOB PRIMARY KEY CHECK(length(intent)=32),job BLOB NOT NULL CHECK(length(job)>0 AND length(job)<=8192),receipt BLOB NOT NULL CHECK(length(receipt)>0 AND length(receipt)<=1024));
        CREATE TRIGGER IF NOT EXISTS settlement_transfer_receipts_no_update BEFORE UPDATE ON settlement_transfer_receipts BEGIN SELECT RAISE(ABORT,'immutable transfer receipt'); END;
        CREATE TRIGGER IF NOT EXISTS settlement_transfer_receipts_no_delete BEFORE DELETE ON settlement_transfer_receipts WHEN NOT EXISTS(SELECT 1 FROM settlement_retirement_permit WHERE intent=OLD.intent) BEGIN SELECT RAISE(ABORT,'preserve transfer receipt'); END;")?;
    Ok(())
}
impl Journal {
    pub fn transfer_dispatch(&self, intent: &[u8]) -> Result<Option<Vec<u8>>> {
        ensure!(intent.len() == 32, "transfer dispatch intent");
        Ok(self
            .0
            .query_row(
                "SELECT request FROM settlement_dispatch WHERE intent=?1",
                [intent],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn transfer_receipt(&self, intent: &[u8]) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
        ensure!(intent.len() == 32, "transfer receipt intent");
        Ok(self
            .0
            .query_row(
                "SELECT job,receipt FROM settlement_transfer_receipts WHERE intent=?1",
                [intent],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }
    /// Caller authenticates finalized funding and verifies the actual receipt.
    /// Registration/retirement guards reject retired or unknown scoped records.
    pub fn save_transfer_receipt(
        &mut self,
        intent: &[u8],
        job: &[u8],
        receipt: &[u8],
    ) -> Result<()> {
        use dainet_settlement::service_work::{
            SignedTransferReceipt, TransferEvidence, TransferJob,
        };
        use prost::Message;
        ensure!(
            intent.len() == 32 && !receipt.is_empty() && receipt.len() <= 1024,
            "transfer receipt bounds"
        );
        let evidence = TransferEvidence {
            version: 3,
            job: Some(TransferJob::decode_canonical(job)?),
            receipt: receipt.to_vec(),
        };
        evidence.validate()?;
        ensure!(
            SignedTransferReceipt::decode(receipt)?
                .receipt
                .is_some_and(|r| r.intent == intent),
            "transfer receipt intent mismatch"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let old: Option<(Vec<u8>, Vec<u8>)> = tx
            .query_row(
                "SELECT job,receipt FROM settlement_transfer_receipts WHERE intent=?1",
                [intent],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((old_job, old_receipt)) = old {
            ensure!(
                old_job == job && old_receipt == receipt,
                "transfer receipt changed"
            );
        } else {
            let count: u64 = tx.query_row(
                "SELECT count(*) FROM settlement_transfer_receipts",
                [],
                |r| r.get(0),
            )?;
            ensure!(count < 4096, "transfer receipt capacity; preserve history");
            tx.execute(
                "INSERT INTO settlement_transfer_receipts VALUES(?1,?2,?3)",
                params![intent, job, receipt],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dainet_identity::Identity;
    use dainet_settlement::service_work::*;
    use prost::Message;
    #[test]
    fn transfer_acknowledgment_is_immutable_restart_safe_and_preserved_on_migration() {
        let path = std::env::temp_dir().join(format!(
            "dainet-transfer-journal-{}.sqlite",
            hex::encode(rand::random::<[u8; 16]>())
        ));
        let payer = Identity::generate();
        let provider = Identity::generate();
        let job = TransferJob {
            version: 1,
            genesis: vec![1; 32],
            reservation_genesis: vec![2; 32],
            assignment: vec![3; 32],
            model: vec![4; 32],
            payer: payer.public_key().to_vec(),
            provider: provider.public_key().to_vec(),
            recipient: payer.public_key().to_vec(),
            request_nonce: vec![5; 32],
            chunks: vec![TransferChunk {
                digest: vec![6; 32],
                bytes: 7,
            }],
        };
        let intent = [8; 32];
        let receipt = TransferReceipt {
            version: 1,
            job: job.commitment().unwrap().to_vec(),
            intent: intent.to_vec(),
            work_id: vec![9; 32],
            start_nonce: vec![10; 32],
            bytes: 7,
        };
        let receipt = SignedTransferReceipt {
            signature: payer
                .sign(&transfer_receipt_signing_bytes(&receipt))
                .to_vec(),
            receipt: Some(receipt),
        }
        .encode_to_vec();
        let mut journal = Journal::open(&path).unwrap();
        journal
            .0
            .execute("DELETE FROM work_metadata WHERE version>=4", [])
            .unwrap();
        drop(journal);
        journal = Journal::open(&path).unwrap();
        assert_eq!(
            journal
                .0
                .query_row("SELECT max(version) FROM work_metadata", [], |r| r
                    .get::<_, u32>(0))
                .unwrap(),
            9
        );
        journal
            .save_transfer_receipt(&intent, &job.encode_to_vec(), &receipt)
            .unwrap();
        journal
            .save_transfer_receipt(&intent, &job.encode_to_vec(), &receipt)
            .unwrap();
        assert!(journal
            .save_transfer_receipt(&[11; 32], &job.encode_to_vec(), &receipt)
            .is_err());
        let mut forged = receipt.clone();
        *forged.last_mut().unwrap() ^= 1;
        assert!(journal
            .save_transfer_receipt(&intent, &job.encode_to_vec(), &forged)
            .is_err());
        let mut changed = job.clone();
        changed.request_nonce = vec![12; 32];
        assert!(journal
            .save_transfer_receipt(&intent, &changed.encode_to_vec(), &receipt)
            .is_err());
        assert!(journal
            .0
            .execute("DELETE FROM settlement_transfer_receipts", [])
            .is_err());
        assert!(journal
            .0
            .execute("UPDATE settlement_transfer_receipts SET receipt=X'01'", [])
            .is_err());
        drop(journal);
        let journal = Journal::open(&path).unwrap();
        assert_eq!(
            journal.transfer_receipt(&intent).unwrap(),
            Some((job.encode_to_vec(), receipt))
        );
        drop(journal);
        std::fs::remove_file(path).unwrap();
    }
}
