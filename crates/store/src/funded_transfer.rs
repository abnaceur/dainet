//! Bounded recipient-side verification of actual transfer bytes. This helper
//! does not authorize peer traffic, trust a manifest's admission, or write store
//! data. The caller must enforce those boundaries before creating a delivery.
use crate::manifest::Manifest;
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use dainet_settlement::{
    reference_funding::{Assignment, Reservation},
    service_work::{
        transfer_receipt_signing_bytes, SignedTransferReceipt, TransferJob, TransferReceipt,
    },
};
use prost::Message;

/// Non-cloneable streaming state. A malformed frame poisons the attempt; a
/// complete set of exact content hashes is necessary to expose a signed receipt.
pub struct Delivery {
    job: TransferJob,
    receipt: TransferReceipt,
    index: usize,
    offset: u64,
    digest: blake3::Hasher,
    poisoned: bool,
}
pub fn validate_manifest(job: &TransferJob, manifest: &Manifest) -> Result<()> {
    job.units()?;
    ensure!(
        manifest.id()? == format!("blake3:{}", hex::encode(&job.model)),
        "transfer manifest identity"
    );
    let content = manifest.chunks();
    for chunk in &job.chunks {
        let hash = format!("blake3:{}", hex::encode(&chunk.digest));
        ensure!(
            content
                .iter()
                .any(|entry| entry.hash == hash && entry.size == chunk.bytes),
            "transfer chunk absent from manifest"
        );
    }
    Ok(())
}
impl Delivery {
    pub fn new(
        job: TransferJob,
        assignment: &Assignment,
        reservation: &Reservation,
        manifest: &Manifest,
        height: u64,
    ) -> Result<Self> {
        let receipt = TransferReceipt::for_started_job(&job, assignment, reservation, height)?;
        validate_manifest(&job, manifest)?;
        Ok(Self {
            job,
            receipt,
            index: 0,
            offset: 0,
            digest: blake3::Hasher::new_derive_key("dainet/chunk/v1"),
            poisoned: false,
        })
    }
    /// Each successful frame advances the exact content position, not a payable
    /// counter. Transport retries must resume at position(); duplicates reject.
    pub fn push(&mut self, index: usize, offset: u64, bytes: &[u8]) -> Result<()> {
        ensure!(!self.poisoned, "transfer attempt previously rejected");
        self.poisoned = true;
        let chunk = self
            .job
            .chunks
            .get(self.index)
            .context("transfer already complete")?;
        ensure!(
            index == self.index
                && offset == self.offset
                && !bytes.is_empty()
                && bytes.len() <= crate::RANGE,
            "transfer frame bounds/order"
        );
        let end = self
            .offset
            .checked_add(bytes.len() as u64)
            .context("transfer offset overflow")?;
        ensure!(end <= chunk.bytes, "transfer chunk exceeds committed size");
        self.digest.update(bytes);
        if end == chunk.bytes {
            ensure!(
                self.digest.finalize().as_bytes().as_slice() == chunk.digest,
                "transfer content hash mismatch"
            );
            self.index += 1;
            self.offset = 0;
            self.digest = blake3::Hasher::new_derive_key("dainet/chunk/v1");
        } else {
            self.offset = end;
        }
        self.poisoned = false;
        Ok(())
    }
    pub fn position(&self) -> (usize, u64) {
        (self.index, self.offset)
    }

    /// Consumes successful delivery. Finality freshness and durable receipt
    /// persistence still belong to the caller; this is not a settlement claim.
    pub fn acknowledge(self, recipient: &Identity) -> Result<Vec<u8>> {
        ensure!(
            !self.poisoned && self.index == self.job.chunks.len() && self.offset == 0,
            "transfer incomplete or rejected"
        );
        ensure!(
            recipient.public_key().as_slice() == self.job.recipient,
            "transfer recipient key mismatch"
        );
        let signature = recipient.sign(&transfer_receipt_signing_bytes(&self.receipt));
        Ok(SignedTransferReceipt {
            receipt: Some(self.receipt),
            signature: signature.to_vec(),
        }
        .encode_to_vec())
    }
}

#[cfg(test)]
pub(crate) mod tests;
