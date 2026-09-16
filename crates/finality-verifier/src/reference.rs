//! Authenticated read-only reference snapshots. No runtime/start/payment grant.
use crate::{
    journal::{fresh, guard, observe_work_time, DurableVerifier},
    VerifiedStateRoot,
};
use anyhow::{ensure, Result};
use dainet_public_application::reference::proof;
use dainet_settlement::{
    reference_funding::{Assignment, Reservation},
    wire::AccountState,
};
use rusqlite::TransactionBehavior;
use std::{fmt::Write, time::Duration};
use tendermint::Time;

/// Expected identities are locally selected, never learned from proof payloads.
pub struct ReferenceQuery {
    pub application_genesis: [u8; 32],
    /// Funding payer bound by the reservation. The observed account may be a
    /// different funded participant when using `reference_account_snapshot_for_rules`.
    pub payer: [u8; 32],
    pub intent: [u8; 32],
    pub policy: [u8; 32],
    pub maximum_header_age_seconds: u64,
}
pub struct ReferenceProofs<'a> {
    pub account: &'a [u8],
    pub reservation: &'a [u8],
    pub assignment: &'a [u8],
    pub policy: &'a [u8],
}
/// Historical observation only; runtime admission must separately enforce the
/// selected lifecycle rules and local one-shot execution. Ordinary retirement
/// can drain previously funded work. Accessors never grant execution authority.
pub struct ReferenceSnapshot {
    finalized: VerifiedStateRoot,
    account: AccountState,
    reservation: Reservation,
    assignment: Assignment,
    policy_enabled: bool,
}
impl ReferenceSnapshot {
    pub fn finalized(&self) -> &VerifiedStateRoot {
        &self.finalized
    }
    pub fn account(&self) -> &AccountState {
        &self.account
    }
    pub fn reservation(&self) -> &Reservation {
        &self.reservation
    }
    pub fn assignment(&self) -> &Assignment {
        &self.assignment
    }
    pub fn policy_enabled(&self) -> bool {
        self.policy_enabled
    }
}
impl DurableVerifier {
    pub fn reference_snapshot(
        &mut self,
        query: &ReferenceQuery,
        proofs: ReferenceProofs<'_>,
        now: Time,
    ) -> Result<ReferenceSnapshot> {
        self.reference_snapshot_for_rules(1, query, proofs, now)
    }
    /// Rules are locally selected: 1 reserves only, 2 adds ordered role controls,
    /// 3 adds funded review/challenge/adjudication settlement. Observation is
    /// never a runtime permission or an earned payment by itself.
    pub fn reference_snapshot_for_rules(
        &mut self,
        rules: u32,
        query: &ReferenceQuery,
        proofs: ReferenceProofs<'_>,
        now: Time,
    ) -> Result<ReferenceSnapshot> {
        self.reference_account_snapshot_for_rules(rules, query, query.payer, proofs, now)
    }

    /// Authenticate an arbitrary account from the same finalized application
    /// root while independently keeping the reservation bound to its real payer.
    /// This is required for providers/reviewers/adjudicators to observe earned
    /// balances without pretending they funded the reservation themselves.
    pub fn reference_account_snapshot_for_rules(
        &mut self,
        rules: u32,
        query: &ReferenceQuery,
        account_key: [u8; 32],
        proofs: ReferenceProofs<'_>,
        now: Time,
    ) -> Result<ReferenceSnapshot> {
        ensure!(matches!(rules, 1 | 2 | 3), "unsupported reference rules");
        ensure!(
            (1..=30).contains(&query.maximum_header_age_seconds),
            "reference freshness bound"
        );
        fresh(&self.verifier, now)?;
        let mut chain = String::from("dainet-");
        for b in &query.application_genesis[..20] {
            write!(&mut chain, "{b:02x}")?;
        }
        let checkpoint = self.verifier.checkpoint();
        ensure!(
            checkpoint.chain_id.as_str() == chain && checkpoint.height > 1,
            "reference chain/height mismatch"
        );
        let timestamp = self.verifier.head.time();
        ensure!(
            timestamp <= now
                && now < (timestamp + Duration::from_secs(query.maximum_header_age_seconds))?,
            "reference header stale or future"
        );
        let root = crate::state_root(&self.verifier.head)?.root;
        let finalized = self
            .verifier
            .verify_state_root(checkpoint.height - 1, &root)?;
        let g = &query.application_genesis;
        let h = finalized.state_height;
        let account =
            proof::verify_account_for_rules(proofs.account, g, h, &root, &account_key, rules)?;
        let reservation = proof::verify_reservation_for_rules(
            proofs.reservation,
            g,
            h,
            &root,
            &query.intent,
            rules,
        )?;
        let assignment = proof::verify_assignment_for_rules(
            proofs.assignment,
            g,
            h,
            &root,
            &query.policy,
            rules,
        )?;
        let policy =
            proof::verify_policy_for_rules(proofs.policy, g, h, &root, &query.policy, rules)?;
        let funding = reservation
            .funding
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("missing funded terms"))?;
        let expected_funding_version = if rules == 3 { 2 } else { 1 };
        ensure!(
            assignment.genesis == g
                && funding.version == expected_funding_version
                && funding.genesis == g
                && funding.payer == query.payer
                && funding.assignment == assignment.id()?
                && policy.specification_root == assignment.id()?,
            "reference object relationship mismatch"
        );
        // Serialize against writers and preserve a clock floor only for a fully
        // validated read. A stale process or conflict latch cannot authorize it.
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        tx.commit()?;
        Ok(ReferenceSnapshot {
            finalized,
            account,
            reservation,
            assignment,
            policy_enabled: policy.enabled,
        })
    }
}
