//! Atomic local retry material. A stored completion is not finality or permission
//! to execute: the daemon revalidates it before resubmitting its exact signature.
use crate::Journal;
use anyhow::{ensure, Result};
use dainet_protocol::settlement::ProviderCompletion;
use rusqlite::{params, OptionalExtension, TransactionBehavior};

impl Journal {
    pub fn stage_provider_completion(
        &mut self,
        intent: &[u8],
        completion: &ProviderCompletion,
        at: u64,
    ) -> Result<()> {
        let artifact = &completion.evidence_artifact;
        let signed = &completion.result_transaction;
        ensure!(
            intent.len() == 32
                && !artifact.is_empty()
                && artifact.len() <= 49_152
                && !signed.is_empty()
                && signed.len() <= 4096,
            "provider completion bounds"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let old_evidence: Option<Vec<u8>> = tx
            .query_row(
                "SELECT artifact FROM settlement_provider_evidence WHERE intent=?1",
                [intent],
                |row| row.get(0),
            )
            .optional()?;
        let old_result: Option<Vec<u8>> = tx
            .query_row(
                "SELECT payload FROM settlement_provider_results WHERE intent=?1",
                [intent],
                |row| row.get(0),
            )
            .optional()?;
        ensure!(
            old_evidence.as_ref().is_none_or(|old| old == artifact)
                && old_result.as_ref().is_none_or(|old| old == signed),
            "conflicting staged provider completion"
        );
        if old_evidence.is_none() {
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
        }
        if old_result.is_none() {
            let count: u64 = tx.query_row(
                "SELECT count(*) FROM settlement_provider_results",
                [],
                |row| row.get(0),
            )?;
            ensure!(count < 1024, "provider result capacity");
            tx.execute(
                "INSERT INTO settlement_provider_results VALUES(?1,?2)",
                params![intent, signed],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn provider_completion(&self, intent: &[u8]) -> Result<Option<ProviderCompletion>> {
        ensure!(intent.len() == 32, "provider completion intent");
        Ok(self.0.query_row(
            "SELECT r.payload,e.artifact FROM settlement_provider_results r JOIN settlement_provider_evidence e USING(intent) WHERE r.intent=?1",
            [intent], |row| Ok(ProviderCompletion {
                result_transaction: row.get(0)?, evidence_artifact: row.get(1)?,
            }),
        ).optional()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_pair_survives_restart_and_rejects_conflicting_partial_updates() {
        let path = std::env::temp_dir().join(format!("dainet-completion-{}.sqlite3", crate::id()));
        let intent = [7; 32];
        let original = ProviderCompletion {
            result_transaction: vec![1; 32],
            evidence_artifact: vec![2; 64],
        };
        let mut first = Journal::open(&path).unwrap();
        let mut second = Journal::open(&path).unwrap();
        first
            .stage_provider_completion(&intent, &original, 1)
            .unwrap();
        let mut conflict = original.clone();
        conflict.result_transaction[0] ^= 1;
        assert!(second
            .stage_provider_completion(&intent, &conflict, 2)
            .is_err());
        conflict = original.clone();
        conflict.evidence_artifact[0] ^= 1;
        assert!(second
            .stage_provider_completion(&intent, &conflict, 2)
            .is_err());
        assert_eq!(
            second.provider_completion(&intent).unwrap(),
            Some(original.clone())
        );
        let invalid = ProviderCompletion {
            result_transaction: vec![0; 4097],
            ..original.clone()
        };
        assert!(second
            .stage_provider_completion(&[8; 32], &invalid, 2)
            .is_err());
        assert!(second.provider_evidence(&[8; 32]).unwrap().is_none());
        drop(first);
        drop(second);
        let mut reopened = Journal::open(&path).unwrap();
        reopened.recover().unwrap();
        assert_eq!(
            reopened.provider_completion(&intent).unwrap(),
            Some(original.clone())
        );
        reopened
            .stage_provider_completion(&intent, &original, 3)
            .unwrap();
        assert!(reopened.claim_dispatch().unwrap().is_none());
        drop(reopened);
        std::fs::remove_file(path).unwrap();
    }
}
