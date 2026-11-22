//! Typed service evidence. Validation here is read-only: it supplies neither
//! finality, execution permission, model admission nor a payment certificate.
//! Existing reference inference does not accept these job commitments.
use crate::{
    canonical, commitment, public,
    reference_funding::{Assignment, Reservation, ValidatedFunding},
};
use anyhow::{ensure, Context, Result};
use ed25519_dalek::Signature;
use prost::Message;

pub const MAX_TRANSFER_JOB: usize = 8192;
pub const MAX_TRANSFER_CHUNKS: usize = 64;
pub const MAX_TRANSFER_CHUNK_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_TRANSFER_BYTES: u64 = MAX_TRANSFER_CHUNK_BYTES * MAX_TRANSFER_CHUNKS as u64;
pub const MAX_TRANSFER_RECEIPT: usize = 1024;
pub const MAX_TRANSFER_EVIDENCE: usize = MAX_TRANSFER_JOB + MAX_TRANSFER_RECEIPT + 32;
const RECEIPT_DOMAIN: &[u8] = b"dainet/funded-transfer-receipt/v1\0";

/// These are distinct from all executable inference runtime/suite identities.
/// Their publication/admission is a separate governed operation, not implied by
/// the presence of this code or by an inference assignment.
pub fn transfer_runtime() -> [u8; 32] {
    blake3::derive_key(
        "dainet/funded-transfer-runtime/v1",
        b"ordered-content-addressed-chunks",
    )
}
pub fn transfer_suite() -> [u8; 32] {
    blake3::derive_key(
        "dainet/funded-transfer-suite/v1",
        b"exact-length-blake3-recipient-acknowledgment",
    )
}

#[derive(Clone, PartialEq, Message)]
pub struct TransferChunk {
    /// Raw digest in the existing dainet/chunk/v1 content-ID domain.
    #[prost(bytes = "vec", tag = "1")]
    pub digest: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub bytes: u64,
}

