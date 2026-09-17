//! Fresh-finality payer authorization for governed funded work.
use crate::{
    journal::{fresh, guard, observe_work_time, DurableVerifier},
    state_root,
};
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use dainet_public_application::reference::proof;
use dainet_settlement::reference_funding::{
    signing_bytes, Funding, SignedFunding, ValidatedFunding,
};
use prost::Message;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use std::time::Duration;
use tendermint::Time;

pub struct FundingProofs<'a> {
    pub account: &'a [u8],
    pub assignment: &'a [u8],
    pub policy: &'a [u8],
}

pub struct FundingAuthorization<'a> {
    pub genesis: [u8; 32],
    pub reservation_genesis: [u8; 32],
    pub work_policy: [u8; 32],
    pub maximum_header_age_seconds: u64,
    pub funding: Funding,
    pub proofs: FundingProofs<'a>,
}

impl DurableVerifier {
    /// Sign only after fresh finalized account/policy/assignment proofs and
    /// atomically reserve the payer sequence before bytes leave this process.
    pub fn authorize_funding(
        &mut self,
        identity: &Identity,
        authorization: FundingAuthorization<'_>,
        now: Time,
    ) -> Result<Vec<u8>> {
        let FundingAuthorization {
            genesis,
            reservation_genesis,
            work_policy,
            maximum_header_age_seconds,
            funding,
            proofs,
        } = authorization;
        ensure!(
            (1..=30).contains(&maximum_header_age_seconds),
            "funding freshness bound"
        );
        fresh(&self.verifier, now)?;
        let checkpoint = self.verifier.checkpoint();
        let timestamp = self.verifier.head.time();
        ensure!(
            timestamp <= now
                && now < (timestamp + Duration::from_secs(maximum_header_age_seconds))?,
            "funding finality stale or future"
        );
        let finalized = state_root(&self.verifier.head)?;
        let payer = identity.public_key();
        let account = proof::verify_account_for_rules(
            proofs.account,
            &genesis,
            finalized.state_height,
            &finalized.root,
            &payer,
            3,
        )?;
        let assignment = proof::verify_assignment_for_rules(
            proofs.assignment,
            &genesis,
            finalized.state_height,
            &finalized.root,
            &work_policy,
            3,
        )?;
        let policy = proof::verify_policy_for_rules(
            proofs.policy,
            &genesis,
            finalized.state_height,
            &finalized.root,
            &work_policy,
            3,
        )?;
        ensure!(
            checkpoint.height == finalized.proof_header_height
                && funding.genesis == genesis
                && funding.payer == payer
                && funding.sequence
                    == account
                        .sequence
                        .checked_add(1)
                        .context("sequence exhausted")?
                && funding.assignment == assignment.id()?
                && funding.reservation_genesis == reservation_genesis
                && policy.enabled
                && policy.specification_root == funding.assignment,
            "funding authorization scope mismatch"
        );
        let signed = SignedFunding {
            signature: identity.sign(&signing_bytes(&funding)).to_vec(),
            funding: Some(funding),
        }
        .encode_to_vec();
        let valid =
            ValidatedFunding::verify_decision(&signed, &assignment, finalized.state_height)?;
        ensure!(
            valid.reserved() <= account.available,
            "insufficient finalized balance"
        );
        let terms = valid.terms();
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        let existing: Option<Vec<u8>> = tx
            .query_row(
                "SELECT payload FROM signed_funding WHERE payer=?1 AND sequence=?2",
                params![&terms.payer, terms.sequence],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(existing) = existing {
            ensure!(existing == signed, "payer sequence already reserved");
            tx.commit()?;
            return Ok(existing);
        }
        ensure!(
            tx.execute(
                "INSERT INTO signed_funding(payer,sequence,intent,payload) VALUES(?1,?2,?3,?4)",
                params![&terms.payer, terms.sequence, &terms.intent, &signed]
            )? == 1,
            "funding sequence reservation failed"
        );
        tx.commit()?;
        Ok(signed)
    }
}
