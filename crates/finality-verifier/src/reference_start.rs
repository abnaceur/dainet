//! One-shot runtime admission for governed reference rules v3. Finalized proofs
//! authorize preparation/signing only when they bind the exact funded provider
//! line. A runtime grant is returned only after a successor finalized state
//! contains the exact prepared nonce and a durable local tombstone is written.
use crate::{
    journal::{fresh, guard, observe_work_time, DurableVerifier},
    reference::{ReferenceProofs, ReferenceQuery},
    work::{ReferenceJob, WorkOffer, WorkPolicy},
    Checkpoint,
};
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use dainet_public_application::{reference::proof, Transaction as ApplicationTransaction};
use dainet_settlement::reference_funding::{
    control_signing_bytes, operation, Control, Operation, SignedControl,
};
use prost::Message;
use rand::RngCore;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use std::time::Duration;
use tendermint::{Hash, Time};

pub struct GovernedStartProofs<'a> {
    pub reference: ReferenceProofs<'a>,
    pub provider_account: &'a [u8],
}

pub struct GovernedStartTicket {
    rules: u32,
    policy: WorkPolicy,
    offer: WorkOffer,
    job: Option<ReferenceJob>,
    command: Control,
    checkpoint: Checkpoint,
    prepared_at: Time,
}
impl GovernedStartTicket {
    pub fn command(&self) -> &Control {
        &self.command
    }
}

pub struct SignedGovernedStart {
    bytes: Vec<u8>,
    sequence: u64,
}
impl SignedGovernedStart {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
}

