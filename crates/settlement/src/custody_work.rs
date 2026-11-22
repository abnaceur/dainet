//! Typed sampled-lease evidence, never execution or finality authority.
//! A lease offer earns nothing without the assigned observation/decision quorum.
use crate::{
    canonical, commitment, public,
    reference_funding::{Assignment, Reservation, ValidatedFunding},
    service_work::{TransferChunk, TransferJob},
};
use anyhow::{ensure, Context, Result};
use ed25519_dalek::Signature;
use prost::Message;

pub const MAX_JOB_BYTES: usize = 8192;
pub const MAX_OBSERVATION_BYTES: usize = 8192;
pub const MAX_CHUNK_BYTES: u64 = 4 * 1024 * 1024;
pub const ROUNDS: u32 = 3;
pub const MIN_RESPONSE_SECONDS: u64 = 15;
pub const MAX_RESPONSE_SECONDS: u64 = 60;

pub fn custody_runtime() -> [u8; 32] {
    blake3::derive_key(
        "dainet/funded-custody-runtime/v1",
        b"bounded-sampled-content-lease",
    )
}
pub fn custody_suite() -> [u8; 32] {
    blake3::derive_key(
        "dainet/funded-custody-suite/v1",
        b"three-timed-full-chunk-witness-rounds",
    )
}

#[derive(Clone, PartialEq, Message)]
pub struct CustodyJob {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub reservation_genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub assignment: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub model: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub payer: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub provider: Vec<u8>,
    #[prost(bytes = "vec", tag = "8")]
    pub request_nonce: Vec<u8>,
    #[prost(message, repeated, tag = "9")]
    pub chunks: Vec<TransferChunk>,
    #[prost(uint64, tag = "10")]
    pub lease_seconds: u64,
    #[prost(uint64, tag = "11")]
    pub response_seconds: u64,
}
impl CustodyJob {
    pub fn decode_canonical(bytes: &[u8]) -> Result<Self> {
        let value: Self = canonical(bytes, MAX_JOB_BYTES)?;
        value.units()?;
        Ok(value)
    }
    /// Reuse content/key bounds only. This descriptor never supplies transfer
    /// authority: custody has different outer job, runtime and suite domains.
    pub fn content(&self) -> TransferJob {
        TransferJob {
            version: self.version,
            genesis: self.genesis.clone(),
            reservation_genesis: self.reservation_genesis.clone(),
            assignment: self.assignment.clone(),
            model: self.model.clone(),
            payer: self.payer.clone(),
            provider: self.provider.clone(),
            recipient: self.payer.clone(),
            request_nonce: self.request_nonce.clone(),
            chunks: self.chunks.clone(),
        }
    }
    pub fn bytes(&self) -> Result<u64> {
        ensure!(
            self.encoded_len() <= MAX_JOB_BYTES
                && (30..=300).contains(&self.lease_seconds)
                && (MIN_RESPONSE_SECONDS..=MAX_RESPONSE_SECONDS).contains(&self.response_seconds)
                && self.lease_seconds >= self.response_seconds * 2,
            "custody job size/duration"
        );
        ensure!(
            self.chunks.iter().all(|c| c.bytes <= MAX_CHUNK_BYTES),
            "custody sample chunk bound"
        );
        self.content().units()
    }
    /// Integer byte-seconds; pricing performs one checked division for the line.
    pub fn units(&self) -> Result<u64> {
        self.bytes()?
            .checked_mul(self.lease_seconds)
            .context("custody unit overflow")
    }
    pub fn commitment(&self) -> Result<[u8; 32]> {
        self.units()?;
        Ok(blake3::derive_key(
            "dainet/funded-custody-job/v1",
            &self.encode_to_vec(),
        ))
    }
    pub fn validate_funding(
        &self,
        assignment: &Assignment,
        reservation: &Reservation,
    ) -> Result<()> {
        assignment.validate_for_rules(7)?;
        let funding = reservation.funding.as_ref().context("custody funding")?;
        ValidatedFunding::verify_unsigned_decision_for_rules(
            7,
            funding.clone(),
            assignment,
            funding
                .provider_deadline
                .checked_sub(1)
                .context("custody deadline")?,
        )?;
        ensure!(
            self.genesis == assignment.genesis
                && self.assignment == assignment.id()?
                && self.model == assignment.model
                && assignment.runtime == custody_runtime()
                && assignment.suite == custody_suite()
                && self.reservation_genesis == funding.reservation_genesis
                && self.payer == funding.payer
                && self.provider == funding.provider
                && self.commitment()?.as_slice() == funding.job,
            "custody funded scope"
        );
        let line = funding
            .lines
            .iter()
            .find(|l| l.role == 1)
            .and_then(|l| l.terms.as_ref())
            .context("custody provider line")?;
        ensure!(
            line.maximum_units == self.units()?,
            "custody exact byte-seconds"
        );
        Ok(())
    }
}

