//! Authenticated read-only reference snapshots. No runtime/start/payment grant.
use crate::{
    journal::{fresh, guard, observe_work_time, DurableVerifier},
    VerifiedStateRoot,
};
use anyhow::{ensure, Result};
use dainet_public_application::reference::proof;
use dainet_registry::governed::GovernedPolicy;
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

pub struct CurrentReferenceQuery {
    pub application_genesis: [u8; 32],
    pub policy: [u8; 32],
    pub maximum_header_age_seconds: u64,
}
pub struct CurrentReferenceProofs<'a> {
    pub assignment: &'a [u8],
    pub policy: &'a [u8],
    /// Empty means unavailable, never registry admission or spending authority.
    pub registry: &'a [u8],
}
pub struct CatalogQuery {
    pub application_genesis: [u8; 32],
    pub maximum_header_age_seconds: u64,
}
/// Authenticated discovery only. An index entry is not enabled work authority.
pub struct CatalogSnapshot {
    finalized: VerifiedStateRoot,
    index: proof::CatalogIndex,
}
impl CatalogSnapshot {
    pub fn finalized(&self) -> &VerifiedStateRoot {
        &self.finalized
    }
    pub fn index(&self) -> &proof::CatalogIndex {
        &self.index
    }
}
pub struct CatalogPageProofs<'a> {
    pub index: &'a [u8],
    /// Same order and exact length as the locally requested policies.
    pub slots: &'a [CurrentReferenceProofs<'a>],
}
/// A verified bounded subset, never a claim that this page is the full catalog.
pub struct CatalogPage {
    catalog: CatalogSnapshot,
    slots: Vec<CurrentReferenceSnapshot>,
}
impl CatalogPage {
    pub fn catalog(&self) -> &CatalogSnapshot {
        &self.catalog
    }
    pub fn slots(&self) -> &[CurrentReferenceSnapshot] {
        &self.slots
    }
}
pub struct CurrentReferenceSnapshot {
    finalized: VerifiedStateRoot,
    assignment: Assignment,
    registry: Option<GovernedPolicy>,
    policy_enabled: bool,
}
impl CurrentReferenceSnapshot {
    pub fn finalized(&self) -> &VerifiedStateRoot {
        &self.finalized
    }
    pub fn assignment(&self) -> &Assignment {
        &self.assignment
    }
    pub fn registry(&self) -> Option<&GovernedPolicy> {
        self.registry.as_ref()
    }
    pub fn policy_enabled(&self) -> bool {
        self.policy_enabled
    }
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
    /// Discover the complete current-slot index under the existing durable pin.
    /// This method cannot sign funding, start a role or change a profile.
    pub fn reference_catalog_for_rules(
        &mut self,
        rules: u32,
        query: &CatalogQuery,
        proof: &[u8],
        now: Time,
    ) -> Result<CatalogSnapshot> {
        ensure!(rules == 8, "catalog requires explicit rules 8");
        ensure!(
            (1..=30).contains(&query.maximum_header_age_seconds),
            "catalog freshness bound"
        );
        let finalized = self.verified_head(now)?;
        ensure!(
            self.verifier.checkpoint().chain_id.as_str()
                == format!("dainet-{}", hex::encode(&query.application_genesis[..20])),
            "catalog chain mismatch"
        );
        let timestamp = self.verifier.head.time();
        ensure!(
            timestamp <= now
                && now < (timestamp + Duration::from_secs(query.maximum_header_age_seconds))?,
            "catalog header stale or future"
        );
        let index = proof::verify_catalog_for_rules(
            proof,
            &query.application_genesis,
            finalized.state_height,
            &finalized.root,
            rules,
        )?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        tx.commit()?;
        Ok(CatalogSnapshot { finalized, index })
    }
    /// Authenticate exactly the requested subset at the complete index root.
    /// Callers must keep that root fixed when assembling multiple pages.
    pub fn reference_catalog_page_for_rules(
        &mut self,
        rules: u32,
        query: &CatalogQuery,
        policies: &[[u8; 32]],
        proofs: CatalogPageProofs<'_>,
        now: Time,
    ) -> Result<CatalogPage> {
        ensure!(
            (1..=8).contains(&policies.len())
                && proofs.slots.len() == policies.len()
                && policies.windows(2).all(|p| p[0] < p[1]),
            "catalog page selection/count/order"
        );
        let catalog = self.reference_catalog_for_rules(rules, query, proofs.index, now)?;
        let mut slots = Vec::with_capacity(policies.len());
        for (policy, evidence) in policies.iter().zip(proofs.slots) {
            let expected = catalog
                .index
                .entries
                .iter()
                .find(|entry| entry.policy == policy)
                .ok_or_else(|| anyhow::anyhow!("catalog page policy absent from index"))?;
            let current = self.reference_current_for_rules(
                rules,
                &CurrentReferenceQuery {
                    application_genesis: query.application_genesis,
                    policy: *policy,
                    maximum_header_age_seconds: query.maximum_header_age_seconds,
                },
                CurrentReferenceProofs {
                    assignment: evidence.assignment,
                    policy: evidence.policy,
                    registry: evidence.registry,
                },
                now,
            )?;
            ensure!(
                current.assignment.id()? == expected.assignment
                    && current.finalized.root == catalog.finalized.root
                    && current.finalized.state_height == catalog.finalized.state_height,
                "catalog page assignment/root mismatch"
            );
            slots.push(current);
        }
        Ok(CatalogPage { catalog, slots })
    }
    /// Authenticate current admission authority. Historical assignment proofs
    /// cannot satisfy this query; missing policy bytes fail closed for new work.
    pub fn reference_current_for_rules(
        &mut self,
        rules: u32,
        query: &CurrentReferenceQuery,
        proofs: CurrentReferenceProofs<'_>,
        now: Time,
    ) -> Result<CurrentReferenceSnapshot> {
        ensure!(
            matches!(rules, 3..=8),
            "unsupported current reference rules"
        );
        ensure!(
            (1..=30).contains(&query.maximum_header_age_seconds),
            "current reference freshness bound"
        );
        let finalized = self.verified_head(now)?;
        ensure!(
            self.verifier.checkpoint().chain_id.as_str()
                == format!("dainet-{}", hex::encode(&query.application_genesis[..20])),
            "current reference chain mismatch"
        );
        let timestamp = self.verifier.head.time();
        ensure!(
            timestamp <= now
                && now < (timestamp + Duration::from_secs(query.maximum_header_age_seconds))?,
            "current reference header stale or future"
        );
        let g = &query.application_genesis;
        let h = finalized.state_height;
        let root = &finalized.root;
        let assignment = proof::verify_assignment_for_rules(
            proofs.assignment,
            g,
            h,
            root,
            &query.policy,
            rules,
        )?;
        let policy =
            proof::verify_policy_for_rules(proofs.policy, g, h, root, &query.policy, rules)?;
        ensure!(
            assignment.genesis == g
                && (rules >= 4 || policy.specification_root == assignment.id()?),
            "current reference scope"
        );
        let registry = if rules >= 5 && !proofs.registry.is_empty() {
            Some(proof::verify_registry_for_rules(
                proofs.registry,
                g,
                h,
                root,
                &assignment.registry_policy,
                rules,
            )?)
        } else {
            None
        };
        let policy_enabled = policy.enabled
            && policy.specification_root == assignment.id()?
            && (rules < 5 || registry.is_some());
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        tx.commit()?;
        Ok(CurrentReferenceSnapshot {
            finalized,
            assignment,
            registry,
            policy_enabled,
        })
    }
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
        ensure!(matches!(rules, 1..=8), "unsupported reference rules");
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
        let funding = reservation
            .funding
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("missing funded terms"))?;
        let assignment = proof::verify_funded_assignment_for_rules(
            proofs.assignment,
            g,
            h,
            &root,
            funding,
            rules,
        )?;
        let policy =
            proof::verify_policy_for_rules(proofs.policy, g, h, &root, &query.policy, rules)?;
        let expected_funding_version = if rules >= 7 {
            3
        } else if rules >= 3 {
            2
        } else {
            1
        };
        let current_assignment = policy.specification_root == assignment.id()?;
        ensure!(
            assignment.genesis == g
                && assignment.policy == query.policy
                && funding.version == expected_funding_version
                && funding.genesis == g
                && funding.payer == query.payer
                && funding.assignment == assignment.id()?
                && (rules >= 4 || current_assignment),
            "reference object relationship mismatch"
        );
        // Serialize against writers and preserve a clock floor only for a fully
        // validated read. A stale process or conflict latch cannot authorize it.
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        if reservation.remaining > 0 {
            crate::journal::work_retention::remember_scope(&tx, rules, funding)?;
        }
        tx.commit()?;
        Ok(ReferenceSnapshot {
            finalized,
            account,
            reservation,
            assignment,
            policy_enabled: policy.enabled && current_assignment,
        })
    }
}
