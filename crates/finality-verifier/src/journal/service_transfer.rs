//! Typed transfer boundary. Owner resource/sharing policy is checked by the
//! caller; this module owns fresh funding, admitted content and durable replay.
use super::*;
use crate::reference_runtime::{FundedRuntimeProofs, FundedRuntimeScope};
use dainet_settlement::service_work::{
    transfer_runtime, transfer_suite, verify_transfer_receipt, TransferJob,
};

pub struct TransferAdmissionEvidence<'a> {
    pub rules: u32,
    pub proofs: FundedRuntimeProofs<'a>,
    pub manifest: &'a [u8],
    pub certificate: &'a [u8],
}
pub struct TransferDecisionRequest<'a> {
    pub evidence: &'a dainet_settlement::service_work::TransferEvidence,
    pub role: u32,
    pub start_nonce: [u8; 32],
    pub signer: &'a Identity,
    pub query: &'a ReferenceQuery,
    pub network: &'a str,
    pub admission: TransferAdmissionEvidence<'a>,
}
/// Non-cloneable permission for one bounded provider transfer, never a receipt.
pub struct AdmittedTransfer {
    rules: u32,
    job: TransferJob,
    work_id: [u8; 32],
    start_nonce: [u8; 32],
    admitted_at: Time,
    valid_before: Time,
    monotonic_expiry: std::time::Instant,
    maximum_header_age_seconds: u64,
    manifest: dainet_store::manifest::Manifest,
    registry: dainet_registry::governed::GovernedPolicy,
}
impl AdmittedTransfer {
    pub fn job(&self) -> &TransferJob {
        &self.job
    }
    pub fn work_id(&self) -> &[u8; 32] {
        &self.work_id
    }
    pub fn start_nonce(&self) -> &[u8; 32] {
        &self.start_nonce
    }
    /// Re-evaluate preserved records under this grant's original authority.
    /// Observed revocations stop ranges without waiting for proof renewal.
    pub fn ensure_registry_admitted(
        &self,
        registry: &dainet_registry::Registry,
        now: Time,
    ) -> Result<()> {
        self.ensure_fresh(now)?;
        let records = registry.records_for_governed(&self.manifest.id()?, &self.registry)?;
        dainet_registry::admitted_certificate(
            &self.registry.policy()?,
            &self.manifest,
            &dainet_registry::Bundle { records }.encode_to_vec(),
            now.unix_timestamp()
                .try_into()
                .context("transfer negative clock")?,
        )?;
        Ok(())
    }
    pub fn ensure_fresh(&self, now: Time) -> Result<()> {
        ensure!(
            now >= self.admitted_at
                && now < self.valid_before
                && std::time::Instant::now() < self.monotonic_expiry,
            "transfer grant expired or clock moved backwards"
        );
        Ok(())
    }
}
impl DurableVerifier {
    /// Fixed recipient-attestation policy: verify the exact content receipt and
    /// finalized scope, never execute a caller-provided program or attest that
    /// distinct keys establish physical/operator independence. Malformed input
    /// fails before consuming the assigned opportunity; no result means timeout
    /// and the existing conservative refund rules.
    pub fn sign_governed_transfer_decision(
        &mut self,
        request: TransferDecisionRequest<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
    ) -> Result<dainet_settlement::reference_funding::DecisionCertificate> {
        use dainet_settlement::reference_funding::{
            decision_vote_signing_bytes, scoped_work_id, validate_decision_fragment_for_rules,
            Decision, DecisionCertificate, DecisionVote,
        };
        ensure!(matches!(request.role, 2 | 3), "transfer decision role");
        request.evidence.validate()?;
        let job = request
            .evidence
            .job
            .as_ref()
            .context("transfer decision job")?;
        let key = request.signer.public_key();
        let work_id: [u8; 32] = scoped_work_id(&request.query.intent, request.role, &key)?
            .as_slice()
            .try_into()?;
        let scope = FundedRuntimeScope {
            executor: key,
            work_id,
            start_nonce: request.start_nonce,
            role: request.role,
            job: job.commitment()?,
            model: job.model.as_slice().try_into()?,
            runtime: transfer_runtime(),
            suite: transfer_suite(),
        };
        let authority = self.transfer_authority(
            job,
            &scope,
            request.query,
            request.network,
            &request.admission,
            registry,
            now,
        )?;
        let snapshot = authority.snapshot();
        let reservation = snapshot.reservation();
        let assignment = snapshot.assignment();
        let funding = reservation
            .funding
            .as_ref()
            .context("transfer decision funding")?;
        let result = request.evidence.verify(assignment, reservation)?;
        let provider = funding
            .lines
            .iter()
            .find(|line| line.role == 1)
            .and_then(|line| line.terms.as_ref())
            .context("transfer provider line")?;
        let start = reservation
            .starts
            .iter()
            .find(|start| start.work_id == provider.work_id)
            .context("transfer provider start")?;
        let phase = request.role - 1;
        let decision = Decision {
            version: 1,
            phase,
            genesis: funding.reservation_genesis.clone(),
            intent: funding.intent.clone(),
            assignment: funding.assignment.clone(),
            assignment_epoch: assignment.epoch,
            job: funding.job.clone(),
            suite: assignment.suite.clone(),
            provider_work_id: provider.work_id.clone(),
            provider_start_nonce: start.nonce.clone(),
            provider_result: result.to_vec(),
            expected_result: result.to_vec(),
            accepted: true,
            provider_units: job.units()?,
            challenge: if phase == 2 {
                reservation.challenge.clone()
            } else {
                vec![]
            },
        };
        let vote = DecisionVote {
            key: key.to_vec(),
            work_id: work_id.to_vec(),
            start_nonce: request.start_nonce.to_vec(),
            signature: request
                .signer
                .sign(&decision_vote_signing_bytes(
                    &decision,
                    &work_id,
                    &request.start_nonce,
                ))
                .to_vec(),
        };
        let certificate = DecisionCertificate {
            decision: Some(decision),
            votes: vec![vote],
        };
        validate_decision_fragment_for_rules(
            request.admission.rules,
            assignment,
            reservation,
            phase,
            snapshot.finalized().state_height,
            &certificate,
        )?;
        self.admit_funded_runtime_for_rules(
            request.admission.rules,
            request.query,
            request.network,
            &scope,
            request.admission.proofs,
            now,
        )?;
        Ok(certificate)
    }
    /// Caller must check its identity equals job.provider and enforce current
    /// owner sharing/storage/bandwidth/pause policy before sending any bytes.
    /// Failed transfer does not undo this admission. Registry records merge into
    /// the preserved local journal before admission; omitted revocations cannot
    /// erase an already observed revocation.
    #[allow(clippy::too_many_arguments)]
    pub fn admit_governed_transfer(
        &mut self,
        job: TransferJob,
        start_nonce: [u8; 32],
        query: &ReferenceQuery,
        network: &str,
        evidence: TransferAdmissionEvidence<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
    ) -> Result<AdmittedTransfer> {
        let work_id =
            dainet_settlement::reference_funding::scoped_work_id(&query.intent, 1, &job.provider)?
                .as_slice()
                .try_into()?;
        let scope = FundedRuntimeScope {
            executor: job.provider.as_slice().try_into()?,
            work_id,
            start_nonce,
            role: 1,
            job: job.commitment()?,
            model: job.model.as_slice().try_into()?,
            runtime: transfer_runtime(),
            suite: transfer_suite(),
        };
        let authority =
            self.transfer_authority(&job, &scope, query, network, &evidence, registry, now)?;
        let manifest = dainet_store::manifest::verify(evidence.manifest)?;
        let valid_before =
            (self.verifier.head.time() + Duration::from_secs(query.maximum_header_age_seconds))?;
        let duration = valid_before
            .duration_since(now)
            .context("transfer freshness exhausted")?;
        let monotonic_expiry = std::time::Instant::now()
            .checked_add(duration)
            .context("transfer deadline overflow")?;
        self.admit_funded_runtime_for_rules(
            evidence.rules,
            query,
            network,
            &scope,
            evidence.proofs,
            now,
        )?;
        Ok(AdmittedTransfer {
            rules: evidence.rules,
            job,
            work_id,
            start_nonce,
            admitted_at: now,
            valid_before,
            monotonic_expiry,
            maximum_header_age_seconds: query.maximum_header_age_seconds,
            manifest,
            registry: authority.registry().clone(),
        })
    }

