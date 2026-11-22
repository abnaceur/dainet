//! Fresh, proof-bound payer cancellation with durable cross-role sequence exclusion.
use crate::{
    journal::{guard, observe_work_time, DurableVerifier},
    reference::{ReferenceProofs, ReferenceQuery},
};
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use dainet_settlement::reference_funding::{control_signing_bytes, Control, SignedControl};
use prost::Message;
use rusqlite::{params, OptionalExtension, Transaction, TransactionBehavior};
use tendermint::Time;

/// All public signing paths share one account sequence, even when an owner is
/// payer on one job and a provider/reviewer on another. Called under IMMEDIATE.
pub(crate) fn exclusive_sequence(
    tx: &Transaction<'_>,
    key: &[u8],
    sequence: u64,
    kind: u32,
) -> Result<()> {
    let occupied:bool=tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM funding_authorizations WHERE payer=?1 AND sequence=?2 AND ?3!=1 AND intent NOT IN (SELECT intent FROM retired_funding) UNION ALL SELECT 1 FROM signed_starts WHERE provider=?1 AND sequence=?2 AND ?3!=2 UNION ALL SELECT 1 FROM signed_results WHERE provider=?1 AND sequence=?2 AND ?3!=3 UNION ALL SELECT 1 FROM signed_cancellations WHERE payer=?1 AND sequence=?2 AND ?3!=4)",
        params![key,sequence,kind],|row|row.get(0))?;
    ensure!(
        !occupied,
        "account sequence already reserved by another public action"
    );
    Ok(())
}
impl DurableVerifier {
    pub fn sign_reference_cancellation(
        &mut self,
        identity: &Identity,
        query: &ReferenceQuery,
        proofs: ReferenceProofs<'_>,
        now: Time,
    ) -> Result<SignedControl> {
        self.sign_reference_cancellation_for_rules(3, identity, query, proofs, now)
    }
    pub fn sign_reference_cancellation_for_rules(
        &mut self,
        rules: u32,
        identity: &Identity,
        query: &ReferenceQuery,
        proofs: ReferenceProofs<'_>,
        now: Time,
    ) -> Result<SignedControl> {
        ensure!(matches!(rules, 3..=8), "unsupported funded rules");
        ensure!(
            identity.public_key() == query.payer,
            "only payer may cancel"
        );
        let snapshot = self.reference_snapshot_for_rules(rules, query, proofs, now)?;
        let reservation = snapshot.reservation();
        let funding = reservation.funding.as_ref().context("funding")?;
        ensure!(
            reservation.remaining > 0
                && !reservation.cancelled
                && snapshot
                    .finalized()
                    .state_height
                    .checked_add(1)
                    .is_some_and(|h| h < funding.final_deadline),
            "reservation cannot be cancelled in current finalized state"
        );
        let sequence = snapshot
            .account()
            .sequence
            .checked_add(1)
            .context("payer sequence exhausted")?;
        let command = Control {
            genesis: funding.reservation_genesis.clone(),
            issuer: query.payer.to_vec(),
            sequence,
            intent: query.intent.to_vec(),
            action: 2,
            ..Default::default()
        };
        let signed = SignedControl {
            signature: identity.sign(&control_signing_bytes(&command)).to_vec(),
            command: Some(command),
        };
        let bytes = signed.encode_to_vec();
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        exclusive_sequence(&tx, &query.payer, sequence, 4)?;
        let old: Option<Vec<u8>> = tx
            .query_row(
                "SELECT payload FROM signed_cancellations WHERE payer=?1 AND sequence=?2",
                params![query.payer.as_slice(), sequence],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(old) = old {
            ensure!(
                old == bytes,
                "payer sequence already reserved by another cancellation"
            );
        } else {
            let count: u64 =
                tx.query_row("SELECT count(*) FROM signed_cancellations", [], |row| {
                    row.get(0)
                })?;
            ensure!(
                count < 4096,
                "signed cancellation history full; preserve records"
            );
            tx.execute(
                "INSERT INTO signed_cancellations VALUES(?1,?2,?3,?4)",
                params![
                    query.payer.as_slice(),
                    sequence,
                    query.intent.as_slice(),
                    bytes
                ],
            )?;
        }
        tx.commit()?;
        Ok(signed)
    }
}
