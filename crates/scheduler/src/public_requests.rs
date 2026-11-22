//! Confirmed requester state. No prompt is persisted by quote preview.
use crate::Journal;
use anyhow::{ensure, Context, Result};
use rusqlite::{params, OptionalExtension, TransactionBehavior};

pub struct PublicRequest {
    pub intent: Vec<u8>,
    pub plan: Vec<u8>,
    pub execution: Vec<u8>,
    pub funding: Vec<u8>,
    pub signed: Vec<u8>,
    pub cancel: bool,
    pub outcome: Vec<u8>,
    pub status: String,
}
fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PublicRequest> {
    Ok(PublicRequest {
        intent: row.get(0)?,
        plan: row.get(1)?,
        execution: row.get(2)?,
        funding: row.get(3)?,
        signed: row.get(4)?,
        cancel: row.get(5)?,
        outcome: row.get(6)?,
        status: row.get(7)?,
    })
}
impl Journal {
    pub fn closed_public_reservations(&self) -> Result<Vec<Vec<u8>>> {
        let mut query = self.0.prepare(
            "SELECT reservation FROM settlement_closed ORDER BY height,intent LIMIT 4096",
        )?;
        let result = query
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(result)
    }
    pub fn closed_public_assignment(&self, intent: &[u8]) -> Result<Option<Vec<u8>>> {
        ensure!(intent.len() == 32, "closed assignment intent");
        Ok(self
            .0
            .query_row(
                "SELECT assignment FROM settlement_closed_assignments WHERE intent=?1",
                [intent],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub fn closed_public_reservation(&self, intent: &[u8]) -> Result<Option<(u64, Vec<u8>)>> {
        Ok(self
            .0
            .query_row(
                "SELECT height,reservation FROM settlement_closed WHERE intent=?1",
                [intent],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }
    pub fn public_request(&self, intent: &[u8]) -> Result<PublicRequest> {
        self.0
            .query_row(
                "SELECT * FROM public_requests WHERE intent=?1",
                [intent],
                row,
            )
            .optional()?
            .context("unknown public request")
    }
    pub fn public_requests(&self, active: bool) -> Result<Vec<PublicRequest>> {
        let mut query = self.0.prepare("SELECT * FROM public_requests WHERE NOT ?1 OR length(outcome)=0 ORDER BY rowid DESC LIMIT 64")?;
        let result = query
            .query_map([active], row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(result)
    }
    pub fn approve_public_request(
        &mut self,
        intent: &[u8],
        plan: &[u8],
        execution: &[u8],
        funding: &[u8],
    ) -> Result<()> {
        ensure!(
            intent.len() == 32
                && !plan.is_empty()
                && plan.len() <= 24576
                && !execution.is_empty()
                && execution.len() <= 8192
                && !funding.is_empty()
                && funding.len() <= 16384,
            "public request bounds"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        insert_request(&tx, intent, plan, execution, funding)?;
        tx.commit()?;
        Ok(())
    }
    pub fn sign_public_request(&mut self, intent: &[u8], signed: &[u8]) -> Result<()> {
        ensure!(
            !signed.is_empty() && signed.len() <= 16384,
            "signed funding bounds"
        );
        ensure!(self.0.execute("UPDATE public_requests SET signed=?2 WHERE intent=?1 AND (length(signed)=0 OR signed=?2)",params![intent,signed])?==1,"signed funding changed");
        Ok(())
    }
    pub fn cancel_public_request(&mut self, intent: &[u8]) -> Result<()> {
        ensure!(
            self.0.execute(
                "UPDATE public_requests SET cancel=1 WHERE intent=?1",
                [intent]
            )? == 1,
            "unknown public request"
        );
        Ok(())
    }
    pub fn public_request_status(&mut self, intent: &[u8], status: &str) -> Result<()> {
        ensure!(status.len() <= 128, "request status bounds");
        self.0.execute(
            "UPDATE public_requests SET status=?2 WHERE intent=?1 AND length(outcome)=0",
            params![intent, status],
        )?;
        Ok(())
    }
    pub fn finish_public_request(&mut self, intent: &[u8], outcome: &[u8]) -> Result<()> {
        ensure!(
            !outcome.is_empty() && outcome.len() <= 60000,
            "public outcome bounds"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(tx.execute("UPDATE public_requests SET outcome=?2,status='FINALIZED' WHERE intent=?1 AND (length(outcome)=0 OR outcome=?2)",params![intent,outcome])?==1,"public outcome changed");
        tx.execute("UPDATE public_replica_attempts SET outcome=?2 WHERE intent=?1 AND (length(outcome)=0 OR outcome=?2)",params![intent,crate::public_replicas::outcome_summary(outcome)?])?;
        tx.execute("UPDATE public_pipeline_stages SET outcome=?2 WHERE intent=?1 AND (length(outcome)=0 OR outcome=?2)",params![intent,crate::public_replicas::outcome_summary(outcome)?])?;
        tx.commit()?;
        Ok(())
    }
    /// Accepted evidence survives transport expiry and settlement inbox retirement.
    pub fn public_result_artifacts(&self, intent: &[u8], provider: &[u8]) -> Result<Vec<Vec<u8>>> {
        let mut query=self.0.prepare("SELECT artifact FROM settlement_inbox WHERE intent=?1 AND issuer=?2 AND operation=61 ORDER BY received,id LIMIT 64")?;
        let result = query
            .query_map(params![intent, provider], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(result)
    }
}

pub(crate) fn insert_request(
    tx: &rusqlite::Transaction<'_>,
    intent: &[u8],
    plan: &[u8],
    execution: &[u8],
    funding: &[u8],
) -> Result<()> {
    let enabled: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM settlement_retention)",
        [],
        |r| r.get(0),
    )?;
    if enabled {
        use prost::Message;
        let terms = dainet_settlement::reference_funding::Funding::decode(funding)?;
        ensure!(
            terms.encode_to_vec() == funding && terms.intent == intent,
            "request funding scope"
        );
        crate::retention::register(tx, &terms, None)?;
    }
    let old = tx
        .query_row(
            "SELECT * FROM public_requests WHERE intent=?1",
            [intent],
            row,
        )
        .optional()?;
    if let Some(old) = old {
        ensure!(
            old.plan == plan && old.execution == execution && old.funding == funding,
            "confirmed request changed"
        );
    } else {
        let (total, active): (u64, u64) = tx.query_row(
            "SELECT count(*),coalesce(sum(length(outcome)=0),0) FROM public_requests",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure!(
            total < 4096 && active < 64,
            "public request history or active capacity"
        );
        tx.execute(
            "INSERT INTO public_requests(intent,plan,execution,funding) VALUES(?1,?2,?3,?4)",
            params![intent, plan, execution, funding],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message;
    #[test]
    fn late_closed_result_survives_restart_without_reopening_work() {
        use dainet_protocol::settlement::{Artifact, EvidenceReference};
        use dainet_settlement::reference_funding::{Funding, Reservation};
        let path = std::env::temp_dir().join(format!("dainet-late-result-{}", crate::id()));
        let provider = dainet_identity::Identity::generate();
        let payer = dainet_identity::Identity::generate();
        let at = crate::now().unwrap();
        let intent = vec![8; 32];
        let result = vec![9; 32];
        let closed = Reservation {
            funding: Some(Funding {
                payer: payer.public_key().to_vec(),
                provider: provider.public_key().to_vec(),
                intent: intent.clone(),
                ..Default::default()
            }),
            result: result.clone(),
            ..Default::default()
        };
        // This tests storage admission, not runtime or consensus verification.
        let artifact = Artifact {
            version: 1,
            kind: 2,
            network_id: "late-result-test".into(),
            profile_fingerprint: "11".repeat(32),
            intent: intent.clone(),
            payer: payer.public_key().to_vec(),
            payload: EvidenceReference {
                result,
                ..Default::default()
            }
            .encode_to_vec(),
        };
        let mut journal = Journal::open(&path).unwrap();
        journal
            .close_settlement(&intent, 10, &closed.encode_to_vec())
            .unwrap();
        drop(journal);
        let mut journal = Journal::open(&path).unwrap();
        for change in 0..4 {
            let mut bad = artifact.clone();
            match change {
                0 => bad.payer[0] ^= 1,
                1 => bad.intent[0] ^= 1,
                2 => bad.kind = 1,
                _ => {
                    bad.payload = EvidenceReference {
                        result: vec![10; 32],
                        ..Default::default()
                    }
                    .encode_to_vec()
                }
            }
            let bytes = bad.encode_to_vec();
            let signed =
                dainet_protocol::sign(&provider, 14, 1, at, at + 30, bytes.clone()).unwrap();
            assert!(journal
                .accept_settlement(&signed, 14, 61, &intent, &bytes, at)
                .is_err());
        }
        let bytes = artifact.encode_to_vec();
        let wrong = dainet_protocol::sign(&payer, 14, 1, at, at + 30, bytes.clone()).unwrap();
        assert!(journal
            .accept_settlement(&wrong, 14, 61, &intent, &bytes, at)
            .is_err());
        for sequence in 1..=2 {
            let signed =
                dainet_protocol::sign(&provider, 14, sequence, at, at + 30, bytes.clone()).unwrap();
            journal
                .accept_settlement(&signed, 14, 61, &intent, &bytes, at)
                .unwrap();
        }
        assert!(journal.settlement_inbox(at).unwrap().is_empty());
        assert_eq!(
            journal
                .public_result_artifacts(&intent, &provider.public_key())
                .unwrap(),
            vec![bytes.clone()]
        );
        let mut changed = artifact;
        let mut evidence = EvidenceReference::decode(changed.payload.as_slice()).unwrap();
        evidence.prompt = "changed".into();
        changed.payload = evidence.encode_to_vec();
        let changed = changed.encode_to_vec();
        let signed = dainet_protocol::sign(&provider, 14, 3, at, at + 30, changed.clone()).unwrap();
        assert!(journal
            .accept_settlement(&signed, 14, 61, &intent, &changed, at)
            .is_err());
        drop(journal);
        let journal = Journal::open(&path).unwrap();
        assert_eq!(
            journal
                .public_result_artifacts(&intent, &provider.public_key())
                .unwrap(),
            vec![bytes]
        );
        drop(journal);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn approval_retry_restart_cancellation_and_outcome_are_durable() {
        let path = std::env::temp_dir().join(format!("dainet-public-request-{}", crate::id()));
        let mut journal = Journal::open(&path).unwrap();
        let intent = [1; 32];
        journal
            .approve_public_request(&intent, b"plan", b"prompt", b"funding")
            .unwrap();
        journal
            .approve_public_request(&intent, b"plan", b"prompt", b"funding")
            .unwrap();
        assert!(journal
            .approve_public_request(&intent, b"plan", b"changed", b"funding")
            .is_err());
        journal.sign_public_request(&intent, b"signed").unwrap();
        journal.cancel_public_request(&intent).unwrap();
        drop(journal);
        let mut journal = Journal::open(&path).unwrap();
        let request = journal.public_request(&intent).unwrap();
        assert!(request.cancel);
        assert_eq!(request.signed, b"signed");
        assert!(journal.sign_public_request(&intent, b"changed").is_err());
        journal.finish_public_request(&intent, b"outcome").unwrap();
        journal.finish_public_request(&intent, b"outcome").unwrap();
        assert!(journal
            .finish_public_request(&intent, b"different")
            .is_err());
        assert!(journal.public_requests(true).unwrap().is_empty());
        assert_eq!(journal.public_requests(false).unwrap().len(), 1);
        drop(journal);
        std::fs::remove_file(path).unwrap();
    }
}
