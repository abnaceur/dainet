//! Actual timed byte observation. This library supplies no peer execution,
//! finality, admission certificate or permission to spend/claim payment.
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use dainet_settlement::{
    custody_work::{
        self as wire, Challenge, CustodyJob, CustodyOffer, Observation, Round, SignedAnswer,
        SignedChallenge, ROUNDS,
    },
    reference_funding::{scoped_work_id, Assignment, Reservation},
};
use std::time::{Duration, Instant};

struct Sample {
    challenge: SignedChallenge,
    answer: Option<SignedAnswer>,
    digest: blake3::Hasher,
    offset: u64,
    deadline: Instant,
}
/// Non-cloneable observation with actual wall and monotonic duration checks.
/// The caller must consume a fresh one-use funded reviewer grant before new(),
/// and recheck that grant, original admission and owner limits on every operation.
pub struct Observer {
    job: CustodyJob,
    offer: CustodyOffer,
    witness: [u8; 32],
    work_id: Vec<u8>,
    start_nonce: Vec<u8>,
    created: Instant,
    created_at: u64,
    wall_floor: u64,
    started: Option<(u64, Instant)>,
    pending: Option<Sample>,
    rounds: Vec<Round>,
    poisoned: bool,
}
impl Observer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        job: CustodyJob,
        assignment: &Assignment,
        reservation: &Reservation,
        manifest: &crate::manifest::Manifest,
        witness: [u8; 32],
        height: u64,
        now: u64,
    ) -> Result<Self> {
        let offer = CustodyOffer::for_started_job(&job, assignment, reservation)?;
        crate::funded_transfer::validate_manifest(&job.content(), manifest)?;
        let funding = reservation.funding.as_ref().context("custody funding")?;
        ensure!(
            now > 0
                && now <= i64::MAX as u64 - 1024
                && reservation.remaining > 0
                && !reservation.cancelled
                && reservation.result == offer.commitment()?
                && reservation.result_conflict.is_empty()
                && reservation.review.is_none()
                && reservation.conflicting_review.is_none()
                && reservation.challenge.is_empty()
                && assignment
                    .reviewers
                    .iter()
                    .any(|key| key.as_slice() == witness)
                && height < funding.review_deadline,
            "custody observation not pending"
        );
        let work_id = scoped_work_id(&funding.intent, 2, &witness)?;
        let start = reservation
            .starts
            .iter()
            .find(|s| s.work_id == work_id)
            .context("custody witness start")?;
        ensure!(
            start.nonce.len() == 32
                && start.nonce.iter().any(|b| *b != 0)
                && start.height > 0
                && start.height <= height
                && start.height < funding.review_deadline,
            "custody witness finalized start scope"
        );
        Ok(Self {
            job,
            offer,
            witness,
            work_id,
            start_nonce: start.nonce.clone(),
            created: Instant::now(),
            created_at: now,
            wall_floor: now,
            started: None,
            pending: None,
            rounds: vec![],
            poisoned: false,
        })
    }
    fn time(&self, now: u64) -> Result<()> {
        ensure!(
            !self.poisoned
                && now >= self.wall_floor
                && now <= i64::MAX as u64 - 1024
                && now <= self.created_at + self.job.lease_seconds + self.job.response_seconds * 3
                && self.created.elapsed()
                    <= Duration::from_secs(self.job.lease_seconds + self.job.response_seconds * 3),
            "custody observation expired, poisoned or clock moved backwards"
        );
        if let Some((wall, start)) = self.started {
            ensure!(
                now <= wall + self.job.lease_seconds + self.job.response_seconds * 2
                    && start.elapsed()
                        <= Duration::from_secs(
                            self.job.lease_seconds + self.job.response_seconds * 2
                        ),
                "custody observation duration exceeded"
            );
        }
        if let Some(sample) = &self.pending {
            let issued = sample
                .challenge
                .challenge
                .as_ref()
                .context("custody pending challenge")?
                .issued_at;
            ensure!(
                now <= issued + self.job.response_seconds && Instant::now() <= sample.deadline,
                "custody sample response deadline"
            );
        }
        Ok(())
    }
    pub fn begin_round(&mut self, signer: &Identity, now: u64) -> Result<SignedChallenge> {
        self.time(now)?;
        ensure!(
            signer.public_key() == self.witness
                && self.pending.is_none()
                && self.rounds.len() < ROUNDS as usize,
            "custody round state/key"
        );
        let (wall, start) = self.started.unwrap_or((now, Instant::now()));
        let round = self.rounds.len() as u32;
        let offset = self.job.lease_seconds * u64::from(round) / 2;
        ensure!(
            now >= wall + offset
                && now <= wall + offset + self.job.response_seconds
                && start.elapsed() >= Duration::from_secs(offset),
            "custody round not due or missed"
        );
        let nonce = rand::random::<[u8; 32]>().to_vec();
        ensure!(
            nonce.iter().any(|b| *b != 0)
                && !self.rounds.iter().any(|r| r
                    .challenge
                    .as_ref()
                    .and_then(|s| s.challenge.as_ref())
                    .is_some_and(|c| c.nonce == nonce)),
            "custody random nonce collision"
        );
        let challenge = Challenge {
            version: 1,
            offer: Some(self.offer.clone()),
            witness: self.witness.to_vec(),
            work_id: self.work_id.clone(),
            start_nonce: self.start_nonce.clone(),
            started_at: wall,
            round,
            nonce,
            issued_at: now,
        };
        let signed = SignedChallenge {
            signature: signer
                .sign(&wire::challenge_signing_bytes(&challenge))
                .to_vec(),
            challenge: Some(challenge),
        };
        signed.verify(&self.job)?;
        self.pending = Some(Sample {
            challenge: signed.clone(),
            answer: None,
            digest: blake3::Hasher::new_derive_key("dainet/chunk/v1"),
            offset: 0,
            deadline: Instant::now() + Duration::from_secs(self.job.response_seconds),
        });
        self.started = Some((wall, start));
        self.wall_floor = now;
        Ok(signed)
    }
    pub fn accept_answer(&mut self, bytes: &[u8], now: u64) -> Result<()> {
        self.time(now)?;
        self.poisoned = true;
        let sample = self
            .pending
            .as_mut()
            .context("custody sample not started")?;
        ensure!(sample.answer.is_none(), "custody answer already set");
        let answer = SignedAnswer::decode_canonical(bytes, &self.job, &sample.challenge)?;
        sample.answer = Some(answer);
        self.wall_floor = now;
        self.poisoned = false;
        Ok(())
    }
    pub fn push(&mut self, offset: u64, bytes: &[u8], now: u64) -> Result<()> {
        self.time(now)?;
        self.poisoned = true;
        let sample = self
            .pending
            .as_mut()
            .context("custody sample not started")?;
        let answer = sample
            .answer
            .as_ref()
            .and_then(|a| a.answer.as_ref())
            .context("custody answer not authenticated")?;
        ensure!(
            offset == sample.offset && !bytes.is_empty() && bytes.len() <= crate::RANGE,
            "custody sample frame order/size"
        );
        let end = offset
            .checked_add(bytes.len() as u64)
            .context("custody sample offset overflow")?;
        ensure!(
            end <= answer.bytes,
            "custody sample exceeds committed length"
        );
        sample.digest.update(bytes);
        if end == answer.bytes {
            ensure!(
                sample.digest.finalize().as_bytes().as_slice() == answer.chunk,
                "custody sample hash mismatch"
            );
        }
        sample.offset = end;
        self.wall_floor = now;
        self.poisoned = false;
        Ok(())
    }
    pub fn finish_round(&mut self, signer: &Identity, now: u64) -> Result<Round> {
        self.time(now)?;
        ensure!(
            signer.public_key() == self.witness,
            "custody witness key changed"
        );
        let sample = self
            .pending
            .as_ref()
            .context("custody sample not started")?;
        let answer = sample
            .answer
            .as_ref()
            .and_then(|a| a.answer.as_ref())
            .context("custody answer missing")?;
        ensure!(
            sample.offset == answer.bytes
                && sample.digest.finalize().as_bytes().as_slice() == answer.chunk,
            "custody sample incomplete"
        );
        let mut round = Round {
            challenge: Some(sample.challenge.clone()),
            answer: sample.answer.clone(),
            acknowledged_at: now,
            acknowledgment: vec![],
        };
        round.acknowledgment = signer
            .sign(&wire::acknowledgment_signing_bytes(&round))
            .to_vec();
        round.verify(&self.job)?;
        self.rounds.push(round.clone());
        self.pending = None;
        self.wall_floor = now;
        Ok(round)
    }
    pub fn finish(self, now: u64) -> Result<Observation> {
        self.time(now)?;
        let (wall, start) = self.started.context("custody observation never started")?;
        ensure!(
            self.pending.is_none()
                && self.rounds.len() == ROUNDS as usize
                && now >= wall + self.job.lease_seconds
                && start.elapsed() >= Duration::from_secs(self.job.lease_seconds),
            "custody observation incomplete or early"
        );
        let observation = Observation {
            version: 1,
            rounds: self.rounds,
        };
        observation.verify(&self.job)?;
        Ok(observation)
    }
}

#[cfg(test)]
mod tests;