#[derive(Clone, PartialEq, Message)]
pub struct TransferJob {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub reservation_genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub assignment: Vec<u8>,
    /// Exact admitted manifest identity, not a mutable artifact location.
    #[prost(bytes = "vec", tag = "5")]
    pub model: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub payer: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub provider: Vec<u8>,
    /// Initially only delivery to the funding payer is supported.
    #[prost(bytes = "vec", tag = "8")]
    pub recipient: Vec<u8>,
    #[prost(bytes = "vec", tag = "9")]
    pub request_nonce: Vec<u8>,
    /// Sorted unique digests. Repeated model chunks are purchased only once.
    #[prost(message, repeated, tag = "10")]
    pub chunks: Vec<TransferChunk>,
}
impl TransferJob {
    pub fn decode_canonical(bytes: &[u8]) -> Result<Self> {
        let job: Self = canonical(bytes, MAX_TRANSFER_JOB)?;
        job.units()?;
        Ok(job)
    }
    /// Exact useful bytes, never wire overhead, retry bytes or self-reported time.
    pub fn units(&self) -> Result<u64> {
        ensure!(
            self.version == 1 && self.encoded_len() <= MAX_TRANSFER_JOB,
            "transfer job version/size"
        );
        for value in [
            &self.genesis,
            &self.reservation_genesis,
            &self.assignment,
            &self.model,
            &self.request_nonce,
        ] {
            commitment(value)?;
        }
        for key in [&self.payer, &self.provider, &self.recipient] {
            public(key)?;
        }
        ensure!(
            self.recipient == self.payer && self.provider != self.payer,
            "transfer destination or self-work"
        );
        ensure!(
            (1..=MAX_TRANSFER_CHUNKS).contains(&self.chunks.len()),
            "transfer chunk count"
        );
        let mut previous: Option<&[u8]> = None;
        let mut total = 0_u64;
        for chunk in &self.chunks {
            commitment(&chunk.digest)?;
            ensure!(
                previous.is_none_or(|p| p < chunk.digest.as_slice()),
                "transfer chunks not sorted unique"
            );
            ensure!(
                (1..=MAX_TRANSFER_CHUNK_BYTES).contains(&chunk.bytes),
                "transfer chunk length"
            );
            total = total
                .checked_add(chunk.bytes)
                .context("transfer size overflow")?;
            previous = Some(&chunk.digest);
        }
        ensure!(total <= MAX_TRANSFER_BYTES, "transfer byte limit");
        Ok(total)
    }
    pub fn commitment(&self) -> Result<[u8; 32]> {
        self.units()?;
        Ok(blake3::derive_key(
            "dainet/funded-transfer-job/v1",
            &self.encode_to_vec(),
        ))
    }
    /// Caller supplies authenticated historical assignment/hold and finalized
    /// height. This cannot turn an untrusted RPC reservation into authority.
    pub fn validate_funding(
        &self,
        assignment: &Assignment,
        reservation: &Reservation,
    ) -> Result<()> {
        assignment.validate_for_rules(7)?;
        let funding = reservation
            .funding
            .as_ref()
            .context("transfer funding absent")?;
        // Validate immutable rules-7 terms at the last possible pre-start height.
        // Actual current lifecycle and start ordering are checked separately.
        ValidatedFunding::verify_unsigned_decision_for_rules(
            7,
            funding.clone(),
            assignment,
            funding
                .provider_deadline
                .checked_sub(1)
                .context("transfer deadline")?,
        )?;
        ensure!(
            self.genesis == assignment.genesis
                && self.assignment == assignment.id()?
                && self.model == assignment.model
                && assignment.runtime == transfer_runtime()
                && assignment.suite == transfer_suite()
                && self.reservation_genesis == funding.reservation_genesis
                && self.payer == funding.payer
                && self.provider == funding.provider
                && self.commitment()?.as_slice() == funding.job,
            "transfer funding/job/assignment mismatch"
        );
        let line = funding
            .lines
            .iter()
            .find(|line| line.role == 1)
            .and_then(|line| line.terms.as_ref())
            .context("transfer provider line")?;
        ensure!(
            line.maximum_units == self.units()?,
            "transfer must fund exact unique bytes"
        );
        Ok(())
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct TransferReceipt {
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
    #[prost(uint64, tag = "6")]
    pub bytes: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct SignedTransferReceipt {
    #[prost(message, optional, tag = "1")]
    pub receipt: Option<TransferReceipt>,
    #[prost(bytes = "vec", tag = "2")]
    pub signature: Vec<u8>,
}

/// Version 3 selects typed transfer evidence inside the existing participant-only
/// provider-evidence transport. Versions 1 and 2 remain inference evidence.
#[derive(Clone, PartialEq, Message)]
pub struct TransferEvidence {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, optional, tag = "2")]
    pub job: Option<TransferJob>,
    #[prost(bytes = "vec", tag = "3")]
    pub receipt: Vec<u8>,
}
impl TransferEvidence {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let evidence: Self = canonical(bytes, MAX_TRANSFER_EVIDENCE)?;
        evidence.validate()?;
        Ok(evidence)
    }
    /// Signature and shape only; authenticated reservation/start proofs remain
    /// mandatory before this evidence may influence a decision or payment.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 3 && self.encoded_len() <= MAX_TRANSFER_EVIDENCE,
            "transfer evidence version/size"
        );
        let job = self.job.as_ref().context("transfer evidence job")?;
        let signed: SignedTransferReceipt = canonical(&self.receipt, MAX_TRANSFER_RECEIPT)?;
        let receipt = signed
            .receipt
            .as_ref()
            .context("transfer evidence receipt")?;
        ensure!(
            receipt.version == 1
                && receipt.job == job.commitment()?
                && receipt.bytes == job.units()?,
            "transfer evidence content/units"
        );
        for value in [&receipt.intent, &receipt.work_id, &receipt.start_nonce] {
            commitment(value)?;
        }
        public(&job.recipient)?.verify_strict(
            &transfer_receipt_signing_bytes(receipt),
            &Signature::from_slice(&signed.signature)?,
        )?;
        Ok(())
    }
    pub fn verify(&self, assignment: &Assignment, reservation: &Reservation) -> Result<[u8; 32]> {
        self.validate()?;
        let result = verify_transfer_receipt(
            &self.receipt,
            self.job.as_ref().context("transfer job")?,
            assignment,
            reservation,
        )?;
        ensure!(
            reservation.result == result && reservation.result_conflict.is_empty(),
            "transfer evidence differs from finalized result"
        );
        Ok(result)
    }
}
pub fn transfer_receipt_signing_bytes(receipt: &TransferReceipt) -> Vec<u8> {
    [RECEIPT_DOMAIN, receipt.encode_to_vec().as_slice()].concat()
}
impl TransferReceipt {
    pub fn for_started_job(
        job: &TransferJob,
        assignment: &Assignment,
        reservation: &Reservation,
        height: u64,
    ) -> Result<Self> {
        job.validate_funding(assignment, reservation)?;
        let funding = reservation.funding.as_ref().context("transfer funding")?;
        ensure!(
            !reservation.cancelled
                && reservation.remaining > 0
                && reservation.result.is_empty()
                && reservation.result_conflict.is_empty()
                && height < funding.provider_deadline,
            "transfer delivery not active"
        );
        let work_id = &funding
            .lines
            .iter()
            .find(|line| line.role == 1)
            .and_then(|line| line.terms.as_ref())
            .context("transfer line")?
            .work_id;
        let starts: Vec<_> = reservation
            .starts
            .iter()
            .filter(|s| s.work_id == *work_id)
            .collect();
        ensure!(
            starts.len() == 1,
            "transfer requires one finalized provider start"
        );
        let start = starts[0];
        commitment(&start.nonce)?;
        ensure!(
            start.height > 0 && start.height <= height,
            "transfer start height"
        );
        Ok(Self {
            version: 1,
            job: job.commitment()?.to_vec(),
            intent: funding.intent.clone(),
            work_id: work_id.clone(),
            start_nonce: start.nonce.clone(),
            bytes: job.units()?,
        })
    }
}
/// Verify recipient provenance and exact funded scope. Review/adjudication and
/// consensus must still accept the result before any credits move. The receipt
/// is not a proof of independent operators or network routing.
pub fn verify_transfer_receipt(
    bytes: &[u8],
    job: &TransferJob,
    assignment: &Assignment,
    reservation: &Reservation,
) -> Result<[u8; 32]> {
    job.validate_funding(assignment, reservation)?;
    let signed: SignedTransferReceipt = canonical(bytes, MAX_TRANSFER_RECEIPT)?;
    let receipt = signed.receipt.as_ref().context("transfer receipt absent")?;
    let funding = reservation.funding.as_ref().context("transfer funding")?;
    let provider = funding
        .lines
        .iter()
        .find(|line| line.role == 1)
        .and_then(|line| line.terms.as_ref())
        .context("transfer provider line")?;
    ensure!(
        receipt.version == 1
            && receipt.job == job.commitment()?
            && receipt.intent == funding.intent
            && receipt.work_id == provider.work_id
            && receipt.bytes == job.units()?
            && reservation
                .starts
                .iter()
                .filter(|s| s.work_id == provider.work_id)
                .count()
                == 1
            && reservation
                .starts
                .iter()
                .any(|s| s.work_id == receipt.work_id
                    && s.nonce == receipt.start_nonce
                    && s.height > 0
                    && s.height < funding.provider_deadline),
        "transfer receipt scope"
    );
    commitment(&receipt.start_nonce)?;
    public(&job.recipient)?.verify_strict(
        &transfer_receipt_signing_bytes(receipt),
        &Signature::from_slice(&signed.signature)?,
    )?;
    Ok(blake3::derive_key(
        "dainet/funded-transfer-result/v1",
        bytes,
    ))
}
