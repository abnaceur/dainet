//! An adjudicator verifies preserved quorum observations. It never pretends a
//! current sample proves an earlier lease, nor turns missing history into a vote.
use super::*;
use dainet_settlement::custody_work::{verify_historical_quorum, ReviewEvidence};

pub struct CustodyAdjudicationRequest<'a> {
    pub job: &'a CustodyJob,
    pub reviews: &'a [ReviewEvidence],
    pub signer: &'a Identity,
    pub start_nonce: [u8; 32],
    pub query: &'a ReferenceQuery,
    pub network: &'a str,
    pub admission: CustodyAdmissionEvidence<'a>,
}
impl DurableVerifier {
    pub fn sign_governed_custody_adjudication(
        &mut self,
        request: CustodyAdjudicationRequest<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
    ) -> Result<DecisionCertificate> {
        let scope = custody_scope(
            request.job,
            &request.query.intent,
            request.signer.public_key(),
            3,
            request.start_nonce,
        )?;
        let authority = self.custody_authority(
            request.job,
            &scope,
            request.query,
            request.network,
            &request.admission,
            registry,
            now,
            false,
        )?;
        let snapshot = authority.snapshot();
        let reservation = snapshot.reservation();
        let funding = reservation
            .funding
            .as_ref()
            .context("custody adjudication funding")?;
        let result = verify_historical_quorum(
            request.job,
            snapshot.assignment(),
            reservation,
            request.reviews,
        )?;
        let at = seconds(now)?;
        ensure!(
            request.reviews.iter().all(|e| e
                .observation
                .as_ref()
                .is_some_and(|o| o.rounds.iter().all(|r| r.acknowledged_at <= at))),
            "custody observation is in the future"
        );
        let offer = CustodyOffer::for_started_job(request.job, snapshot.assignment(), reservation)?;
        let decision = Decision {
            version: 1,
            phase: 2,
            genesis: funding.reservation_genesis.clone(),
            intent: funding.intent.clone(),
            assignment: funding.assignment.clone(),
            assignment_epoch: snapshot.assignment().epoch,
            job: funding.job.clone(),
            suite: snapshot.assignment().suite.clone(),
            provider_work_id: offer.work_id,
            provider_start_nonce: offer.start_nonce,
            provider_result: result.to_vec(),
            expected_result: result.to_vec(),
            accepted: true,
            provider_units: request.job.units()?,
            challenge: reservation.challenge.clone(),
        };
        let vote = DecisionVote {
            key: request.signer.public_key().to_vec(),
            work_id: scope.work_id.to_vec(),
            start_nonce: scope.start_nonce.to_vec(),
            signature: request
                .signer
                .sign(&decision_vote_signing_bytes(
                    &decision,
                    &scope.work_id,
                    &scope.start_nonce,
                ))
                .to_vec(),
        };
        let cert = DecisionCertificate {
            decision: Some(decision),
            votes: vec![vote],
        };
        validate_decision_fragment_for_rules(
            request.admission.rules,
            snapshot.assignment(),
            reservation,
            2,
            snapshot.finalized().state_height,
            &cert,
        )?;
        self.admit_funded_runtime_for_rules(
            request.admission.rules,
            request.query,
            request.network,
            &scope,
            request.admission.proofs,
            now,
        )?;
        Ok(cert)
    }
}
