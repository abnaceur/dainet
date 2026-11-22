//! Local provider signing for an already prepared ordered start. No RPC endpoint
//! or remotely selected key path is introduced here.
use super::*;
use dainet_identity::Identity;
use dainet_settlement::wire::{command, Command, Transaction};

/// All three objects must authenticate to the already pinned local policy/head.
/// Account inclusion is available even for a zero-balance provider after funding.
pub struct StartSigningProofs<'a> {
    pub genesis: &'a [u8],
    pub hold: &'a [u8],
    pub account: &'a [u8],
}
/// A signed combined transaction, persisted before it is exposed for submission.
/// Re-emitting these bytes is safe; inventing a replacement sequence is not.
pub struct SignedStart {
    bytes: Vec<u8>,
    sequence: u64,
}
impl SignedStart {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
}
impl DurableVerifier {
    pub fn sign_prepared_reference_start(
        &mut self,
        ticket: &StartTicket,
        signer: &Identity,
        evidence: StartSigningProofs<'_>,
        now: Time,
    ) -> Result<SignedStart> {
        let job = ticket
            .job
            .as_ref()
            .context("start ticket already consumed")?;
        let policy = &ticket.policy;
        validate_policy(policy)?;
        ensure!(
            signer.public_key().as_slice() == policy.provider,
            "wrong provider signing identity"
        );
        fresh(&self.verifier, now)?;
        let cp = self.checkpoint();
        let header_time = self.verifier.head.time();
        ensure!(
            cp.chain_id == ticket.checkpoint.chain_id
                && cp.height >= ticket.checkpoint.height
                && now >= ticket.prepared_at
                && header_time <= now
                && now < (header_time + Duration::from_secs(policy.maximum_header_age_seconds))?,
            "signing requires fresh prepared history"
        );
        let app = dainet_public_application::Application::from_genesis(evidence.genesis)?;
        ensure!(
            app.genesis_id() == policy.application_genesis
                && app.commitment().settlement_rules == 2,
            "signing genesis or ordered rules differ"
        );
        let root = crate::state_root(&self.verifier.head)?;
        let genesis: &[u8; 32] = policy.application_genesis.as_slice().try_into()?;
        let hold = proof::verify_hold_for_rules(
            evidence.hold,
            genesis,
            root.state_height,
            &root.root,
            &ticket.offer.intent,
            2,
        )?;
        eligible(&hold, policy, &ticket.offer, job, root.state_height)?;
        ensure!(
            hold.lines[0].terms == ticket.request.line
                && hold.terms.as_ref().context("funded terms")?.claim_deadline
                    == ticket.request.claim_deadline,
            "funded start changed"
        );
        let account = proof::verify_account(
            evidence.account,
            genesis,
            root.state_height,
            &root.root,
            &policy.provider,
        )?;
        let sequence = account
            .sequence
            .checked_add(1)
            .context("provider sequence exhausted")?;
        let command = Command {
            genesis: app.settlement().genesis_id().to_vec(),
            issuer: policy.provider.clone(),
            sequence,
            valid_until: ticket.request.claim_deadline,
            action: Some(command::Action::Start(ticket.request.clone())),
        };
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        pin_work_policy(&tx, &policy.encode_to_vec())?;
        let recorded: (Vec<u8>, Vec<u8>, Vec<u8>, u64, Vec<u8>, String) = tx.query_row(
            "SELECT intent,job,request,height,header_hash,prepared_at FROM start_preparations WHERE work_id=?1",
            [&ticket.offer.work_id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))
            .context("start not prepared in signing journal")?;
        ensure!(
            recorded.0 == ticket.offer.intent
                && recorded.1 == job.commitment()
                && recorded.2 == ticket.request.encode_to_vec()
                && recorded.3 == ticket.checkpoint.height
                && recorded.4 == ticket.checkpoint.block_hash.as_bytes()
                && recorded.5 == ticket.prepared_at.to_string(),
            "prepared signing context differs"
        );
        let predecessor = crate::journal::retained_header_hash(&tx, ticket.checkpoint.height)?;
        ensure!(
            predecessor == ticket.checkpoint.block_hash.as_bytes(),
            "prepared signing history differs"
        );
        let executed: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM work_starts WHERE work_id=?1)",
            [&ticket.offer.work_id],
            |r| r.get(0),
        )?;
        ensure!(!executed, "work already executed locally");
        let signed = Transaction {
            signature: signer
                .sign(&dainet_settlement::transaction_signing_bytes(&command))
                .to_vec(),
            command: Some(command),
        };
        let bytes = dainet_public_application::Transaction {
            kind: 2,
            payload: signed.encode_to_vec(),
        }
        .encode_to_vec();
        ensure!(bytes.len() <= 4096, "signed start exceeds bound");
        crate::reference_cancel::exclusive_sequence(&tx, &policy.provider, sequence, 2)?;
        let old: Option<Vec<u8>> = tx
            .query_row(
                "SELECT payload FROM signed_starts WHERE provider=?1 AND sequence=?2",
                params![&policy.provider, sequence],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(old) = old {
            ensure!(
                old == bytes,
                "provider sequence already reserved for another transaction"
            );
        } else {
            let count: u64 =
                tx.query_row("SELECT COUNT(*) FROM signed_starts", [], |r| r.get(0))?;
            ensure!(count < 4096, "signed start history full; preserve records");
            tx.execute(
                "INSERT INTO signed_starts VALUES(?1,?2,?3,?4)",
                params![&policy.provider, sequence, &ticket.offer.work_id, &bytes],
            )
            .context("work already signed or signing journal unavailable")?;
        }
        tx.commit()?;
        Ok(SignedStart { bytes, sequence })
    }
}
