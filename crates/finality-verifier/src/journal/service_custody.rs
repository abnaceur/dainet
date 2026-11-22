//! Finalized one-use custody authority. Offers commit a lease; only a live,
//! actual timed observer can produce a local successful review certificate.
use super::*;
mod adjudication;
mod provider;
use crate::reference_runtime::{FundedRuntimeAuthority, FundedRuntimeProofs, FundedRuntimeScope};
pub use adjudication::CustodyAdjudicationRequest;
use dainet_settlement::custody_work::{
    custody_runtime, custody_suite, CustodyJob, CustodyOffer, Observation, Round, SignedChallenge,
};
use dainet_settlement::reference_funding::{
    decision_vote_signing_bytes, scoped_work_id, validate_decision_fragment_for_rules, Decision,
    DecisionCertificate, DecisionVote,
};

pub struct CustodyAdmissionEvidence<'a> {
    pub rules: u32,
    pub proofs: FundedRuntimeProofs<'a>,
    pub manifest: &'a [u8],
    pub certificate: &'a [u8],
}
struct LiveCustody {
    rules: u32,
    job: CustodyJob,
    intent: [u8; 32],
    scope: FundedRuntimeScope,
    admitted_at: Time,
    valid_before: Time,
    monotonic_expiry: std::time::Instant,
    maximum_header_age_seconds: u64,
    manifest: dainet_store::manifest::Manifest,
    registry: dainet_registry::governed::GovernedPolicy,
}
impl LiveCustody {
    fn fresh(&self, now: Time) -> Result<()> {
        ensure!(
            now >= self.admitted_at
                && now < self.valid_before
                && std::time::Instant::now() < self.monotonic_expiry,
            "custody grant expired or clock moved backwards"
        );
        Ok(())
    }
    fn admitted(&self, registry: &dainet_registry::Registry, now: Time) -> Result<()> {
        self.fresh(now)?;
        let records = registry.records_for_governed(&self.manifest.id()?, &self.registry)?;
        dainet_registry::admitted_certificate(
            &self.registry.policy()?,
            &self.manifest,
            &dainet_registry::Bundle { records }.encode_to_vec(),
            seconds(now)?,
        )?;
        Ok(())
    }
}
fn seconds(now: Time) -> Result<u64> {
    now.unix_timestamp()
        .try_into()
        .context("custody negative clock")
}
/// Non-cloneable permission; the daemon must also enforce its absolute owner
/// deadline, exact cache lease, bandwidth, storage, pause and sharing limits.
pub struct AdmittedCustodyProvider {
    live: LiveCustody,
    samples: std::collections::BTreeMap<Vec<u8>, provider::Sample>,
}
impl AdmittedCustodyProvider {
    pub fn job(&self) -> &CustodyJob {
        &self.live.job
    }
    pub fn ensure_registry_admitted(
        &self,
        registry: &dainet_registry::Registry,
        now: Time,
    ) -> Result<()> {
        self.live.admitted(registry, now)
    }
}
/// The observer is private: caller-supplied signed transcripts cannot become a
/// locally executed observation. Every byte/round checks this live authority.
pub struct AdmittedCustodyReview {
    live: LiveCustody,
    observer: dainet_store::funded_custody::Observer,
}
impl AdmittedCustodyReview {
    pub fn job(&self) -> &CustodyJob {
        &self.live.job
    }
    pub fn ensure_registry_admitted(
        &self,
        registry: &dainet_registry::Registry,
        now: Time,
    ) -> Result<()> {
        self.live.admitted(registry, now)
    }
    pub fn begin_round(
        &mut self,
        signer: &Identity,
        registry: &dainet_registry::Registry,
        now: Time,
    ) -> Result<SignedChallenge> {
        self.live.admitted(registry, now)?;
        self.observer.begin_round(signer, seconds(now)?)
    }
    pub fn accept_answer(
        &mut self,
        bytes: &[u8],
        registry: &dainet_registry::Registry,
        now: Time,
    ) -> Result<()> {
        self.live.admitted(registry, now)?;
        self.observer.accept_answer(bytes, seconds(now)?)
    }
    pub fn push(
        &mut self,
        offset: u64,
        bytes: &[u8],
        registry: &dainet_registry::Registry,
        now: Time,
    ) -> Result<()> {
        self.live.admitted(registry, now)?;
        self.observer.push(offset, bytes, seconds(now)?)
    }
    pub fn finish_round(
        &mut self,
        signer: &Identity,
        registry: &dainet_registry::Registry,
        now: Time,
    ) -> Result<Round> {
        self.live.admitted(registry, now)?;
        self.observer.finish_round(signer, seconds(now)?)
    }
}
impl DurableVerifier {
    #[allow(clippy::too_many_arguments)]
    pub fn admit_governed_custody_provider(
        &mut self,
        job: CustodyJob,
        start_nonce: [u8; 32],
        query: &ReferenceQuery,
        network: &str,
        evidence: CustodyAdmissionEvidence<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
    ) -> Result<AdmittedCustodyProvider> {
        let executor = job.provider.as_slice().try_into()?;
        let live = self.admit_custody(
            job,
            executor,
            1,
            start_nonce,
            query,
            network,
            evidence,
            registry,
            now,
        )?;
        Ok(AdmittedCustodyProvider {
            live,
            samples: std::collections::BTreeMap::new(),
        })
    }
    #[allow(clippy::too_many_arguments)]
    pub fn admit_governed_custody_review(
        &mut self,
        job: CustodyJob,
        witness: [u8; 32],
        start_nonce: [u8; 32],
        query: &ReferenceQuery,
        network: &str,
        evidence: CustodyAdmissionEvidence<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
    ) -> Result<AdmittedCustodyReview> {
        let scope = custody_scope(&job, &query.intent, witness, 2, start_nonce)?;
        let authority = self.custody_authority(
            &job, &scope, query, network, &evidence, registry, now, false,
        )?;
        let manifest = dainet_store::manifest::verify(evidence.manifest)?;
        let observer = dainet_store::funded_custody::Observer::new(
            job.clone(),
            authority.snapshot().assignment(),
            authority.snapshot().reservation(),
            &manifest,
            witness,
            authority.snapshot().finalized().state_height,
            seconds(now)?,
        )?;
        // Construction does not begin an observation. No challenge or stream
        // escapes until this durable one-use admission succeeds.
        let live = self.admit_custody(
            job,
            witness,
            2,
            start_nonce,
            query,
            network,
            evidence,
            registry,
            now,
        )?;
        Ok(AdmittedCustodyReview { live, observer })
    }
    #[allow(clippy::too_many_arguments)]
    fn admit_custody(
        &mut self,
        job: CustodyJob,
        executor: [u8; 32],
        role: u32,
        start_nonce: [u8; 32],
        query: &ReferenceQuery,
        network: &str,
        evidence: CustodyAdmissionEvidence<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
    ) -> Result<LiveCustody> {
        let scope = custody_scope(&job, &query.intent, executor, role, start_nonce)?;
        let authority = self.custody_authority(
            &job, &scope, query, network, &evidence, registry, now, false,
        )?;
        let manifest = dainet_store::manifest::verify(evidence.manifest)?;
        let valid_before =
            (self.verifier.head.time() + Duration::from_secs(query.maximum_header_age_seconds))?;
        let monotonic_expiry = std::time::Instant::now()
            .checked_add(valid_before.duration_since(now)?)
            .context("custody expiry overflow")?;
        self.admit_funded_runtime_for_rules(
            evidence.rules,
            query,
            network,
            &scope,
            evidence.proofs,
            now,
        )?;
        Ok(LiveCustody {
            rules: evidence.rules,
            job,
            intent: query.intent,
            scope,
            admitted_at: now,
            valid_before,
            monotonic_expiry,
            maximum_header_age_seconds: query.maximum_header_age_seconds,
            manifest,
            registry: authority.registry().clone(),
        })
    }
    #[allow(clippy::too_many_arguments)]
    fn custody_authority(
        &mut self,
        job: &CustodyJob,
        scope: &FundedRuntimeScope,
        query: &ReferenceQuery,
        network: &str,
        evidence: &CustodyAdmissionEvidence<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
        continuation: bool,
    ) -> Result<FundedRuntimeAuthority> {
        ensure!(matches!(evidence.rules, 7 | 8), "unsupported custody rules");
        let p = &evidence.proofs;
        let proofs = FundedRuntimeProofs {
            reference: ReferenceProofs {
                account: p.reference.account,
                reservation: p.reference.reservation,
                assignment: p.reference.assignment,
                policy: p.reference.policy,
            },
            registry: p.registry,
        };
        let authority = if continuation && scope.role == 1 {
            self.reference_custody_continuation(
                evidence.rules,
                job,
                query,
                network,
                scope,
                proofs,
                now,
            )?
        } else {
            self.reference_funded_runtime_for_rules(
                evidence.rules,
                query,
                network,
                scope,
                proofs,
                now,
            )?
        };
        job.validate_funding(
            authority.snapshot().assignment(),
            authority.snapshot().reservation(),
        )?;
        ensure!(
            !authority.snapshot().reservation().cancelled,
            "custody reservation cancelled"
        );
        let manifest = dainet_store::manifest::verify(evidence.manifest)?;
        dainet_store::funded_transfer::validate_manifest(&job.content(), &manifest)?;
        ensure!(
            evidence.certificate.len() <= 49152,
            "custody certificate size"
        );
        let bundle = dainet_registry::Bundle::decode(evidence.certificate)?;
        ensure!(
            bundle.encode_to_vec() == evidence.certificate && bundle.records.len() <= 64,
            "custody certificate encoding/count"
        );
        registry.ingest_for_governed(
            &manifest,
            &bundle.records,
            authority.registry(),
            seconds(now)?,
        )?;
        let records = registry.records_for_governed(&manifest.id()?, authority.registry())?;
        dainet_registry::admitted_certificate(
            &authority.registry().policy()?,
            &manifest,
            &dainet_registry::Bundle { records }.encode_to_vec(),
            seconds(now)?,
        )?;
        Ok(authority)
    }
    pub fn renew_governed_custody_provider(
        &mut self,
        grant: &mut AdmittedCustodyProvider,
        query: &ReferenceQuery,
        network: &str,
        evidence: CustodyAdmissionEvidence<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
    ) -> Result<()> {
        self.renew_custody(&mut grant.live, query, network, evidence, registry, now)
    }
    pub fn renew_governed_custody_review(
        &mut self,
        grant: &mut AdmittedCustodyReview,
        query: &ReferenceQuery,
        network: &str,
        evidence: CustodyAdmissionEvidence<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
    ) -> Result<()> {
        self.renew_custody(&mut grant.live, query, network, evidence, registry, now)
    }
    fn renew_custody(
        &mut self,
        live: &mut LiveCustody,
        query: &ReferenceQuery,
        network: &str,
        evidence: CustodyAdmissionEvidence<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
    ) -> Result<()> {
        live.admitted(registry, now)?;
        ensure!(
            evidence.rules == live.rules
                && query.intent == live.intent
                && query.maximum_header_age_seconds == live.maximum_header_age_seconds,
            "custody continuation scope/freshness changed"
        );
        let authority = self.custody_authority(
            &live.job,
            &live.scope,
            query,
            network,
            &evidence,
            registry,
            now,
            true,
        )?;
        ensure!(
            authority.registry() == &live.registry,
            "custody original registry changed"
        );
        let valid_before =
            (self.verifier.head.time() + Duration::from_secs(live.maximum_header_age_seconds))?;
        let extension = valid_before.duration_since(live.valid_before)?;
        let expiry = std::time::Instant::now()
            .checked_add(valid_before.duration_since(now)?)
            .context("custody renewal expiry")?
            .min(
                live.monotonic_expiry
                    .checked_add(extension)
                    .context("custody renewal extension")?,
            );
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        exact_admission(&tx, live)?;
        live.fresh(now)?;
        tx.commit()?;
        live.valid_before = valid_before;
        live.monotonic_expiry = expiry;
        Ok(())
    }
    /// A lease offer is an immutable provider result, not completed custody.
    /// It requires this still-live provider grant and preserves sequence exclusion.
    pub fn sign_governed_custody_offer(
        &mut self,
        grant: &AdmittedCustodyProvider,
        signer: &Identity,
        query: &ReferenceQuery,
        proofs: GovernedResultProofs<'_>,
        registry: &dainet_registry::Registry,
        now: Time,
    ) -> Result<SignedGovernedResult> {
        let live = &grant.live;
        live.admitted(registry, now)?;
        ensure!(
            query.maximum_header_age_seconds == live.maximum_header_age_seconds
                && query.intent == live.intent
                && signer.public_key().as_slice() == live.job.provider,
            "custody offer signer/scope"
        );
        fresh(&self.verifier, now)?;
        let snapshot =
            self.reference_snapshot_for_rules(live.rules, query, proofs.reference, now)?;
        let reservation = snapshot.reservation();
        let funding = reservation.funding.as_ref().context("custody funding")?;
        let offer = CustodyOffer::for_started_job(&live.job, snapshot.assignment(), reservation)?;
        ensure!(
            offer.start_nonce == live.scope.start_nonce
                && reservation.remaining > 0
                && !reservation.cancelled
                && reservation.result.is_empty()
                && reservation.result_conflict.is_empty()
                && snapshot
                    .finalized()
                    .state_height
                    .checked_add(1)
                    .is_some_and(|h| h < funding.provider_deadline),
            "custody offer lifecycle/deadline"
        );
        let account = proof::verify_account_for_rules(
            proofs.provider_account,
            &query.application_genesis,
            snapshot.finalized().state_height,
            &snapshot.finalized().root,
            &signer.public_key(),
            live.rules,
        )?;
        let sequence = account
            .sequence
            .checked_add(1)
            .context("custody offer sequence exhausted")?;
        let result = offer.commitment()?;
        let command = Control {
            genesis: funding.reservation_genesis.clone(),
            issuer: live.job.provider.clone(),
            sequence,
            intent: funding.intent.clone(),
            action: 3,
            work_id: offer.work_id.clone(),
            nonce: offer.start_nonce.clone(),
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
        ensure!(bytes.len() <= 4096, "custody offer control size");
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        exact_admission(&tx, live)?;
        crate::reference_cancel::exclusive_sequence(&tx, &live.job.provider, sequence, 3)?;
        let old: Option<SignedResultRecord> = tx.query_row(
            "SELECT work_id,start_nonce,result,payload FROM signed_results WHERE provider=?1 AND sequence=?2",
            params![live.job.provider, sequence], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
        if let Some((work, nonce, digest, payload)) = old {
            ensure!(
                work == offer.work_id
                    && nonce == offer.start_nonce
                    && digest == result
                    && payload == bytes,
                "conflicting custody offer"
            );
        } else {
            let count: u64 =
                tx.query_row("SELECT COUNT(*) FROM signed_results", [], |r| r.get(0))?;
            ensure!(count < 4096, "custody offer capacity; preserve history");
            tx.execute(
                "INSERT INTO signed_results VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    live.job.provider,
                    sequence,
                    offer.work_id,
                    offer.start_nonce,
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
    /// Consumes the private live observer. Signed wire observations alone are
    /// deliberately not accepted here. Caller durably saves both outputs before
    /// network publication; failure never recreates observation authority.
    #[allow(clippy::too_many_arguments)]
    pub fn finish_governed_custody_review(
        &mut self,
        grant: AdmittedCustodyReview,
        signer: &Identity,
        query: &ReferenceQuery,
        network: &str,
        evidence: CustodyAdmissionEvidence<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
    ) -> Result<(Observation, DecisionCertificate)> {
        let AdmittedCustodyReview { live, observer } = grant;
        live.admitted(registry, now)?;
        ensure!(
            signer.public_key() == live.scope.executor
                && evidence.rules == live.rules
                && query.intent == live.intent
                && query.maximum_header_age_seconds == live.maximum_header_age_seconds,
            "custody review signing scope"
        );
        let authority = self.custody_authority(
            &live.job,
            &live.scope,
            query,
            network,
            &evidence,
            registry,
            now,
            false,
        )?;
        let snapshot = authority.snapshot();
        let observation = observer.finish(seconds(now)?)?;
        observation.verify_funding(&live.job, snapshot.assignment(), snapshot.reservation())?;
        let reservation = snapshot.reservation();
        let funding = reservation
            .funding
            .as_ref()
            .context("custody review funding")?;
        let offer = CustodyOffer::for_started_job(&live.job, snapshot.assignment(), reservation)?;
        let result = offer.commitment()?.to_vec();
        let decision = Decision {
            version: 1,
            phase: 1,
            genesis: funding.reservation_genesis.clone(),
            intent: funding.intent.clone(),
            assignment: funding.assignment.clone(),
            assignment_epoch: snapshot.assignment().epoch,
            job: funding.job.clone(),
            suite: snapshot.assignment().suite.clone(),
            provider_work_id: offer.work_id,
            provider_start_nonce: offer.start_nonce,
            provider_result: result.clone(),
            expected_result: result,
            accepted: true,
            provider_units: live.job.units()?,
            challenge: vec![],
        };
        let vote = DecisionVote {
            key: signer.public_key().to_vec(),
            work_id: live.scope.work_id.to_vec(),
            start_nonce: live.scope.start_nonce.to_vec(),
            signature: signer
                .sign(&decision_vote_signing_bytes(
                    &decision,
                    &live.scope.work_id,
                    &live.scope.start_nonce,
                ))
                .to_vec(),
        };
        let certificate = DecisionCertificate {
            decision: Some(decision),
            votes: vec![vote],
        };
        validate_decision_fragment_for_rules(
            live.rules,
            snapshot.assignment(),
            reservation,
            1,
            snapshot.finalized().state_height,
            &certificate,
        )?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        exact_admission(&tx, &live)?;
        live.fresh(now)?;
        tx.commit()?;
        Ok((observation, certificate))
    }
}
fn custody_scope(
    job: &CustodyJob,
    intent: &[u8; 32],
    executor: [u8; 32],
    role: u32,
    start_nonce: [u8; 32],
) -> Result<FundedRuntimeScope> {
    Ok(FundedRuntimeScope {
        executor,
        role,
        work_id: scoped_work_id(intent, role, &executor)?
            .as_slice()
            .try_into()?,
        start_nonce,
        job: job.commitment()?,
        model: job.model.as_slice().try_into()?,
        runtime: custody_runtime(),
        suite: custody_suite(),
    })
}
fn exact_admission(db: &Connection, live: &LiveCustody) -> Result<()> {
    let s = &live.scope;
    let admitted: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM runtime_admissions WHERE intent=?1 AND work_id=?2 AND executor=?3 AND role=?4 AND nonce=?5 AND job=?6)",
        params![live.intent.as_slice(), s.work_id.as_slice(), s.executor.as_slice(), s.role,
            s.start_nonce.as_slice(), s.job.as_slice()], |r| r.get(0))?;
    ensure!(admitted, "custody exact durable admission absent");
    Ok(())
}
