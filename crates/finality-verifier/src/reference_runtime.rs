//! Fresh historical paid-work scope. This is not a one-use runtime grant.
use crate::{
    journal::{guard, observe_work_time, DurableVerifier},
    reference::{ReferenceProofs, ReferenceQuery, ReferenceSnapshot},
};
use anyhow::{ensure, Context, Result};
use dainet_public_application::reference::proof;
use dainet_registry::governed::GovernedPolicy;
use tendermint::Time;

/// Expected request identities, not values selected by a proof server. Runtime
/// callers must derive `job` from the actual prompt and pinned executable scope.
pub struct FundedRuntimeScope {
    pub executor: [u8; 32],
    pub work_id: [u8; 32],
    pub start_nonce: [u8; 32],
    pub role: u32,
    pub job: [u8; 32],
    pub model: [u8; 32],
    pub runtime: [u8; 32],
    pub suite: [u8; 32],
}
pub struct FundedRuntimeProofs<'a> {
    pub reference: ReferenceProofs<'a>,
    pub registry: &'a [u8],
}
/// Authenticated observation only. Certificates, installed executable identity,
/// owner consent and one-shot admission remain mandatory at the runtime boundary.
pub struct FundedRuntimeAuthority {
    snapshot: ReferenceSnapshot,
    registry: GovernedPolicy,
}
impl FundedRuntimeAuthority {
    pub fn snapshot(&self) -> &ReferenceSnapshot {
        &self.snapshot
    }
    pub fn registry(&self) -> &GovernedPolicy {
        &self.registry
    }
}
impl DurableVerifier {
    /// Reverify and consume one funded line before crossing the runtime boundary.
    /// The caller must have checked the actual executable, certificate and owner
    /// resources first. Failed spawning/worker execution cannot undo admission.
    pub fn admit_funded_runtime(
        &mut self,
        query: &ReferenceQuery,
        network: &str,
        scope: &FundedRuntimeScope,
        proofs: FundedRuntimeProofs<'_>,
        now: Time,
    ) -> Result<()> {
        self.admit_funded_runtime_for_rules(5, query, network, scope, proofs, now)
    }
    pub fn admit_funded_runtime_for_rules(
        &mut self,
        rules: u32,
        query: &ReferenceQuery,
        network: &str,
        scope: &FundedRuntimeScope,
        proofs: FundedRuntimeProofs<'_>,
        now: Time,
    ) -> Result<()> {
        self.reference_funded_runtime_for_rules(rules, query, network, scope, proofs, now)?;
        let head = self.checkpoint();
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        let count: u64 =
            tx.query_row("SELECT COUNT(*) FROM runtime_admissions", [], |r| r.get(0))?;
        ensure!(
            count < 4096,
            "runtime history capacity; preserve tombstones"
        );
        tx.execute(
            "INSERT INTO runtime_admissions VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            rusqlite::params![
                query.intent.as_slice(),
                scope.work_id.as_slice(),
                scope.executor.as_slice(),
                scope.role,
                scope.start_nonce.as_slice(),
                scope.job.as_slice(),
                head.height,
                head.block_hash.as_bytes(),
                now.to_string()
            ],
        )
        .context("funded runtime already admitted or journal unavailable")?;
        tx.commit()?;
        Ok(())
    }
    pub fn reference_funded_runtime(
        &mut self,
        query: &ReferenceQuery,
        network: &str,
        scope: &FundedRuntimeScope,
        proofs: FundedRuntimeProofs<'_>,
        now: Time,
    ) -> Result<FundedRuntimeAuthority> {
        self.reference_funded_runtime_for_rules(5, query, network, scope, proofs, now)
    }
    pub fn reference_funded_runtime_for_rules(
        &mut self,
        rules: u32,
        query: &ReferenceQuery,
        network: &str,
        scope: &FundedRuntimeScope,
        proofs: FundedRuntimeProofs<'_>,
        now: Time,
    ) -> Result<FundedRuntimeAuthority> {
        self.reference_runtime_authority(rules, query, network, scope, proofs, now, None)
    }
    // Only the custody module may continue its already-admitted provider after
    // publishing the exact lease offer. Existing runtime APIs keep their
    // no-result provider requirement; this cannot admit a second execution.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn reference_custody_continuation(
        &mut self,
        rules: u32,
        job: &dainet_settlement::custody_work::CustodyJob,
        query: &ReferenceQuery,
        network: &str,
        scope: &FundedRuntimeScope,
        proofs: FundedRuntimeProofs<'_>,
        now: Time,
    ) -> Result<FundedRuntimeAuthority> {
        ensure!(
            matches!(rules, 7 | 8),
            "unsupported custody continuation rules"
        );
        ensure!(scope.role == 1, "custody continuation role");
        self.reference_runtime_authority(rules, query, network, scope, proofs, now, Some(job))
    }
    #[allow(clippy::too_many_arguments)]
    fn reference_runtime_authority(
        &mut self,
        rules: u32,
        query: &ReferenceQuery,
        network: &str,
        scope: &FundedRuntimeScope,
        proofs: FundedRuntimeProofs<'_>,
        now: Time,
        custody: Option<&dainet_settlement::custody_work::CustodyJob>,
    ) -> Result<FundedRuntimeAuthority> {
        ensure!(matches!(rules, 5..=8), "unsupported governed runtime rules");
        ensure!(matches!(scope.role, 1..=3), "funded runtime role");
        let snapshot = self.reference_snapshot_for_rules(rules, query, proofs.reference, now)?;
        let assignment = snapshot.assignment();
        let reservation = snapshot.reservation();
        let funding = reservation
            .funding
            .as_ref()
            .context("funded runtime reservation")?;
        let finalized = snapshot.finalized();
        let registry = proof::verify_registry_for_rules(
            proofs.registry,
            &query.application_genesis,
            finalized.state_height,
            &finalized.root,
            &assignment.registry_policy,
            rules,
        )?;
        ensure!(
            registry.network == network,
            "funded registry network mismatch"
        );
        ensure!(
            assignment.model == scope.model
                && assignment.runtime == scope.runtime
                && assignment.suite == scope.suite
                && funding.job == scope.job,
            "funded runtime executable/job mismatch"
        );
        ensure!(
            reservation.remaining > 0 && reservation.result_conflict.is_empty(),
            "funded runtime closed or conflicting reservation"
        );
        let line = funding
            .lines
            .iter()
            .find(|line| {
                line.role == scope.role
                    && line.terms.as_ref().is_some_and(|terms| {
                        terms.payee == scope.executor && terms.work_id == scope.work_id
                    })
            })
            .and_then(|line| line.terms.as_ref())
            .context("funded runtime executor line")?;
        ensure!(
            line.job_commitment == scope.job && line.policy == query.policy,
            "funded runtime line scope"
        );
        if let Some(job) = custody {
            job.validate_funding(assignment, reservation)?;
        }
        let deadline = match scope.role {
            1 => {
                ensure!(
                    scope.executor.as_slice() == funding.provider && !reservation.cancelled,
                    "funded provider identity/cancellation"
                );
                if let Some(job) = custody.filter(|_| !reservation.result.is_empty()) {
                    let offer = dainet_settlement::custody_work::CustodyOffer::for_started_job(
                        job,
                        assignment,
                        reservation,
                    )?;
                    ensure!(
                        reservation.result == offer.commitment()?
                            && reservation.review.is_none()
                            && reservation.conflicting_review.is_none()
                            && reservation.challenge.is_empty()
                            && finalized.state_height < funding.review_deadline,
                        "custody continuation offer/lifecycle/deadline"
                    );
                    funding.review_deadline
                } else {
                    ensure!(
                        reservation.result.is_empty()
                            && finalized.state_height < funding.provider_deadline,
                        "funded provider lifecycle/deadline"
                    );
                    funding.provider_deadline
                }
            }
            2 => {
                ensure!(
                    assignment
                        .reviewers
                        .iter()
                        .any(|key| key == &scope.executor)
                        && !reservation.result.is_empty()
                        && reservation.review.is_none()
                        && reservation.conflicting_review.is_none()
                        && reservation.challenge.is_empty()
                        && finalized.state_height < funding.review_deadline,
                    "funded reviewer lifecycle/deadline"
                );
                funding.review_deadline
            }
            3 => {
                ensure!(
                    assignment
                        .adjudicators
                        .iter()
                        .any(|key| key == &scope.executor)
                        && !reservation.result.is_empty()
                        && !reservation.challenge.is_empty()
                        && reservation.adjudication.is_none()
                        && reservation.adjudication_conflict.is_empty()
                        && finalized.state_height < funding.final_deadline,
                    "funded adjudicator lifecycle/deadline"
                );
                funding.final_deadline
            }
            _ => unreachable!(),
        };
        if scope.role != 1 {
            ensure!(
                scope.executor.as_slice() != funding.provider
                    && scope.executor.as_slice() != funding.payer
                    && line.maximum_units == 1,
                "funded decision executor independence/units"
            );
        }
        ensure!(
            reservation
                .starts
                .iter()
                .any(|start| start.work_id == scope.work_id
                    && start.nonce == scope.start_nonce
                    && start.height > 0
                    && start.height <= finalized.state_height
                    && start.height <= deadline),
            "funded runtime exact finalized start absent"
        );
        Ok(FundedRuntimeAuthority { snapshot, registry })
    }
}
