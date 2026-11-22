//! Provider sample sessions: exact finalized witness starts, bounded retries,
//! and actual verified store ranges under the same live provider permission.
use super::*;
use dainet_settlement::custody_work::{answer_signing_bytes, Answer, SignedAnswer};

pub(super) struct Sample {
    challenge: SignedChallenge,
    answer: SignedAnswer,
    sent: u64,
    high_water: u64,
    wall_deadline: Time,
    deadline: std::time::Instant,
}
impl Sample {
    fn live(&self, now: Time) -> Result<()> {
        ensure!(
            now < self.wall_deadline && std::time::Instant::now() < self.deadline,
            "custody sample expired"
        );
        Ok(())
    }
}
impl DurableVerifier {
    /// A transport caller must authenticate the witness as its peer, enforce
    /// owner limits, and serialize this with range access and grant renewal.
    #[allow(clippy::too_many_arguments)]
    pub fn begin_governed_custody_sample(
        &mut self,
        grant: &mut AdmittedCustodyProvider,
        challenge: &SignedChallenge,
        signer: &Identity,
        query: &ReferenceQuery,
        network: &str,
        evidence: CustodyAdmissionEvidence<'_>,
        registry: &mut dainet_registry::Registry,
        now: Time,
    ) -> Result<SignedAnswer> {
        let live = &grant.live;
        live.admitted(registry, now)?;
        ensure!(
            evidence.rules == live.rules
                && query.intent == live.intent
                && query.maximum_header_age_seconds == live.maximum_header_age_seconds
                && signer.public_key() == live.scope.executor,
            "custody sample provider scope"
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
        let snapshot = authority.snapshot();
        let reservation = snapshot.reservation();
        let assignment = snapshot.assignment();
        let c = challenge.verify(&live.job)?;
        let offer = CustodyOffer::for_started_job(&live.job, assignment, reservation)?;
        let funding = reservation
            .funding
            .as_ref()
            .context("custody sample funding")?;
        ensure!(
            c.offer.as_ref() == Some(&offer)
                && reservation.result == offer.commitment()?
                && assignment.reviewers.contains(&c.witness)
                && c.work_id == scoped_work_id(&funding.intent, 2, &c.witness)?
                && reservation.starts.iter().any(|s| s.work_id == c.work_id
                    && s.nonce == c.start_nonce
                    && s.height > 0
                    && s.height <= snapshot.finalized().state_height
                    && s.height < funding.review_deadline)
                && c.started_at >= seconds(live.admitted_at)?
                && seconds(now)? >= c.issued_at,
            "custody sample finalized witness/offer/time"
        );
        let chunk = challenge.selected_chunk(&live.job)?;
        if let Some(previous) = grant.samples.get(&c.witness) {
            let earlier = previous.challenge.verify(&live.job)?;
            if earlier.round == c.round {
                ensure!(
                    previous.challenge == *challenge,
                    "custody round nonce already reserved"
                );
                previous.live(now)?;
                return Ok(previous.answer.clone());
            }
            ensure!(
                c.round == earlier.round + 1
                    && c.started_at == earlier.started_at
                    && c.work_id == earlier.work_id
                    && c.start_nonce == earlier.start_nonce
                    && previous.high_water
                        == previous
                            .answer
                            .answer
                            .as_ref()
                            .context("custody previous answer")?
                            .bytes,
                "custody provider round order/completion"
            );
        } else {
            ensure!(
                c.round == 0 && grant.samples.len() < 16,
                "custody sample capacity/initial round"
            );
        }
        let wall_deadline =
            Time::from_unix_timestamp((c.issued_at + live.job.response_seconds).try_into()?, 0)?;
        ensure!(now < wall_deadline, "custody sample late challenge");
        let deadline = std::time::Instant::now()
            .checked_add(wall_deadline.duration_since(now)?)
            .context("custody sample deadline overflow")?;
        let answer = Answer {
            version: 1,
            challenge: challenge.commitment().to_vec(),
            chunk: chunk.digest.clone(),
            bytes: chunk.bytes,
        };
        let answer = SignedAnswer {
            signature: signer.sign(&answer_signing_bytes(&answer)).to_vec(),
            answer: Some(answer),
        };
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        exact_admission(&tx, live)?;
        live.admitted(registry, now)?;
        tx.commit()?;
        grant.samples.insert(
            c.witness.clone(),
            Sample {
                challenge: challenge.clone(),
                answer: answer.clone(),
                sent: 0,
                high_water: 0,
                wall_deadline,
                deadline,
            },
        );
        Ok(answer)
    }
}
impl AdmittedCustodyProvider {
    /// Exact bounded store content only. Owner pause/storage/bandwidth and the
    /// absolute session deadline must additionally be enforced by the daemon.
    pub fn sample_range(
        &mut self,
        witness: &[u8],
        challenge: &[u8],
        offset: u64,
        store: &dainet_store::Store,
        registry: &dainet_registry::Registry,
        now: Time,
    ) -> Result<Vec<u8>> {
        self.live.admitted(registry, now)?;
        let sample = self
            .samples
            .get_mut(witness)
            .context("custody sample not admitted")?;
        sample.live(now)?;
        let answer = sample
            .answer
            .answer
            .as_ref()
            .context("custody sample answer")?;
        ensure!(
            challenge == sample.challenge.commitment()
                && offset < answer.bytes
                && offset <= sample.high_water,
            "custody range challenge/offset"
        );
        let size = (answer.bytes - offset).min(dainet_store::RANGE as u64);
        ensure!(
            sample
                .sent
                .checked_add(size)
                .is_some_and(|n| n <= 2 * answer.bytes),
            "custody sample retry byte budget"
        );
        let bytes = store.range(&format!("blake3:{}", hex::encode(&answer.chunk)), offset)?;
        ensure!(bytes.len() as u64 == size, "custody range size changed");
        // Charge reads before any post-read freshness failure. A retry cannot
        // turn an expired read into an unbounded serving opportunity.
        sample.sent += size;
        self.live.admitted(registry, now)?;
        sample.live(now)?;
        sample.high_water = sample.high_water.max(offset + size);
        Ok(bytes)
    }
}
