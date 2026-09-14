//! Experimental, one-shot reference inference admission. This authenticates a
//! funded job and records a local start tombstone, not computation or payment.
mod signing;
pub use signing::{SignedStart, StartSigningProofs};

use crate::journal::{fresh, guard, observe_work_time, DurableVerifier};
use anyhow::{ensure, Context, Result};
use dainet_public_application::proof;
use dainet_settlement::wire::{HoldState, Start};
use prost::Message;
use rand::RngCore;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use std::time::Duration;
use tendermint::{Hash, Time};

/// Trusted local configuration, never populated from a job or its proof. Policy,
/// suite, model and runtime roots require independent admission outside this API.
#[derive(Clone, PartialEq, Message)]
pub struct WorkPolicy {
    #[prost(bytes = "vec", tag = "1")]
    pub application_genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub provider: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub policy: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub suite: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub model: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub runtime: Vec<u8>,
    #[prost(uint64, tag = "7")]
    pub maximum_header_age_seconds: u64,
    #[prost(uint64, tag = "8")]
    pub minimum_claim_lead_blocks: u64,
}
#[derive(Clone, PartialEq, Message)]
struct JobCommitment {
    #[prost(bytes = "vec", tag = "1")]
    model: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    runtime: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    suite: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    input: Vec<u8>,
    #[prost(uint32, tag = "5")]
    maximum_output_tokens: u32,
}
/// One exact UTF-8 plain prompt, fixed greedy reference adapter, no templates or
/// caller-supplied runtime options. Never persist/debug-print the prompt.
pub struct ReferenceJob {
    payload: String,
    descriptor: JobCommitment,
}
impl ReferenceJob {
    pub fn new(policy: &WorkPolicy, prompt: String, maximum_output_tokens: u32) -> Result<Self> {
        validate_policy(policy)?;
        ensure!(
            !prompt.is_empty() && prompt.len() <= 4096 && (1..=32).contains(&maximum_output_tokens),
            "reference job bounds"
        );
        Ok(Self {
            descriptor: JobCommitment {
                model: policy.model.clone(),
                runtime: policy.runtime.clone(),
                suite: policy.suite.clone(),
                input: blake3::derive_key("dainet/reference-input/v1", prompt.as_bytes()).to_vec(),
                maximum_output_tokens,
            },
            payload: prompt,
        })
    }
    pub fn ensure_policy(&self, policy: &WorkPolicy) -> Result<()> {
        validate_policy(policy)?;
        ensure!(
            self.descriptor.model == policy.model
                && self.descriptor.runtime == policy.runtime
                && self.descriptor.suite == policy.suite,
            "job executable policy mismatch"
        );
        Ok(())
    }
    pub fn commitment(&self) -> [u8; 32] {
        blake3::derive_key("dainet/reference-job/v1", &self.descriptor.encode_to_vec())
    }
    pub fn prompt(&self) -> &str {
        &self.payload
    }
    pub fn maximum_output_tokens(&self) -> u32 {
        self.descriptor.maximum_output_tokens
    }
}
/// Not cloneable or deserializable. Capture before requesting fresh header inputs.
pub struct WorkCheck {
    height: u64,
    header_hash: Hash,
    chain: tendermint::chain::Id,
    started_at: Time,
}
/// Exact accepted quote selected locally after negotiation. No remotely supplied
/// defaults: all fields must match the committed payer-signed line.
#[derive(Clone)]
pub struct WorkOffer {
    pub intent: [u8; 32],
    pub work_id: [u8; 32],
    pub payer: [u8; 32],
    pub price_numerator: u64,
    pub price_denominator: u64,
}
/// A one-use local admission record. Resource reservation, isolation, actual
/// verifier execution and claim submission remain separate required boundaries.
pub struct AdmittedWork {
    job: ReferenceJob,
    maximum_charge: u64,
    state_height: u64,
    policy: WorkPolicy,
    offer: WorkOffer,
    admitted_at: Time,
    valid_before: Time,
    claim_deadline: u64,
    application_root: [u8; 32],
    proof_header_hash: Hash,
    monotonic_expiry: std::time::Instant,
    start_nonce: Option<[u8; 32]>,
}
impl AdmittedWork {
    pub fn start_nonce(&self) -> Option<&[u8; 32]> {
        self.start_nonce.as_ref()
    }
    /// Recheck immediately before the consumed runtime handoff. This limits
    /// delayed local launches; it is not a fresh proof that cancellation is absent.
    pub fn ensure_fresh(&self, now: Time) -> Result<()> {
        ensure!(
            now >= self.admitted_at
                && now < self.valid_before
                && std::time::Instant::now() < self.monotonic_expiry,
            "execution admission expired or clock moved backwards"
        );
        Ok(())
    }
    pub fn policy(&self) -> &WorkPolicy {
        &self.policy
    }
    pub fn offer(&self) -> &WorkOffer {
        &self.offer
    }
    pub fn claim_deadline(&self) -> u64 {
        self.claim_deadline
    }
    pub fn application_root(&self) -> &[u8; 32] {
        &self.application_root
    }
    pub fn proof_header_hash(&self) -> Hash {
        self.proof_header_hash
    }
    pub fn job(&self) -> &ReferenceJob {
        &self.job
    }
    pub fn maximum_charge(&self) -> u64 {
        self.maximum_charge
    }
    pub fn state_height(&self) -> u64 {
        self.state_height
    }
}
/// Returned only after its OS-random nonce and exact request are durable. No
/// cloning, decoding or implicit restart recovery can recreate this capability.
pub struct StartTicket {
    policy: WorkPolicy,
    offer: WorkOffer,
    job: Option<ReferenceJob>,
    request: Start,
    checkpoint: crate::Checkpoint,
    prepared_at: Time,
}
impl StartTicket {
    /// The local provider signs this exact request in the correct settlement
    /// transaction domain. Transport/signing are not performed by this API.
    pub fn request(&self) -> &Start {
        &self.request
    }
}
impl DurableVerifier {
    /// Prepare one exact funded v4 line; this neither signs nor executes work.
    pub fn prepare_reference_start(
        &mut self,
        policy: &WorkPolicy,
        offer: &WorkOffer,
        job: ReferenceJob,
        inclusion: &[u8],
        now: Time,
    ) -> Result<StartTicket> {
        validate_policy(policy)?;
        fresh(&self.verifier, now)?;
        let cp = self.checkpoint();
        let header_time = self.verifier.head.time();
        ensure!(
            header_time <= now
                && now < (header_time + Duration::from_secs(policy.maximum_header_age_seconds))?,
            "preparation head stale"
        );
        let root = crate::state_root(&self.verifier.head)?;
        let hold = proof::verify_hold_for_rules(
            inclusion,
            policy.application_genesis.as_slice().try_into()?,
            root.state_height,
            &root.root,
            &offer.intent,
            2,
        )?;
        eligible(&hold, policy, offer, &job, root.state_height)?;
        let mut nonce = [0u8; 32];
        rand::rngs::OsRng
            .try_fill_bytes(&mut nonce)
            .map_err(|_| anyhow::anyhow!("OS entropy unavailable"))?;
        ensure!(nonce.iter().any(|n| *n != 0), "invalid random nonce");
        let request = Start {
            intent: offer.intent.to_vec(),
            line: hold.lines[0].terms.clone(),
            nonce: nonce.to_vec(),
            claim_deadline: hold.terms.as_ref().context("hold terms")?.claim_deadline,
        };
        let payload = request.encode_to_vec();
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        pin_work_policy(&tx, &policy.encode_to_vec())?;
        let used: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM work_starts WHERE work_id=?1)",
            [&offer.work_id],
            |r| r.get(0),
        )?;
        ensure!(!used, "work already executed locally");
        let count: u64 =
            tx.query_row("SELECT COUNT(*) FROM start_preparations", [], |r| r.get(0))?;
        ensure!(count < 4096, "preparation history full; preserve records");
        tx.execute(
            "INSERT INTO start_preparations VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                &offer.work_id,
                &offer.intent,
                &job.commitment(),
                &payload,
                cp.height,
                cp.block_hash.as_bytes(),
                now.to_string()
            ],
        )
        .context("work already prepared or journal unavailable")?;
        tx.commit()?;
        Ok(StartTicket {
            policy: policy.clone(),
            offer: offer.clone(),
            job: Some(job),
            request,
            checkpoint: cp,
            prepared_at: now,
        })
    }
    /// Consumes only this journal's prepared nonce after its exact witnessed
    /// start commits; writes the execution tombstone before returning a grant.
    pub fn admit_started_reference_work(
        &mut self,
        ticket: &mut StartTicket,
        inclusion: &[u8],
        now: Time,
    ) -> Result<AdmittedWork> {
        let policy = &ticket.policy;
        let job = ticket
            .job
            .as_ref()
            .context("start ticket already consumed")?;
        validate_policy(policy)?;
        fresh(&self.verifier, now)?;
        let cp = self.checkpoint();
        ensure!(
            cp.chain_id == ticket.checkpoint.chain_id
                && cp.height > ticket.checkpoint.height
                && now >= ticket.prepared_at,
            "start requires successor on prepared history"
        );
        let header_time = self.verifier.head.time();
        ensure!(
            header_time <= now
                && now < (header_time + Duration::from_secs(policy.maximum_header_age_seconds))?,
            "started-work head stale"
        );
        let root = crate::state_root(&self.verifier.head)?;
        let hold = proof::verify_started_hold(
            inclusion,
            policy.application_genesis.as_slice().try_into()?,
            root.state_height,
            &root.root,
            &ticket.request,
            &policy.provider,
        )?;
        ensure!(
            hold.lines[0]
                .started
                .as_ref()
                .context("verified start")?
                .height
                >= ticket.checkpoint.height,
            "start predates local preparation"
        );
        let charge = eligible_phase(&hold, policy, &ticket.offer, job, root.state_height, true)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        pin_work_policy(&tx, &policy.encode_to_vec())?;
        let expected = ticket.request.encode_to_vec();
        let recorded: (Vec<u8>,Vec<u8>,Vec<u8>,u64,Vec<u8>,String) = tx.query_row("SELECT intent,job,request,height,header_hash,prepared_at FROM start_preparations WHERE work_id=?1", [&ticket.offer.work_id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))
            .context("start was not prepared in this journal")?;
        ensure!(
            recorded.0 == ticket.offer.intent
                && recorded.1 == job.commitment()
                && recorded.2 == expected
                && recorded.3 == ticket.checkpoint.height
                && recorded.4 == ticket.checkpoint.block_hash.as_bytes()
                && recorded.5 == ticket.prepared_at.to_string(),
            "prepared context differs"
        );
        let predecessor: Vec<u8> = tx.query_row(
            "SELECT hash FROM headers WHERE height=?1",
            [ticket.checkpoint.height],
            |r| r.get(0),
        )?;
        ensure!(
            predecessor == ticket.checkpoint.block_hash.as_bytes(),
            "prepared history differs"
        );
        let count: u64 = tx.query_row("SELECT COUNT(*) FROM work_starts", [], |r| r.get(0))?;
        ensure!(count < 4096, "work history capacity; preserve tombstones");
        tx.execute(
            "INSERT INTO work_starts VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                &ticket.offer.work_id,
                &ticket.offer.intent,
                &job.commitment(),
                root.state_height,
                cp.block_hash.as_bytes(),
                now.to_string()
            ],
        )
        .context("work already started or journal unavailable")?;
        tx.commit()?;
        Ok(AdmittedWork {
            maximum_charge: charge,
            state_height: root.state_height,
            policy: ticket.policy.clone(),
            offer: ticket.offer.clone(),
            job: ticket.job.take().context("consumed ticket")?,
            admitted_at: now,
            valid_before: (header_time + Duration::from_secs(policy.maximum_header_age_seconds))?,
            claim_deadline: ticket.request.claim_deadline,
            application_root: root.root,
            proof_header_hash: cp.block_hash,
            monotonic_expiry: std::time::Instant::now()
                + Duration::from_secs(policy.maximum_header_age_seconds),
            start_nonce: Some(ticket.request.nonce.as_slice().try_into()?),
        })
    }
    pub fn begin_work_check(&mut self, now: Time) -> Result<WorkCheck> {
        fresh(&self.verifier, now)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        tx.commit()?;
        let cp = self.checkpoint();
        Ok(WorkCheck {
            height: cp.height,
            header_hash: cp.block_hash,
            chain: cp.chain_id,
            started_at: now,
        })
    }
    /// Requires a witnessed successor timestamped after the check began, current
    /// root inclusion and unused whole-job funding. Atomically records the start
    /// before returning. Failure after admission never permits automatic replay.
    pub fn admit_reference_work(
        &mut self,
        check: WorkCheck,
        policy: &WorkPolicy,
        offer: &WorkOffer,
        job: ReferenceJob,
        inclusion: &[u8],
        now: Time,
    ) -> Result<AdmittedWork> {
        validate_policy(policy)?;
        fresh(&self.verifier, now)?;
        let cp = self.checkpoint();
        ensure!(
            cp.chain_id == check.chain
                && cp.height > check.height
                && cp.block_hash != check.header_hash
                && now >= check.started_at,
            "fresh successor required after work check"
        );
        let header_time = self.verifier.head.time();
        ensure!(
            header_time > check.started_at
                && header_time <= now
                && now < (header_time + Duration::from_secs(policy.maximum_header_age_seconds))?,
            "work head stale or not timestamped after check"
        );
        let root = crate::state_root(&self.verifier.head)?;
        let genesis = policy.application_genesis.as_slice().try_into()?;
        let hold = proof::verify_hold_for_rules(
            inclusion,
            genesis,
            root.state_height,
            &root.root,
            &offer.intent,
            0,
        )?;
        let charge = eligible(&hold, policy, offer, &job, root.state_height)?;
        let metadata = policy.encode_to_vec();
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        let predecessor: Vec<u8> = tx
            .query_row(
                "SELECT hash FROM headers WHERE height=?1",
                [check.height],
                |r| r.get(0),
            )
            .context("work check belongs to another trust history")?;
        ensure!(
            predecessor == check.header_hash.as_bytes(),
            "work check history mismatch"
        );
        pin_work_policy(&tx, &metadata)?;
        let count: u64 = tx.query_row("SELECT COUNT(*) FROM work_starts", [], |r| r.get(0))?;
        ensure!(count < 4096, "work history capacity; preserve tombstones");
        // Primary key provides inter-process replay exclusion inside the same
        // private trust journal. It is intentionally never cleared on restart.
        tx.execute(
            "INSERT INTO work_starts VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                &offer.work_id,
                &offer.intent,
                &job.commitment(),
                root.state_height,
                cp.block_hash.as_bytes(),
                now.to_string()
            ],
        )
        .context("work already started or journal unavailable")?;
        tx.commit()?;
        Ok(AdmittedWork {
            job,
            maximum_charge: charge,
            state_height: root.state_height,
            policy: policy.clone(),
            offer: offer.clone(),
            admitted_at: now,
            valid_before: (header_time + Duration::from_secs(policy.maximum_header_age_seconds))?,
            claim_deadline: hold
                .terms
                .as_ref()
                .context("missing checked hold terms")?
                .claim_deadline,
            application_root: root.root,
            proof_header_hash: cp.block_hash,
            monotonic_expiry: std::time::Instant::now()
                + Duration::from_secs(policy.maximum_header_age_seconds),
            start_nonce: None,
        })
    }
}
fn pin_work_policy(db: &rusqlite::Connection, metadata: &[u8]) -> Result<()> {
    let stored: Option<Vec<u8>> = db
        .query_row("SELECT payload FROM work_policy WHERE id=1", [], |r| {
            r.get(0)
        })
        .optional()?;
    if let Some(stored) = stored {
        ensure!(
            stored == metadata,
            "work policy changed; no implicit trust reset"
        );
    } else {
        db.execute("INSERT INTO work_policy VALUES(1,?1)", [metadata])?;
    }
    Ok(())
}
fn validate_policy(p: &WorkPolicy) -> Result<()> {
    ensure!(
        [
            &p.application_genesis,
            &p.provider,
            &p.policy,
            &p.suite,
            &p.model,
            &p.runtime
        ]
        .iter()
        .all(|v| v.len() == 32),
        "work policy root length"
    );
    let key = ed25519_dalek::VerifyingKey::from_bytes(p.provider.as_slice().try_into()?)?;
    ensure!(!key.is_weak(), "weak provider identity");
    ensure!(
        (1..=30).contains(&p.maximum_header_age_seconds)
            && (2..=100).contains(&p.minimum_claim_lead_blocks),
        "work freshness/deadline bounds"
    );
    Ok(())
}
fn eligible(
    h: &HoldState,
    p: &WorkPolicy,
    o: &WorkOffer,
    j: &ReferenceJob,
    height: u64,
) -> Result<u64> {
    eligible_phase(h, p, o, j, height, false)
}
fn eligible_phase(
    h: &HoldState,
    p: &WorkPolicy,
    o: &WorkOffer,
    j: &ReferenceJob,
    height: u64,
    started: bool,
) -> Result<u64> {
    ensure!(
        (started || !h.cancelled) && !h.closed && h.payer == o.payer && h.payer != p.provider,
        "hold inactive or wrong payer"
    );
    let terms = h.terms.as_ref().context("hold terms missing")?;
    ensure!(
        terms.intent == o.intent && terms.lines.len() == 1 && h.lines.len() == 1,
        "only one-line whole-job holds supported"
    );
    ensure!(
        height
            .checked_add(p.minimum_claim_lead_blocks)
            .context("deadline overflow")?
            <= terms.claim_deadline
            && terms.claim_deadline < terms.expiry,
        "insufficient claim deadline"
    );
    let state = &h.lines[0];
    let line = state.terms.as_ref().context("line terms missing")?;
    ensure!(
        line == &terms.lines[0]
            && state.settled_units == 0
            && state.pending.is_none()
            && state.rejected_attestations.is_empty()
            && state.started.is_some() == started,
        "line used, pending, rejected or wrong start phase"
    );
    ensure!(
        line.work_id == o.work_id
            && line.payee == p.provider
            && line.policy == p.policy
            && line.job_commitment == j.commitment()
            && j.descriptor.model == p.model
            && j.descriptor.runtime == p.runtime
            && j.descriptor.suite == p.suite,
        "work identity or runtime mismatch"
    );
    ensure!(
        line.maximum_units == u64::from(j.maximum_output_tokens())
            && line.price_numerator == o.price_numerator
            && line.price_denominator == o.price_denominator
            && o.price_numerator > 0
            && o.price_denominator > 0,
        "quote mismatch"
    );
    let charge = u64::try_from(
        u128::from(line.maximum_units) * u128::from(o.price_numerator)
            / u128::from(o.price_denominator),
    )
    .context("charge overflow")?;
    ensure!(
        charge > 0 && charge == terms.maximum_debit && h.remaining == charge,
        "hold budget mismatch"
    );
    Ok(charge)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dainet_settlement::wire::{Line, LineState, OpenHold, PendingClaim};
    fn fixture() -> (WorkPolicy, WorkOffer, ReferenceJob, HoldState) {
        let provider = ed25519_dalek::SigningKey::from_bytes(&[42; 32])
            .verifying_key()
            .to_bytes();
        let p = WorkPolicy {
            application_genesis: vec![1; 32],
            provider: provider.to_vec(),
            policy: vec![2; 32],
            suite: vec![3; 32],
            model: vec![4; 32],
            runtime: vec![5; 32],
            maximum_header_age_seconds: 5,
            minimum_claim_lead_blocks: 3,
        };
        let o = WorkOffer {
            intent: [6; 32],
            work_id: [7; 32],
            payer: [8; 32],
            price_numerator: 3,
            price_denominator: 2,
        };
        let j = ReferenceJob::new(&p, "A private prompt".into(), 5).unwrap();
        let line = Line {
            work_id: o.work_id.to_vec(),
            payee: p.provider.clone(),
            policy: p.policy.clone(),
            job_commitment: j.commitment().to_vec(),
            maximum_units: 5,
            price_numerator: 3,
            price_denominator: 2,
        };
        let h = HoldState {
            terms: Some(OpenHold {
                intent: o.intent.to_vec(),
                lines: vec![line.clone()],
                maximum_debit: 7,
                claim_deadline: 20,
                expiry: 30,
            }),
            payer: o.payer.to_vec(),
            remaining: 7,
            lines: vec![LineState {
                terms: Some(line),
                settled_units: 0,
                pending: None,
                rejected_attestations: vec![],
                started: None,
            }],
            cancelled: false,
            closed: false,
        };
        (p, o, j, h)
    }
    #[test]
    fn used_expired_wrong_job_provider_quote_and_budget_fail_closed() {
        let (p, o, j, h) = fixture();
        assert_eq!(eligible(&h, &p, &o, &j, 17).unwrap(), 7);
        assert!(eligible(&h, &p, &o, &j, 18).is_err());
        assert!(eligible(&h, &p, &o, &j, u64::MAX).is_err());
        let mutations: Vec<fn(&mut HoldState)> = vec![
            |h| h.cancelled = true,
            |h| h.closed = true,
            |h| h.payer[0] ^= 1,
            |h| h.remaining -= 1,
            |h| h.lines[0].settled_units = 1,
            |h| h.lines[0].pending = Some(PendingClaim::default()),
            |h| h.lines[0].rejected_attestations.push(vec![1; 32]),
            |h| h.terms.as_mut().unwrap().maximum_debit += 1,
            |h| h.lines[0].terms.as_mut().unwrap().payee[0] ^= 1,
            |h| h.lines[0].terms.as_mut().unwrap().job_commitment[0] ^= 1,
            |h| h.terms.as_mut().unwrap().lines.push(Line::default()),
        ];
        for mutate in mutations {
            let mut bad = h.clone();
            mutate(&mut bad);
            assert!(eligible(&bad, &p, &o, &j, 2).is_err());
        }
        let other = ReferenceJob::new(&p, "Other prompt".into(), 5).unwrap();
        assert!(eligible(&h, &p, &o, &other, 2).is_err());
        let other = ReferenceJob::new(&p, j.prompt().into(), 6).unwrap();
        assert!(eligible(&h, &p, &o, &other, 2).is_err());
        let mut badp = p.clone();
        badp.runtime[0] ^= 1;
        assert!(eligible(&h, &badp, &o, &j, 2).is_err());
        let mut bado = o;
        bado.price_denominator = 0;
        assert!(eligible(&h, &p, &bado, &j, 2).is_err());
        assert!(ReferenceJob::new(&p, "x".repeat(4097), 5).is_err());
        assert!(ReferenceJob::new(&p, "x".into(), 33).is_err());
    }
}
