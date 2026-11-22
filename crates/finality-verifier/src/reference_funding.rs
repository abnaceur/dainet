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
    /// Required for rules 5, bound to the current assignment's exact digest.
    pub registry: &'a [u8],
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
    /// Recover exact previously signed bytes after a crash between signing and
    /// requester-journal persistence. This never signs or reserves a new sequence.
    pub fn signed_reference_funding(
        &mut self,
        identity: &Identity,
        expected: &Funding,
    ) -> Result<Option<Vec<u8>>> {
        ensure!(
            expected.payer == identity.public_key(),
            "funding recovery payer"
        );
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        let bytes: Option<Vec<u8>> = tx
            .query_row(
                "SELECT payload FROM funding_authorizations WHERE payer=?1 AND sequence=?2 AND intent=?3",
                params![&expected.payer, expected.sequence, &expected.intent],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(bytes) = &bytes {
            let signed = SignedFunding::decode(bytes.as_slice())?;
            ensure!(
                signed.encode_to_vec() == *bytes
                    && signed.funding.as_ref() == Some(expected)
                    && signed.signature == identity.sign(&signing_bytes(expected)),
                "funding recovery terms or signature mismatch"
            );
        }
        tx.commit()?;
        Ok(bytes)
    }
    /// Sign only after fresh finalized account/policy/assignment proofs and
    /// atomically reserve the payer sequence before bytes leave this process.
    pub fn authorize_funding(
        &mut self,
        identity: &Identity,
        authorization: FundingAuthorization<'_>,
        now: Time,
    ) -> Result<Vec<u8>> {
        self.authorize_funding_for_rules(3, identity, authorization, now)
    }
    pub fn authorize_funding_for_rules(
        &mut self,
        rules: u32,
        identity: &Identity,
        authorization: FundingAuthorization<'_>,
        now: Time,
    ) -> Result<Vec<u8>> {
        ensure!(matches!(rules, 3..=8), "unsupported funded rules");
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
            rules,
        )?;
        let assignment = proof::verify_assignment_for_rules(
            proofs.assignment,
            &genesis,
            finalized.state_height,
            &finalized.root,
            &work_policy,
            rules,
        )?;
        let policy = proof::verify_policy_for_rules(
            proofs.policy,
            &genesis,
            finalized.state_height,
            &finalized.root,
            &work_policy,
            rules,
        )?;
        if rules >= 5 {
            proof::verify_registry_for_rules(
                proofs.registry,
                &genesis,
                finalized.state_height,
                &finalized.root,
                &assignment.registry_policy,
                rules,
            )?;
        }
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
        let valid = ValidatedFunding::verify_decision_for_rules(
            rules,
            &signed,
            &assignment,
            finalized.state_height,
        )?;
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
        crate::journal::work_retention::remember_scope(&tx, rules, terms)?;
        crate::reference_cancel::exclusive_sequence(&tx, &terms.payer, terms.sequence, 1)?;
        let existing: Option<Vec<u8>> = tx
            .query_row(
                "SELECT payload FROM funding_authorizations WHERE payer=?1 AND sequence=?2 AND intent NOT IN (SELECT intent FROM retired_funding)",
                params![&terms.payer, terms.sequence],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(existing) = existing {
            ensure!(existing == signed, "payer sequence already reserved");
            tx.commit()?;
            return Ok(existing);
        }
        let reused_intent: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM funding_authorizations WHERE intent=?1)",
            [&terms.intent],
            |row| row.get(0),
        )?;
        ensure!(
            !reused_intent,
            "funding intent already signed; use a new approval"
        );
        let old_slot: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM signed_funding WHERE payer=?1 AND sequence=?2)",
            params![&terms.payer, terms.sequence],
            |row| row.get(0),
        )?;
        let count: u64 =
            tx.query_row("SELECT count(*) FROM funding_authorizations", [], |row| {
                row.get(0)
            })?;
        ensure!(count < 4096, "funding history full; preserve records");
        ensure!(
            tx.execute(
                if old_slot { "INSERT INTO funding_replacements(payer,sequence,intent,payload) VALUES(?1,?2,?3,?4)" }
                else { "INSERT INTO signed_funding(payer,sequence,intent,payload) VALUES(?1,?2,?3,?4)" },
                params![&terms.payer, terms.sequence, &terms.intent, &signed]
            )? == 1,
            "funding sequence reservation failed"
        );
        tx.commit()?;
        Ok(signed)
    }
}

