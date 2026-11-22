//! Provider result claims remain subject to independent executed quorum review.
//! No caller-supplied digest, start or signature itself creates a reward.
use super::*;
impl DurableVerifier {
    #[allow(clippy::too_many_arguments)]
    pub fn sign_governed_validation_result(
        &mut self,
        job: &dainet_settlement::validation_work::ValidationJob,
        result: [u8; 32],
        start_nonce: [u8; 32],
        signer: &Identity,
        query: &ReferenceQuery,
        proofs: GovernedResultProofs<'_>,
        now: Time,
    ) -> Result<SignedGovernedResult> {
        let rules = 8;
        ensure!(result.iter().any(|b| *b != 0), "validation result missing");
        ensure!(
            signer.public_key().as_slice() == job.provider,
            "validation provider signing key"
        );
        fresh(&self.verifier, now)?;
        let snapshot = self.reference_snapshot_for_rules(rules, query, proofs.reference, now)?;
        let reservation = snapshot.reservation();
        let funding = reservation.funding.as_ref().context("validation funding")?;
        job.validate_funding(snapshot.assignment(), reservation)?;
        let root = snapshot.finalized();
        ensure!(
            reservation.remaining > 0
                && reservation.result.is_empty()
                && reservation.result_conflict.is_empty()
                && root
                    .state_height
                    .checked_add(1)
                    .is_some_and(|h| h < funding.provider_deadline),
            "validation result lifecycle/deadline"
        );
        let work_id = dainet_settlement::reference_funding::scoped_work_id(
            &funding.intent,
            1,
            &job.provider,
        )?;
        let start = reservation
            .starts
            .iter()
            .find(|s| s.work_id == work_id)
            .context("validation provider start")?;
        ensure!(
            start.nonce == start_nonce,
            "validation result start mismatch"
        );
        let account = proof::verify_account_for_rules(
            proofs.provider_account,
            &query.application_genesis,
            root.state_height,
            &root.root,
            &signer.public_key(),
            rules,
        )?;
        let sequence = account
            .sequence
            .checked_add(1)
            .context("validation result sequence exhausted")?;
        let command = Control {
            genesis: funding.reservation_genesis.clone(),
            issuer: job.provider.clone(),
            sequence,
            intent: funding.intent.clone(),
            action: 3,
            work_id: work_id.clone(),
            nonce: start.nonce.clone(),
            result: result.to_vec(),
        };
        let signed = SignedControl {
            signature: signer.sign(&control_signing_bytes(&command)).to_vec(),
            command: Some(command),
        };
        let bytes = ApplicationTransaction {
            kind: 2,
            payload: Operation {
                action: Some(operation::Action::Control(signed)),
            }
            .encode_to_vec(),
        }
        .encode_to_vec();
        ensure!(bytes.len() <= 4096, "validation result size");
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        let admitted:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM runtime_admissions WHERE intent=?1 AND work_id=?2 AND executor=?3 AND role=1 AND nonce=?4 AND job=?5 AND height<=?6)",
            params![funding.intent,work_id,job.provider,start.nonce,funding.job,root.proof_header_height],|r|r.get(0))?;
        ensure!(
            admitted,
            "validation result lacks durable exact execution admission"
        );
        crate::reference_cancel::exclusive_sequence(&tx, &job.provider, sequence, 3)?;
        let old:Option<SignedResultRecord>=tx.query_row("SELECT work_id,start_nonce,result,payload FROM signed_results WHERE provider=?1 AND sequence=?2",
            params![job.provider,sequence],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
        if let Some((old_work, old_nonce, old_result, payload)) = old {
            ensure!(
                old_work == work_id
                    && old_nonce == start.nonce
                    && old_result == result
                    && payload == bytes,
                "conflicting validation result"
            );
        } else {
            let count: u64 =
                tx.query_row("SELECT COUNT(*) FROM signed_results", [], |r| r.get(0))?;
            ensure!(
                count < 4096,
                "signed validation result capacity; preserve records"
            );
            tx.execute(
                "INSERT INTO signed_results VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    job.provider,
                    sequence,
                    work_id,
                    start.nonce,
                    result.as_slice(),
                    bytes
                ],
            )?;
        }
        tx.commit()?;
        Ok(SignedGovernedResult {
            bytes,
            sequence,
            result,
        })
    }
}
