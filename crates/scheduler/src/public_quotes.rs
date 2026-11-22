//! Bounded local record of issued prices. These records authorize no execution;
//! callers still authenticate the funded reservation and one-use ordered start.
use crate::Journal;
use anyhow::{ensure, Result};
use rusqlite::{params, OptionalExtension, TransactionBehavior};

impl Journal {
    pub fn issued_quote(&self, intent: &[u8], role: u32) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
        Ok(self
            .0
            .query_row(
                "SELECT specification,envelope FROM public_quotes WHERE intent=?1 AND role=?2",
                params![intent, role],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?)
    }
    pub fn record_quote(
        &mut self,
        spec: &dainet_protocol::public_work::Specification,
        role: u32,
        envelope: &[u8],
        height: u64,
    ) -> Result<()> {
        use prost::Message;
        ensure!(
            spec.intent.len() == 32
                && spec.payer.len() == 32
                && spec.encoded_len()
                    <= match spec.version {
                        6 => dainet_protocol::public_work::MAX_SPECIFICATION,
                        5 => 4096,
                        _ => 2048,
                    }
                && (1..=3).contains(&role)
                && !envelope.is_empty()
                && envelope.len() <= 2048
                && spec.final_deadline > height
                && spec.final_deadline - height <= 10_000,
            "issued quote bounds"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM public_quotes WHERE deadline<=?1", [height])?;
        let total: u64 =
            tx.query_row("SELECT count(*) FROM public_quotes", [], |row| row.get(0))?;
        let owner: u64 = tx.query_row(
            "SELECT count(*) FROM public_quotes WHERE payer=?1",
            [&spec.payer],
            |row| row.get(0),
        )?;
        ensure!(total < 1024 && owner < 8, "issued quote capacity");
        tx.execute(
            "INSERT INTO public_quotes VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                &spec.intent,
                role,
                &spec.payer,
                spec.encode_to_vec(),
                envelope,
                spec.final_deadline
            ],
        )?;
        tx.commit()?;
        Ok(())
    }
}