pub struct FundingRetirement<'a> {
    pub genesis: [u8; 32],
    pub expected: &'a Funding,
    pub account_proof: &'a [u8],
    pub absence_proof: &'a [u8],
    pub maximum_header_age_seconds: u64,
}

#[derive(Clone, PartialEq, Message)]
struct RetirementEvidence {
    #[prost(uint64, tag = "1")]
    height: u64,
    #[prost(bytes = "vec", tag = "2")]
    header_hash: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    account: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    absence: Vec<u8>,
}

impl DurableVerifier {
    /// No ledger mutation: retain proof that these exact terms can no longer
    /// enter consensus before releasing their local signing slot.
    pub fn retire_expired_funding(
        &mut self,
        identity: &Identity,
        request: FundingRetirement<'_>,
        now: Time,
    ) -> Result<u64> {
        self.retire_expired_funding_for_rules(3, identity, request, now)
    }
    pub fn retire_expired_funding_for_rules(
        &mut self,
        rules: u32,
        identity: &Identity,
        request: FundingRetirement<'_>,
        now: Time,
    ) -> Result<u64> {
        ensure!(matches!(rules, 3..=8), "unsupported funded rules");
        let FundingRetirement {
            genesis,
            expected,
            account_proof,
            absence_proof,
            maximum_header_age_seconds,
        } = request;
        ensure!(
            (1..=30).contains(&maximum_header_age_seconds)
                && expected.payer == identity.public_key()
                && expected.genesis == genesis
                && expected.intent.len() == 32
                && expected.final_deadline > 0,
            "expired funding scope"
        );
        fresh(&self.verifier, now)?;
        let timestamp = self.verifier.head.time();
        ensure!(
            timestamp <= now
                && now < (timestamp + Duration::from_secs(maximum_header_age_seconds))?,
            "expired funding finality stale or future"
        );
        let finalized = state_root(&self.verifier.head)?;
        ensure!(
            finalized.state_height >= expected.final_deadline,
            "funding has not expired"
        );
        proof::verify_account_for_rules(
            account_proof,
            &genesis,
            finalized.state_height,
            &finalized.root,
            &identity.public_key(),
            rules,
        )?;
        proof::verify_absence_for_rules(
            absence_proof,
            &genesis,
            finalized.state_height,
            &finalized.root,
            2,
            &expected.intent,
            rules,
        )?;
        if rules >= 7 {
            // After terminal retirement, absence alone no longer proves that
            // funding never happened. Only an included, still-unconsumed payer
            // sequence supports the old EXPIRED_UNFUNDED reconciliation claim.
            let account = proof::verify_present_account_for_rules(
                account_proof,
                &genesis,
                finalized.state_height,
                &finalized.root,
                &identity.public_key(),
                rules,
            )?;
            ensure!(
                expected.version == 3
                    && expected.intent
                        == dainet_settlement::reference_funding::scoped_intent(expected)?
                    && account.sequence.checked_add(1) == Some(expected.sequence),
                "funding history retired or sequence consumed; authenticated archive required"
            );
        }
        let evidence = RetirementEvidence {
            height: finalized.state_height,
            header_hash: self.verifier.checkpoint().block_hash.as_bytes().to_vec(),
            account: account_proof.to_vec(),
            absence: absence_proof.to_vec(),
        }
        .encode_to_vec();
        ensure!(evidence.len() <= 131072, "retirement evidence size");
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        let signed: Option<Vec<u8>> = tx.query_row(
            "SELECT payload FROM funding_authorizations WHERE payer=?1 AND sequence=?2 AND intent=?3",
            params![&expected.payer, expected.sequence, &expected.intent], |row| row.get(0),
        ).optional()?;
        if let Some(signed) = signed {
            let decoded = SignedFunding::decode(signed.as_slice())?;
            ensure!(
                decoded.encode_to_vec() == signed
                    && decoded.funding.as_ref() == Some(expected)
                    && decoded.signature == identity.sign(&signing_bytes(expected)),
                "retired funding differs from signed authorization"
            );
            let old: Option<Vec<u8>> = tx
                .query_row(
                    "SELECT funding FROM retired_funding WHERE intent=?1",
                    [&expected.intent],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(old) = old {
                ensure!(old == expected.encode_to_vec(), "retired funding changed");
            } else {
                tx.execute(
                    "INSERT INTO retired_funding VALUES(?1,?2,?3)",
                    params![&expected.intent, expected.encode_to_vec(), evidence],
                )?;
            }
        }
        tx.commit()?;
        Ok(finalized.state_height)
    }
}
