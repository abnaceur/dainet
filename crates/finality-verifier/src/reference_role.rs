//! Finality-aware signing for funded reviewer and adjudicator starts.
//!
//! A role start is signed only from a fresh authenticated rules-v3 snapshot and
//! an inclusion proof for the signer's current account sequence. The exact bytes
//! are durably reserved before they escape, making restart/retransmission
//! idempotent and preventing another control from reusing the same sequence.
use crate::{
    journal::{fresh, guard, observe_work_time, DurableVerifier},
    reference::{ReferenceProofs, ReferenceQuery},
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
use tendermint::Time;

pub struct GovernedRoleStartProofs<'a> {
    pub reference: ReferenceProofs<'a>,
    pub role_account: &'a [u8],
}

pub struct SignedGovernedRoleStart {
    bytes: Vec<u8>,
    sequence: u64,
    nonce: [u8; 32],
}
impl SignedGovernedRoleStart {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
    pub fn nonce(&self) -> &[u8; 32] {
        &self.nonce
    }
}

fn decoded_start(bytes: &[u8]) -> Result<Control> {
    let tx = ApplicationTransaction::decode(bytes)?;
    ensure!(
        tx.kind == 2 && tx.encode_to_vec() == bytes,
        "invalid cached role start"
    );
    let op = Operation::decode(tx.payload.as_slice())?;
    let operation::Action::Control(signed) = op.action.context("cached role start action")? else {
        anyhow::bail!("cached role start is not control");
    };
    let command = signed.command.context("cached role start command")?;
    ensure!(command.action == 1, "cached role start action mismatch");
    Ok(command)
}