/// The initial provider result commits an offer, NOT completed persistence.
#[derive(Clone, PartialEq, Message)]
pub struct CustodyOffer {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub job: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub intent: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub work_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub start_nonce: Vec<u8>,
}
impl CustodyOffer {
    pub fn for_started_job(
        job: &CustodyJob,
        assignment: &Assignment,
        reservation: &Reservation,
    ) -> Result<Self> {
        job.validate_funding(assignment, reservation)?;
        let funding = reservation.funding.as_ref().context("custody funding")?;
        let work_id = crate::reference_funding::scoped_work_id(&funding.intent, 1, &job.provider)?;
        let start = reservation
            .starts
            .iter()
            .find(|s| s.work_id == work_id)
            .context("custody provider start")?;
        commitment(&start.nonce)?;
        ensure!(
            start.height > 0 && start.height < funding.provider_deadline,
            "custody provider start height"
        );
        Ok(Self {
            version: 1,
            job: job.commitment()?.to_vec(),
            intent: funding.intent.clone(),
            work_id,
            start_nonce: start.nonce.clone(),
        })
    }
    pub fn commitment(&self) -> Result<[u8; 32]> {
        ensure!(self.version == 1, "custody offer version");
        for field in [&self.job, &self.intent, &self.work_id, &self.start_nonce] {
            commitment(field)?;
        }
        Ok(blake3::derive_key(
            "dainet/funded-custody-offer/v1",
            &self.encode_to_vec(),
        ))
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct Challenge {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, optional, tag = "2")]
    pub offer: Option<CustodyOffer>,
    #[prost(bytes = "vec", tag = "3")]
    pub witness: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub work_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub start_nonce: Vec<u8>,
    #[prost(uint64, tag = "6")]
    pub started_at: u64,
    #[prost(uint32, tag = "7")]
    pub round: u32,
    #[prost(bytes = "vec", tag = "8")]
    pub nonce: Vec<u8>,
    #[prost(uint64, tag = "9")]
    pub issued_at: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct SignedChallenge {
    #[prost(message, optional, tag = "1")]
    pub challenge: Option<Challenge>,
    #[prost(bytes = "vec", tag = "2")]
    pub signature: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Answer {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub challenge: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub chunk: Vec<u8>,
    #[prost(uint64, tag = "4")]
    pub bytes: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct SignedAnswer {
    #[prost(message, optional, tag = "1")]
    pub answer: Option<Answer>,
    #[prost(bytes = "vec", tag = "2")]
    pub signature: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Round {
    #[prost(message, optional, tag = "1")]
    pub challenge: Option<SignedChallenge>,
    #[prost(message, optional, tag = "2")]
    pub answer: Option<SignedAnswer>,
    #[prost(uint64, tag = "3")]
    pub acknowledged_at: u64,
    #[prost(bytes = "vec", tag = "4")]
    pub acknowledgment: Vec<u8>,
}
pub fn challenge_signing_bytes(value: &Challenge) -> Vec<u8> {
    [
        b"dainet/funded-custody-challenge/v1\0".as_slice(),
        &value.encode_to_vec(),
    ]
    .concat()
}
pub fn answer_signing_bytes(value: &Answer) -> Vec<u8> {
    [
        b"dainet/funded-custody-answer/v1\0".as_slice(),
        &value.encode_to_vec(),
    ]
    .concat()
}
pub fn acknowledgment_signing_bytes(value: &Round) -> Vec<u8> {
    let mut body = value.clone();
    body.acknowledgment.clear();
    [
        b"dainet/funded-custody-observation/v1\0".as_slice(),
        &body.encode_to_vec(),
    ]
    .concat()
}
impl SignedChallenge {
    /// Caller separately proves finalized funding/start and live observation.
    pub fn verify(&self, job: &CustodyJob) -> Result<&Challenge> {
        ensure!(self.encoded_len() <= 1024, "custody challenge size");
        let c = self.challenge.as_ref().context("custody challenge")?;
        let offer = c.offer.as_ref().context("custody offer")?;
        offer.commitment()?;
        ensure!(
            c.version == 1
                && c.round < ROUNDS
                && offer.job == job.commitment()?
                && c.witness != job.payer
                && c.witness != job.provider
                && c.started_at > 0,
            "custody challenge scope"
        );
        for field in [&c.work_id, &c.start_nonce, &c.nonce] {
            commitment(field)?;
        }
        let earliest = c
            .started_at
            .checked_add(job.lease_seconds * u64::from(c.round) / 2)
            .context("custody round clock overflow")?;
        ensure!(
            c.issued_at >= earliest
                && c.issued_at
                    <= earliest
                        .checked_add(job.response_seconds)
                        .context("custody round deadline overflow")?
                && c.issued_at <= i64::MAX as u64 - job.response_seconds,
            "custody round timing"
        );
        ensure!(
            c.round != 0 || c.issued_at == c.started_at,
            "custody observation begins with first challenge"
        );
        public(&c.witness)?.verify_strict(
            &challenge_signing_bytes(c),
            &Signature::from_slice(&self.signature)?,
        )?;
        Ok(c)
    }
    pub fn commitment(&self) -> [u8; 32] {
        blake3::derive_key(
            "dainet/funded-custody-signed-challenge/v1",
            &self.encode_to_vec(),
        )
    }
    pub fn selected_chunk<'a>(&self, job: &'a CustodyJob) -> Result<&'a TransferChunk> {
        self.verify(job)?;
        let seed = blake3::derive_key("dainet/funded-custody-selection/v1", &self.encode_to_vec());
        let index = u64::from_be_bytes(seed[..8].try_into()?) % job.chunks.len() as u64;
        Ok(&job.chunks[index as usize])
    }
}
impl Round {
    pub fn verify(&self, job: &CustodyJob) -> Result<&Challenge> {
        ensure!(self.encoded_len() <= 2048, "custody round size");
        let signed = self.challenge.as_ref().context("custody round challenge")?;
        let c = signed.verify(job)?;
        let signed_answer = self.answer.as_ref().context("custody round answer")?;
        signed_answer.verify(job, signed)?;
        ensure!(
            self.acknowledged_at >= c.issued_at
                && self.acknowledged_at <= c.issued_at + job.response_seconds,
            "custody response scope/timing"
        );
        public(&c.witness)?.verify_strict(
            &acknowledgment_signing_bytes(self),
            &Signature::from_slice(&self.acknowledgment)?,
        )?;
        Ok(c)
    }
}

impl SignedAnswer {
    pub fn decode_canonical(
        bytes: &[u8],
        job: &CustodyJob,
        challenge: &SignedChallenge,
    ) -> Result<Self> {
        let value: Self = canonical(bytes, 512)?;
        value.verify(job, challenge)?;
        Ok(value)
    }
    pub fn verify(&self, job: &CustodyJob, challenge: &SignedChallenge) -> Result<&Answer> {
        ensure!(self.encoded_len() <= 512, "custody answer size");
        let chunk = challenge.selected_chunk(job)?;
        let answer = self.answer.as_ref().context("custody answer")?;
        ensure!(
            answer.version == 1
                && answer.challenge == challenge.commitment()
                && answer.chunk == chunk.digest
                && answer.bytes == chunk.bytes,
            "custody answer content scope"
        );
        public(&job.provider)?.verify_strict(
            &answer_signing_bytes(answer),
            &Signature::from_slice(&self.signature)?,
        )?;
        Ok(answer)
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct Observation {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, repeated, tag = "2")]
    pub rounds: Vec<Round>,
}
impl Observation {
    pub fn decode_canonical(bytes: &[u8], job: &CustodyJob) -> Result<Self> {
        let value: Self = canonical(bytes, MAX_OBSERVATION_BYTES)?;
        value.verify(job)?;
        Ok(value)
    }
    /// Read-only provenance and claimed timing. Actual elapsed time, complete
    /// streamed bytes and fresh one-use authority belong to the observer grant.
    pub fn verify(&self, job: &CustodyJob) -> Result<&Challenge> {
        ensure!(
            self.version == 1
                && self.encoded_len() <= MAX_OBSERVATION_BYTES
                && self.rounds.len() == ROUNDS as usize,
            "custody observation count/size"
        );
        let first = self.rounds[0].verify(job)?;
        let mut nonces = std::collections::BTreeSet::new();
        let mut previous_ack = 0;
        for (index, round) in self.rounds.iter().enumerate() {
            let c = round.verify(job)?;
            ensure!(
                c.round == index as u32
                    && c.offer == first.offer
                    && c.witness == first.witness
                    && c.work_id == first.work_id
                    && c.start_nonce == first.start_nonce
                    && c.started_at == first.started_at
                    && c.issued_at >= previous_ack
                    && nonces.insert(&c.nonce),
                "custody round sequence/scope/replay"
            );
            previous_ack = round.acknowledged_at;
        }
        ensure!(
            self.rounds[2].acknowledged_at >= first.started_at + job.lease_seconds,
            "custody observation duration"
        );
        Ok(first)
    }
    pub fn verify_funding(
        &self,
        job: &CustodyJob,
        assignment: &Assignment,
        reservation: &Reservation,
    ) -> Result<()> {
        let c = self.verify(job)?;
        let expected = CustodyOffer::for_started_job(job, assignment, reservation)?;
        ensure!(
            c.offer.as_ref() == Some(&expected)
                && reservation.result == expected.commitment()?
                && reservation.result_conflict.is_empty()
                && assignment.reviewers.contains(&c.witness),
            "custody funded witness/offer"
        );
        let funding = reservation.funding.as_ref().context("custody funding")?;
        ensure!(
            c.work_id == crate::reference_funding::scoped_work_id(&funding.intent, 2, &c.witness)?
                && reservation.starts.iter().any(|s| s.work_id == c.work_id
                    && s.nonce == c.start_nonce
                    && s.height > 0
                    && s.height < funding.review_deadline),
            "custody exact witness start"
        );
        Ok(())
    }
}

pub const MAX_REVIEW_EVIDENCE_BYTES: usize = 20_000;
/// Historical signed witness evidence, not permission to start an observation.
/// This is retained beside its exact vote before either is sent to peers.
#[derive(Clone, PartialEq, Message)]
pub struct ReviewEvidence {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, optional, tag = "2")]
    pub job: Option<CustodyJob>,
    #[prost(message, optional, tag = "3")]
    pub observation: Option<Observation>,
    #[prost(message, optional, tag = "4")]
    pub certificate: Option<crate::reference_funding::DecisionCertificate>,
}
impl ReviewEvidence {
    pub fn decode_canonical(bytes: &[u8]) -> Result<Self> {
        let value: Self = canonical(bytes, MAX_REVIEW_EVIDENCE_BYTES)?;
        value.validate()?;
        Ok(value)
    }
    pub fn validate(&self) -> Result<&Challenge> {
        use crate::reference_funding::{decision_vote_signing_bytes, Decision};
        ensure!(
            self.version == 1 && self.encoded_len() <= MAX_REVIEW_EVIDENCE_BYTES,
            "custody review evidence version/size"
        );
        let job = self.job.as_ref().context("custody review job")?;
        let c = self
            .observation
            .as_ref()
            .context("custody review observation")?
            .verify(job)?;
        let offer = c.offer.as_ref().context("custody review offer")?;
        let cert = self
            .certificate
            .as_ref()
            .context("custody review certificate")?;
        ensure!(
            cert.votes.len() == 1,
            "custody review requires exact witness vote"
        );
        let d = cert.decision.as_ref().context("custody review decision")?;
        let expected = Decision {
            version: 1,
            phase: 1,
            genesis: job.reservation_genesis.clone(),
            intent: offer.intent.clone(),
            assignment: job.assignment.clone(),
            assignment_epoch: d.assignment_epoch,
            job: job.commitment()?.to_vec(),
            suite: custody_suite().to_vec(),
            provider_work_id: offer.work_id.clone(),
            provider_start_nonce: offer.start_nonce.clone(),
            provider_result: offer.commitment()?.to_vec(),
            expected_result: offer.commitment()?.to_vec(),
            accepted: true,
            provider_units: job.units()?,
            challenge: vec![],
        };
        let vote = &cert.votes[0];
        ensure!(
            d == &expected
                && d.assignment_epoch > 0
                && vote.key == c.witness
                && vote.work_id == c.work_id
                && vote.start_nonce == c.start_nonce,
            "custody observation/vote mismatch"
        );
        public(&vote.key)?.verify_strict(
            &decision_vote_signing_bytes(d, &vote.work_id, &vote.start_nonce),
            &Signature::from_slice(&vote.signature)?,
        )?;
        Ok(c)
    }
    /// Historical verification intentionally does not claim that review is still
    /// active. Fresh admission and current phase checks are separate boundaries.
    pub fn verify_funding(&self, assignment: &Assignment, reservation: &Reservation) -> Result<()> {
        self.validate()?;
        let job = self.job.as_ref().context("custody review job")?;
        self.observation
            .as_ref()
            .context("custody observation")?
            .verify_funding(job, assignment, reservation)?;
        ensure!(
            self.certificate
                .as_ref()
                .and_then(|c| c.decision.as_ref())
                .is_some_and(|d| d.assignment_epoch == assignment.epoch),
            "custody historical epoch mismatch"
        );
        Ok(())
    }
}
/// Authenticated historical attestations from the original assigned quorum.
/// Missing evidence is not a rejection verdict; it cannot authorize a vote.
/// Distinct keys still do not establish physical/operator independence.
pub fn verify_historical_quorum(
    job: &CustodyJob,
    assignment: &Assignment,
    reservation: &Reservation,
    reviews: &[ReviewEvidence],
) -> Result<[u8; 32]> {
    job.validate_funding(assignment, reservation)?;
    ensure!(
        reviews.len() >= assignment.review_quorum()?
            && reviews.len() <= assignment.reviewers.len()
            && reviews.iter().map(Message::encoded_len).sum::<usize>() <= 131072,
        "custody historical quorum count/size"
    );
    let mut seen = std::collections::BTreeSet::new();
    for evidence in reviews {
        ensure!(
            evidence.job.as_ref() == Some(job),
            "custody historical job changed"
        );
        evidence.verify_funding(assignment, reservation)?;
        let witness = &evidence.validate()?.witness;
        ensure!(seen.insert(witness), "custody historical witness repeated");
    }
    CustodyOffer::for_started_job(job, assignment, reservation)?.commitment()
}