    /// Refresh only a still-live permission. Its private fields and immutable
    /// admission prevent resurrection from caller-supplied job/receipt data.
    #[allow(clippy::too_many_arguments)]
    pub fn renew_governed_transfer(
        &mut self,
        grant: &mut AdmittedTransfer,
        query: &ReferenceQuery,
        network: &str,
        evidence: TransferAdmissionEvidence<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
    ) -> Result<()> {
        grant.ensure_fresh(now)?;
        ensure!(
            evidence.rules == grant.rules,
            "transfer continuation rules changed"
        );
        ensure!(
            query.maximum_header_age_seconds == grant.maximum_header_age_seconds,
            "transfer continuation freshness policy changed"
        );
        let scope = FundedRuntimeScope {
            executor: grant.job.provider.as_slice().try_into()?,
            work_id: grant.work_id,
            start_nonce: grant.start_nonce,
            role: 1,
            job: grant.job.commitment()?,
            model: grant.job.model.as_slice().try_into()?,
            runtime: transfer_runtime(),
            suite: transfer_suite(),
        };
        self.transfer_authority(&grant.job, &scope, query, network, &evidence, registry, now)?;
        let valid_before =
            (self.verifier.head.time() + Duration::from_secs(grant.maximum_header_age_seconds))?;
        ensure!(
            valid_before >= grant.valid_before,
            "transfer continuation head regressed"
        );
        let duration = valid_before
            .duration_since(now)
            .context("transfer continuation expired")?;
        let monotonic_expiry = std::time::Instant::now()
            .checked_add(duration)
            .context("transfer continuation deadline overflow")?;
        // Reusing a header must not reset the monotonic lease if wall time
        // stalls. Only authenticated head-time progress can extend that lease.
        let extension = valid_before.duration_since(grant.valid_before)?;
        let monotonic_expiry = monotonic_expiry.min(
            grant
                .monotonic_expiry
                .checked_add(extension)
                .context("transfer continuation extension overflow")?,
        );
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        let admitted: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM runtime_admissions WHERE intent=?1 AND work_id=?2 AND executor=?3 AND role=1 AND nonce=?4 AND job=?5)",
            params![query.intent.as_slice(), grant.work_id.as_slice(), grant.job.provider,
                grant.start_nonce.as_slice(), scope.job.as_slice()], |r| r.get(0))?;
        ensure!(
            admitted,
            "transfer continuation lacks exact durable admission"
        );
        grant.ensure_fresh(now)?;
        tx.commit()?;
        grant.valid_before = valid_before;
        grant.monotonic_expiry = monotonic_expiry;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn transfer_authority(
        &mut self,
        job: &TransferJob,
        scope: &FundedRuntimeScope,
        query: &ReferenceQuery,
        network: &str,
        evidence: &TransferAdmissionEvidence<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
    ) -> Result<crate::reference_runtime::FundedRuntimeAuthority> {
        ensure!(
            matches!(evidence.rules, 7 | 8),
            "unsupported transfer rules"
        );
        // The shared proof verifier borrows inputs; retain them for atomic consume.
        let proofs = &evidence.proofs;
        let authority = self.reference_funded_runtime_for_rules(
            evidence.rules,
            query,
            network,
            scope,
            FundedRuntimeProofs {
                reference: ReferenceProofs {
                    account: proofs.reference.account,
                    reservation: proofs.reference.reservation,
                    assignment: proofs.reference.assignment,
                    policy: proofs.reference.policy,
                },
                registry: proofs.registry,
            },
            now,
        )?;
        job.validate_funding(
            authority.snapshot().assignment(),
            authority.snapshot().reservation(),
        )?;
        let model = dainet_store::manifest::verify(evidence.manifest)?;
        dainet_store::funded_transfer::validate_manifest(job, &model)?;
        ensure!(
            evidence.certificate.len() <= 49152,
            "transfer certificate size"
        );
        let bundle = dainet_registry::Bundle::decode(evidence.certificate)?;
        ensure!(
            bundle.encode_to_vec() == evidence.certificate && bundle.records.len() <= 64,
            "transfer certificate encoding/count"
        );
        let seconds: u64 = now
            .unix_timestamp()
            .try_into()
            .context("transfer negative clock")?;
        registry.ingest_for_governed(&model, &bundle.records, authority.registry(), seconds)?;
        let records = registry.records_for_governed(&model.id()?, authority.registry())?;
        dainet_registry::admitted_certificate(
            &authority.registry().policy()?,
            &model,
            &dainet_registry::Bundle { records }.encode_to_vec(),
            seconds,
        )?;
        Ok(authority)
    }

    /// Restart-safe result publication requires a durable provider admission and
    /// an exact recipient signature. It never accepts a caller-chosen result hash.
    pub fn sign_governed_transfer_result(
        &mut self,
        job: &TransferJob,
        receipt: &[u8],
        signer: &Identity,
        query: &ReferenceQuery,
        proofs: GovernedResultProofs<'_>,
        now: Time,
    ) -> Result<SignedGovernedResult> {
        self.sign_governed_transfer_result_for_rules(7, job, receipt, signer, query, proofs, now)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn sign_governed_transfer_result_for_rules(
        &mut self,
        rules: u32,
        job: &TransferJob,
        receipt: &[u8],
        signer: &Identity,
        query: &ReferenceQuery,
        proofs: GovernedResultProofs<'_>,
        now: Time,
    ) -> Result<SignedGovernedResult> {
        ensure!(matches!(rules, 7 | 8), "unsupported transfer result rules");
        ensure!(
            signer.public_key().as_slice() == job.provider,
            "transfer provider signing key"
        );
        fresh(&self.verifier, now)?;
        let snapshot = self.reference_snapshot_for_rules(rules, query, proofs.reference, now)?;
        let reservation = snapshot.reservation();
        let funding = reservation.funding.as_ref().context("transfer funding")?;
        let result = verify_transfer_receipt(receipt, job, snapshot.assignment(), reservation)?;
        let root = snapshot.finalized();
        ensure!(
            reservation.remaining > 0
                && reservation.result.is_empty()
                && reservation.result_conflict.is_empty()
                && root
                    .state_height
                    .checked_add(1)
                    .is_some_and(|h| h < funding.provider_deadline),
            "transfer result lifecycle/deadline"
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
            .context("transfer provider start")?;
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
            .context("transfer result sequence exhausted")?;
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
        ensure!(bytes.len() <= 4096, "transfer result size");
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        let admitted:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM runtime_admissions WHERE intent=?1 AND work_id=?2 AND executor=?3 AND role=1 AND nonce=?4 AND job=?5 AND height<=?6)",
            params![funding.intent,work_id,job.provider,start.nonce,funding.job,root.proof_header_height],|r|r.get(0))?;
        ensure!(
            admitted,
            "transfer result lacks durable exact execution admission"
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
                "conflicting transfer result"
            );
        } else {
            let count: u64 =
                tx.query_row("SELECT COUNT(*) FROM signed_results", [], |r| r.get(0))?;
            ensure!(
                count < 4096,
                "signed transfer result capacity; preserve records"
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