enum ProviderJob<'a> {
    Transfer(&'a dainet_settlement::service_work::TransferJob),
    Custody(&'a dainet_settlement::custody_work::CustodyJob),
    Validation(&'a dainet_settlement::validation_work::ValidationJob),
    Pipeline(&'a dainet_settlement::pipeline_work::StageJob),
}
impl ProviderJob<'_> {
    fn units(&self) -> Result<u64> {
        match self {
            Self::Transfer(job) => job.units(),
            Self::Custody(job) => job.units(),
            Self::Validation(job) => job.units(),
            Self::Pipeline(job) => {
                job.validate()?;
                Ok(1)
            }
        }
    }
    fn validate(
        &self,
        assignment: &dainet_settlement::reference_funding::Assignment,
        reservation: &dainet_settlement::reference_funding::Reservation,
    ) -> Result<()> {
        match self {
            Self::Transfer(job) => job.validate_funding(assignment, reservation),
            Self::Custody(job) => job.validate_funding(assignment, reservation),
            Self::Validation(job) => job.validate_funding(assignment, reservation),
            Self::Pipeline(job) => job.validate_funding(assignment, reservation),
        }
    }
}

impl DurableVerifier {
    /// Exact typed provider start only; this grants no runtime or payment right.
    pub fn sign_governed_validation_start(
        &mut self,
        job: &dainet_settlement::validation_work::ValidationJob,
        signer: &Identity,
        query: &ReferenceQuery,
        proofs: GovernedRoleStartProofs<'_>,
        now: Time,
    ) -> Result<SignedGovernedRoleStart> {
        let work_id = dainet_settlement::reference_funding::scoped_work_id(
            &query.intent,
            1,
            &signer.public_key(),
        )?
        .as_slice()
        .try_into()?;
        self.sign_funded_role_start(
            8,
            1,
            work_id,
            signer,
            query,
            proofs,
            now,
            Some(ProviderJob::Validation(job)),
        )
    }
    /// Exact typed provider start only; this grants no runtime or payment right.
    pub fn sign_governed_pipeline_start(
        &mut self,
        job: &dainet_settlement::pipeline_work::StageJob,
        signer: &Identity,
        query: &ReferenceQuery,
        proofs: GovernedRoleStartProofs<'_>,
        now: Time,
    ) -> Result<SignedGovernedRoleStart> {
        let work_id = dainet_settlement::reference_funding::scoped_work_id(
            &query.intent,
            1,
            &signer.public_key(),
        )?
        .as_slice()
        .try_into()?;
        self.sign_funded_role_start(
            8,
            1,
            work_id,
            signer,
            query,
            proofs,
            now,
            Some(ProviderJob::Pipeline(job)),
        )
    }
    pub fn sign_governed_reference_role_start(
        &mut self,
        role: u32,
        work_id: [u8; 32],
        signer: &Identity,
        query: &ReferenceQuery,
        proofs: GovernedRoleStartProofs<'_>,
        now: Time,
    ) -> Result<SignedGovernedRoleStart> {
        self.sign_governed_reference_role_start_for_rules(
            3, role, work_id, signer, query, proofs, now,
        )
    }
    // Keep rule selection explicit beside the existing signed role context.
    #[allow(clippy::too_many_arguments)]
    pub fn sign_governed_reference_role_start_for_rules(
        &mut self,
        rules: u32,
        role: u32,
        work_id: [u8; 32],
        signer: &Identity,
        query: &ReferenceQuery,
        proofs: GovernedRoleStartProofs<'_>,
        now: Time,
    ) -> Result<SignedGovernedRoleStart> {
        ensure!(
            matches!(role, 2 | 3),
            "funded role must be reviewer or adjudicator"
        );
        self.sign_funded_role_start(rules, role, work_id, signer, query, proofs, now, None)
    }

    /// A distinct typed provider path; the legacy reviewer/adjudicator API still
    /// rejects role 1. Signing a start is not permission to send content.
    pub fn sign_governed_transfer_start(
        &mut self,
        job: &dainet_settlement::service_work::TransferJob,
        signer: &Identity,
        query: &ReferenceQuery,
        proofs: GovernedRoleStartProofs<'_>,
        now: Time,
    ) -> Result<SignedGovernedRoleStart> {
        self.sign_governed_transfer_start_for_rules(7, job, signer, query, proofs, now)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn sign_governed_transfer_start_for_rules(
        &mut self,
        rules: u32,
        job: &dainet_settlement::service_work::TransferJob,
        signer: &Identity,
        query: &ReferenceQuery,
        proofs: GovernedRoleStartProofs<'_>,
        now: Time,
    ) -> Result<SignedGovernedRoleStart> {
        ensure!(matches!(rules, 7 | 8), "unsupported transfer start rules");
        let work_id = dainet_settlement::reference_funding::scoped_work_id(
            &query.intent,
            1,
            &signer.public_key(),
        )?
        .as_slice()
        .try_into()?;
        self.sign_funded_role_start(
            rules,
            1,
            work_id,
            signer,
            query,
            proofs,
            now,
            Some(ProviderJob::Transfer(job)),
        )
    }

    /// Signs an exact funded custody start, never a lease-completion claim.
    pub fn sign_governed_custody_start(
        &mut self,
        job: &dainet_settlement::custody_work::CustodyJob,
        signer: &Identity,
        query: &ReferenceQuery,
        proofs: GovernedRoleStartProofs<'_>,
        now: Time,
    ) -> Result<SignedGovernedRoleStart> {
        self.sign_governed_custody_start_for_rules(7, job, signer, query, proofs, now)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn sign_governed_custody_start_for_rules(
        &mut self,
        rules: u32,
        job: &dainet_settlement::custody_work::CustodyJob,
        signer: &Identity,
        query: &ReferenceQuery,
        proofs: GovernedRoleStartProofs<'_>,
        now: Time,
    ) -> Result<SignedGovernedRoleStart> {
        ensure!(matches!(rules, 7 | 8), "unsupported custody start rules");
        let work_id = dainet_settlement::reference_funding::scoped_work_id(
            &query.intent,
            1,
            &signer.public_key(),
        )?
        .as_slice()
        .try_into()?;
        self.sign_funded_role_start(
            rules,
            1,
            work_id,
            signer,
            query,
            proofs,
            now,
            Some(ProviderJob::Custody(job)),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn sign_funded_role_start(
        &mut self,
        rules: u32,
        role: u32,
        work_id: [u8; 32],
        signer: &Identity,
        query: &ReferenceQuery,
        proofs: GovernedRoleStartProofs<'_>,
        now: Time,
        provider_job: Option<ProviderJob<'_>>,
    ) -> Result<SignedGovernedRoleStart> {
        ensure!(matches!(rules, 3..=8), "unsupported funded rules");
        ensure!(
            (role == 1 && provider_job.is_some() && rules >= 7)
                || (matches!(role, 2 | 3) && provider_job.is_none()),
            "funded start class"
        );
        fresh(&self.verifier, now)?;
        let snapshot = self.reference_snapshot_for_rules(rules, query, proofs.reference, now)?;
        let root = snapshot.finalized();
        let reservation = snapshot.reservation();
        let assignment = snapshot.assignment();
        let funding = reservation
            .funding
            .as_ref()
            .context("missing governed role funding")?;
        let key = signer.public_key();
        ensure!(
            funding.version == if rules >= 7 { 3 } else { 2 }
                && funding.intent == query.intent
                && funding.payer == query.payer
                && funding.assignment == assignment.id()?
                && key.as_slice() != funding.payer
                && (if role == 1 {
                    key.as_slice() == funding.provider
                } else {
                    key.as_slice() != funding.provider
                })
                && reservation.remaining > 0
                && reservation.result_conflict.is_empty(),
            "governed role scope mismatch"
        );
        if let Some(job) = &provider_job {
            job.validate(assignment, reservation)?;
        }
        let committee = if role == 2 {
            &assignment.reviewers
        } else {
            &assignment.adjudicators
        };
        ensure!(
            role == 1 || committee.contains(&key.to_vec()),
            "signer is not assigned to funded role"
        );
        let line = funding
            .lines
            .iter()
            .find(|entry| {
                entry.role == role
                    && entry
                        .terms
                        .as_ref()
                        .is_some_and(|terms| terms.payee == key && terms.work_id == work_id)
            })
            .and_then(|entry| entry.terms.as_ref())
            .context("missing funded role line")?;
        ensure!(
            line.maximum_units
                == provider_job
                    .as_ref()
                    .map(ProviderJob::units)
                    .transpose()?
                    .unwrap_or(1)
                && line.job_commitment == funding.job
                && line.policy == assignment.policy
                && !reservation
                    .starts
                    .iter()
                    .any(|start| start.work_id == work_id),
            "invalid or already-started funded role"
        );
        let submission_height = root
            .state_height
            .checked_add(1)
            .context("role submission height overflow")?;
        match role {
            1 => ensure!(
                !reservation.cancelled
                    && reservation.result.is_empty()
                    && submission_height < funding.provider_deadline,
                "service provider cannot start in finalized state"
            ),
            2 => ensure!(
                !reservation.result.is_empty()
                    && reservation.review.is_none()
                    && reservation.challenge.is_empty()
                    && submission_height < funding.review_deadline,
                "review role cannot start in finalized state"
            ),
            3 => ensure!(
                !reservation.challenge.is_empty()
                    && reservation.adjudication.is_none()
                    && reservation.adjudication_conflict.is_empty()
                    && submission_height < funding.final_deadline,
                "adjudication role cannot start in finalized state"
            ),
            _ => unreachable!("role validated"),
        }
        let account = proof::verify_account_for_rules(
            proofs.role_account,
            &query.application_genesis,
            root.state_height,
            &root.root,
            &key,
            rules,
        )?;
        let sequence = account
            .sequence
            .checked_add(1)
            .context("role control sequence exhausted")?;

        let db = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&db, &self.verifier, self.bytes)?;
        observe_work_time(&db, now)?;
        crate::reference_cancel::exclusive_sequence(&db, &key, sequence, 2)?;
        let existing: Option<Vec<u8>> = db
            .query_row(
                "SELECT payload FROM signed_starts WHERE provider=?1 AND sequence=?2",
                params![key.as_slice(), sequence],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(bytes) = existing {
            let command = decoded_start(&bytes)?;
            ensure!(
                command.issuer == key
                    && command.intent == funding.intent
                    && command.work_id == work_id
                    && command.sequence == sequence
                    && command.nonce.len() == 32,
                "participant sequence already reserved for another start"
            );
            let nonce: [u8; 32] = command.nonce.as_slice().try_into()?;
            db.commit()?;
            return Ok(SignedGovernedRoleStart {
                bytes,
                sequence,
                nonce,
            });
        }
        let result_reserved: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM signed_results WHERE provider=?1 AND sequence=?2)",
            params![key.as_slice(), sequence],
            |row| row.get(0),
        )?;
        ensure!(
            !result_reserved,
            "participant sequence already reserved for a result"
        );
        let work_reserved: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM signed_starts WHERE work_id=?1)",
            [work_id.as_slice()],
            |row| row.get(0),
        )?;
        ensure!(!work_reserved, "funded work already has a signed start");
        let mut nonce = [0_u8; 32];
        rand::rngs::OsRng
            .try_fill_bytes(&mut nonce)
            .map_err(|_| anyhow::anyhow!("OS entropy unavailable"))?;
        ensure!(
            nonce.iter().any(|value| *value != 0),
            "invalid random nonce"
        );
        let command = Control {
            genesis: funding.reservation_genesis.clone(),
            issuer: key.to_vec(),
            sequence,
            intent: funding.intent.clone(),
            action: 1,
            work_id: work_id.to_vec(),
            nonce: nonce.to_vec(),
            result: Vec::new(),
        };
        let signed = SignedControl {
            command: Some(command),
            signature: signer
                .sign(&control_signing_bytes(&Control {
                    genesis: funding.reservation_genesis.clone(),
                    issuer: key.to_vec(),
                    sequence,
                    intent: funding.intent.clone(),
                    action: 1,
                    work_id: work_id.to_vec(),
                    nonce: nonce.to_vec(),
                    result: Vec::new(),
                }))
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
        ensure!(
            bytes.len() <= 4096,
            "signed governed role start exceeds bound"
        );
        let count: u64 =
            db.query_row("SELECT COUNT(*) FROM signed_starts", [], |row| row.get(0))?;
        ensure!(count < 4096, "signed start history full; preserve records");
        db.execute(
            "INSERT INTO signed_starts VALUES(?1,?2,?3,?4)",
            params![key.as_slice(), sequence, work_id.as_slice(), &bytes],
        )?;
        db.commit()?;
        Ok(SignedGovernedRoleStart {
            bytes,
            sequence,
            nonce,
        })
    }
}