/// Provider artifact version 4 advertises the exact offer, not completed custody.
#[derive(Clone, PartialEq, Message)]
pub struct OfferEvidence {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, optional, tag = "2")]
    pub job: Option<CustodyJob>,
    #[prost(message, optional, tag = "3")]
    pub offer: Option<CustodyOffer>,
}
impl OfferEvidence {
    pub fn decode_canonical(bytes: &[u8]) -> Result<Self> {
        let value: Self = canonical(bytes, 12288)?;
        value.validate()?;
        Ok(value)
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 4 && self.encoded_len() <= 12288,
            "custody offer evidence version/size"
        );
        let job = self.job.as_ref().context("custody offer job")?;
        let offer = self.offer.as_ref().context("custody offer body")?;
        offer.commitment()?;
        ensure!(
            offer.job == job.commitment()?
                && offer.work_id
                    == crate::reference_funding::scoped_work_id(&offer.intent, 1, &job.provider)?,
            "custody offer job/work mismatch"
        );
        Ok(())
    }
    pub fn verify_funding(
        &self,
        assignment: &Assignment,
        reservation: &Reservation,
    ) -> Result<[u8; 32]> {
        self.validate()?;
        let job = self.job.as_ref().context("custody offer job")?;
        let expected = CustodyOffer::for_started_job(job, assignment, reservation)?;
        ensure!(
            self.offer.as_ref() == Some(&expected)
                && (reservation.result.is_empty()
                    || reservation.result == expected.commitment()?)
                && reservation.result_conflict.is_empty(),
            "custody funded offer mismatch"
        );
        expected.commitment()
    }
}