/// Non-cloneable, non-deserializable one-use capability for the local runtime.
/// It is neither a payment certificate nor proof that useful work completed.
pub struct GovernedAdmittedWork {
    rules: u32,
    job: ReferenceJob,
    maximum_charge: u64,
    state_height: u64,
    policy: WorkPolicy,
    offer: WorkOffer,
    admitted_at: Time,
    valid_before: Time,
    provider_deadline: u64,
    application_root: [u8; 32],
    proof_header_hash: Hash,
    monotonic_expiry: std::time::Instant,
    start_nonce: [u8; 32],
}
impl GovernedAdmittedWork {
    pub(crate) fn rules(&self) -> u32 {
        self.rules
    }
    pub fn ensure_fresh(&self, now: Time) -> Result<()> {
        ensure!(
            now >= self.admitted_at
                && now < self.valid_before
                && std::time::Instant::now() < self.monotonic_expiry,
            "governed execution grant expired or clock moved backwards"
        );
        Ok(())
    }
    pub fn policy(&self) -> &WorkPolicy {
        &self.policy
    }
    pub fn offer(&self) -> &WorkOffer {
        &self.offer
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
    pub fn provider_deadline(&self) -> u64 {
        self.provider_deadline
    }
    pub fn application_root(&self) -> &[u8; 32] {
        &self.application_root
    }
    pub fn proof_header_hash(&self) -> Hash {
        self.proof_header_hash
    }
    pub fn start_nonce(&self) -> &[u8; 32] {
        &self.start_nonce
    }
}

fn maximum_charge(maximum_units: u64, numerator: u64, denominator: u64) -> Result<u64> {
    ensure!(
        maximum_units > 0 && numerator > 0 && denominator > 0,
        "invalid price"
    );
    let product = u128::from(maximum_units)
        .checked_mul(u128::from(numerator))
        .context("price overflow")?;
    let rounded = product
        .checked_add(u128::from(denominator - 1))
        .context("price overflow")?
        / u128::from(denominator);
    rounded.try_into().context("price exceeds u64")
}

fn validate_context(
    snapshot: &crate::reference::ReferenceSnapshot,
    policy: &WorkPolicy,
    offer: &WorkOffer,
    job: &ReferenceJob,
    require_start: Option<&Control>,
) -> Result<(
    dainet_settlement::reference_funding::Funding,
    dainet_settlement::wire::Line,
    u64,
)> {
    job.ensure_policy(policy)?;
    let assignment = snapshot.assignment();
    let reservation = snapshot.reservation();
    let funding = reservation
        .funding
        .as_ref()
        .context("missing governed funding")?;
    ensure!(
        matches!(funding.version, 2 | 3)
            && policy.application_genesis == assignment.genesis
            && policy.policy == assignment.policy
            && policy.model == assignment.model
            && policy.runtime == assignment.runtime
            && policy.suite == assignment.suite
            && policy.provider == funding.provider
            && offer.intent[..] == funding.intent
            && offer.payer[..] == funding.payer
            && job.commitment().as_slice() == funding.job,
        "governed execution context mismatch"
    );
    ensure!(
        !reservation.cancelled
            && reservation.remaining > 0
            && reservation.result.is_empty()
            && reservation.result_conflict.is_empty(),
        "governed reservation cannot execute"
    );
    let line = funding
        .lines
        .iter()
        .find(|entry| entry.role == 1)
        .and_then(|entry| entry.terms.as_ref())
        .context("missing funded provider line")?;
    ensure!(
        line.payee == funding.provider
            && offer.work_id[..] == line.work_id
            && line.price_numerator == offer.price_numerator
            && line.price_denominator == offer.price_denominator
            && line.policy == assignment.policy
            && line.job_commitment == funding.job,
        "funded provider offer mismatch"
    );
    match require_start {
        None => ensure!(
            !reservation
                .starts
                .iter()
                .any(|start| start.work_id == line.work_id),
            "provider work already started"
        ),
        Some(command) => ensure!(
            command.genesis == funding.reservation_genesis
                && command.issuer == funding.provider
                && command.intent == funding.intent
                && command.action == 1
                && command.work_id == line.work_id
                && command.result.is_empty()
                && reservation.starts.iter().any(|start| {
                    start.work_id == command.work_id && start.nonce == command.nonce
                }),
            "finalized state lacks exact prepared provider start"
        ),
    }
    let charge = maximum_charge(
        line.maximum_units,
        line.price_numerator,
        line.price_denominator,
    )?;
    ensure!(
        charge <= reservation.remaining,
        "provider cap exceeds reservation"
    );
    Ok((funding.clone(), line.clone(), charge))
}

impl DurableVerifier {
    /// Prepare exactly one governed provider start from finalized rules-v3 state.
    /// This writes a durable random nonce before any signature is produced.
    pub fn prepare_governed_reference_start(
        &mut self,
        policy: &WorkPolicy,
        offer: &WorkOffer,
        job: ReferenceJob,
        query: &ReferenceQuery,
        proofs: GovernedStartProofs<'_>,
        now: Time,
    ) -> Result<GovernedStartTicket> {
        self.prepare_governed_reference_start_for_rules(3, policy, offer, job, query, proofs, now)
    }
    // Rule selection is local and remains attached to the one-use capability.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_governed_reference_start_for_rules(
        &mut self,
        rules: u32,
        policy: &WorkPolicy,
        offer: &WorkOffer,
        job: ReferenceJob,
        query: &ReferenceQuery,
        proofs: GovernedStartProofs<'_>,
        now: Time,
    ) -> Result<GovernedStartTicket> {
        ensure!(matches!(rules, 3..=8), "unsupported funded rules");
        fresh(&self.verifier, now)?;
        let snapshot = self.reference_snapshot_for_rules(rules, query, proofs.reference, now)?;
        let root = snapshot.finalized();
        let (funding, line, _) = validate_context(&snapshot, policy, offer, &job, None)?;
        ensure!(
            root.state_height < funding.provider_deadline,
            "provider start deadline"
        );
        let provider: [u8; 32] = policy.provider.as_slice().try_into()?;
        let provider_account = proof::verify_account_for_rules(
            proofs.provider_account,
            &query.application_genesis,
            root.state_height,
            &root.root,
            &provider,
            rules,
        )?;
        let sequence = provider_account
            .sequence
            .checked_add(1)
            .context("provider sequence exhausted")?;
        let mut nonce = [0_u8; 32];
        rand::rngs::OsRng
            .try_fill_bytes(&mut nonce)
            .map_err(|_| anyhow::anyhow!("OS entropy unavailable"))?;
        ensure!(
            nonce.iter().any(|value| *value != 0),
            "invalid random nonce"
        );
        let command = Control {
            genesis: funding.reservation_genesis,
            issuer: policy.provider.clone(),
            sequence,
            intent: funding.intent,
            action: 1,
            work_id: line.work_id,
            nonce: nonce.to_vec(),
            result: vec![],
        };
        let request = command.encode_to_vec();
        ensure!(request.len() <= 2048, "governed start request too large");
        let checkpoint = self.checkpoint();
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        let used: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM work_starts WHERE work_id=?1)",
            [&offer.work_id],
            |row| row.get(0),
        )?;
        ensure!(!used, "work already executed locally");
        let count: u64 = tx.query_row("SELECT COUNT(*) FROM start_preparations", [], |row| {
            row.get(0)
        })?;
        ensure!(count < 4096, "preparation history full; preserve records");
        tx.execute(
            "INSERT INTO start_preparations VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                &offer.work_id,
                &offer.intent,
                &job.commitment(),
                &request,
                checkpoint.height,
                checkpoint.block_hash.as_bytes(),
                now.to_string()
            ],
        )
        .context("work already prepared or journal unavailable")?;
        tx.commit()?;
        Ok(GovernedStartTicket {
            rules,
            policy: policy.clone(),
            offer: offer.clone(),
            job: Some(job),
            command,
            checkpoint,
            prepared_at: now,
        })
    }

    /// Sign only the exact durable prepared command. The provider sequence is
    /// already bound to the finalized provider account proof used at preparation.
    pub fn sign_governed_reference_start(
        &mut self,
        ticket: &GovernedStartTicket,
        signer: &Identity,
        now: Time,
    ) -> Result<SignedGovernedStart> {
        ensure!(
            ticket.job.is_some() && signer.public_key().as_slice() == ticket.policy.provider,
            "wrong or consumed governed start ticket"
        );
        fresh(&self.verifier, now)?;
        let checkpoint = self.checkpoint();
        ensure!(
            checkpoint.chain_id == ticket.checkpoint.chain_id
                && checkpoint.height >= ticket.checkpoint.height
                && now >= ticket.prepared_at,
            "governed signing history changed"
        );
        let signed = SignedControl {
            command: Some(ticket.command.clone()),
            signature: signer
                .sign(&control_signing_bytes(&ticket.command))
                .to_vec(),
        };
        let bytes = ApplicationTransaction {
            kind: 2,
            payload: Operation {
                action: Some(operation::Action::Control(signed)),
            }
            .encode_to_vec(),
        }
        .encode_to_vec();
        ensure!(bytes.len() <= 4096, "signed governed start exceeds bound");
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        let recorded: (Vec<u8>, Vec<u8>, Vec<u8>, u64, Vec<u8>, String) = tx
            .query_row(
                "SELECT intent,job,request,height,header_hash,prepared_at FROM start_preparations WHERE work_id=?1",
                [&ticket.offer.work_id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                },
            )
            .context("governed start not prepared in this journal")?;
        ensure!(
            recorded.0 == ticket.offer.intent
                && recorded.1 == ticket.job.as_ref().context("consumed ticket")?.commitment()
                && recorded.2 == ticket.command.encode_to_vec()
                && recorded.3 == ticket.checkpoint.height
                && recorded.4 == ticket.checkpoint.block_hash.as_bytes()
                && recorded.5 == ticket.prepared_at.to_string(),
            "prepared governed signing context differs"
        );
        crate::reference_cancel::exclusive_sequence(
            &tx,
            &ticket.policy.provider,
            ticket.command.sequence,
            2,
        )?;
        let old: Option<Vec<u8>> = tx
            .query_row(
                "SELECT payload FROM signed_starts WHERE provider=?1 AND sequence=?2",
                params![&ticket.policy.provider, ticket.command.sequence],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(old) = old {
            ensure!(old == bytes, "provider sequence already reserved");
        } else {
            let count: u64 =
                tx.query_row("SELECT COUNT(*) FROM signed_starts", [], |row| row.get(0))?;
            ensure!(count < 4096, "signed start history full; preserve records");
            tx.execute(
                "INSERT INTO signed_starts VALUES(?1,?2,?3,?4)",
                params![
                    &ticket.policy.provider,
                    ticket.command.sequence,
                    &ticket.offer.work_id,
                    &bytes
                ],
            )?;
        }
        tx.commit()?;
        Ok(SignedGovernedStart {
            bytes,
            sequence: ticket.command.sequence,
        })
    }

    /// Consume the ticket only after a fresh successor proves the exact prepared
    /// start. The durable work tombstone is committed before the grant escapes.
    pub fn admit_governed_reference_start(
        &mut self,
        ticket: &mut GovernedStartTicket,
        query: &ReferenceQuery,
        proofs: GovernedStartProofs<'_>,
        now: Time,
    ) -> Result<GovernedAdmittedWork> {
        let rules = ticket.rules;
        let job = ticket
            .job
            .as_ref()
            .context("governed ticket already consumed")?;
        fresh(&self.verifier, now)?;
        let checkpoint = self.checkpoint();
        ensure!(
            checkpoint.chain_id == ticket.checkpoint.chain_id
                && checkpoint.height > ticket.checkpoint.height
                && now >= ticket.prepared_at,
            "governed start requires finalized successor"
        );
        let snapshot = self.reference_snapshot_for_rules(rules, query, proofs.reference, now)?;
        let root = snapshot.finalized();
        let (funding, _, charge) = validate_context(
            &snapshot,
            &ticket.policy,
            &ticket.offer,
            job,
            Some(&ticket.command),
        )?;
        ensure!(
            root.state_height <= funding.provider_deadline,
            "finalized provider start after deadline"
        );
        let provider: [u8; 32] = ticket.policy.provider.as_slice().try_into()?;
        let provider_account = proof::verify_account_for_rules(
            proofs.provider_account,
            &query.application_genesis,
            root.state_height,
            &root.root,
            &provider,
            rules,
        )?;
        ensure!(
            provider_account.sequence == ticket.command.sequence,
            "provider sequence advanced beyond prepared start"
        );
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        let recorded: (Vec<u8>, Vec<u8>, Vec<u8>, u64, Vec<u8>, String) = tx
            .query_row(
                "SELECT intent,job,request,height,header_hash,prepared_at FROM start_preparations WHERE work_id=?1",
                [&ticket.offer.work_id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                },
            )
            .context("governed start preparation missing")?;
        ensure!(
            recorded.0 == ticket.offer.intent
                && recorded.1 == job.commitment()
                && recorded.2 == ticket.command.encode_to_vec()
                && recorded.3 == ticket.checkpoint.height
                && recorded.4 == ticket.checkpoint.block_hash.as_bytes()
                && recorded.5 == ticket.prepared_at.to_string(),
            "governed preparation changed"
        );
        let signed: Option<(Vec<u8>, Vec<u8>)> = tx
            .query_row(
                "SELECT work_id,payload FROM signed_starts WHERE provider=?1 AND sequence=?2",
                params![&ticket.policy.provider, ticket.command.sequence],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        ensure!(
            signed.is_some_and(|(work_id, payload)| {
                work_id == ticket.offer.work_id && !payload.is_empty()
            }),
            "governed start was not durably signed"
        );
        let count: u64 = tx.query_row("SELECT COUNT(*) FROM work_starts", [], |row| row.get(0))?;
        ensure!(count < 4096, "work history capacity; preserve tombstones");
        tx.execute(
            "INSERT INTO work_starts VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                &ticket.offer.work_id,
                &ticket.offer.intent,
                &job.commitment(),
                root.state_height,
                checkpoint.block_hash.as_bytes(),
                now.to_string()
            ],
        )
        .context("work already started or journal unavailable")?;
        tx.commit()?;
        let header_time = self.verifier.head.time();
        let seconds = ticket.policy.maximum_header_age_seconds;
        let start_nonce: [u8; 32] = ticket.command.nonce.as_slice().try_into()?;
        Ok(GovernedAdmittedWork {
            rules: ticket.rules,
            job: ticket.job.take().context("consumed governed ticket")?,
            maximum_charge: charge,
            state_height: root.state_height,
            policy: ticket.policy.clone(),
            offer: ticket.offer.clone(),
            admitted_at: now,
            valid_before: (header_time + Duration::from_secs(seconds))?,
            provider_deadline: funding.provider_deadline,
            application_root: root.root,
            proof_header_hash: checkpoint.block_hash,
            monotonic_expiry: std::time::Instant::now() + Duration::from_secs(seconds),
            start_nonce,
        })
    }
}
