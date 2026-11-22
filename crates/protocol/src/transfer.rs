//! Payer-only funded content sessions. A request is not funding authority.
use anyhow::{ensure, Result};
use dainet_settlement::service_work::TransferJob;
use prost::Message;
pub const OPERATION: u32 = 69;
pub const KIND: u32 = 23;
#[derive(Clone, PartialEq, Message)]
pub struct Request {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(string, tag = "2")]
    pub network: String,
    #[prost(string, tag = "3")]
    pub fingerprint: String,
    #[prost(bytes = "vec", tag = "4")]
    pub intent: Vec<u8>,
    /// 1 dispatch, 2 range, 3 receipt, 4 status.
    #[prost(uint32, tag = "5")]
    pub action: u32,
    #[prost(message, optional, tag = "6")]
    pub job: Option<TransferJob>,
    #[prost(bytes = "vec", tag = "7")]
    pub start_nonce: Vec<u8>,
    #[prost(uint32, tag = "8")]
    pub chunk: u32,
    #[prost(uint64, tag = "9")]
    pub offset: u64,
    #[prost(bytes = "vec", tag = "10")]
    pub receipt: Vec<u8>,
}
pub fn validate(bytes: &[u8], network: &str, fingerprint: &str) -> Result<Request> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= 8192,
        "transfer request size"
    );
    let r = Request::decode(bytes)?;
    ensure!(
        r.encode_to_vec() == bytes
            && r.version == 3
            && r.network == network
            && r.fingerprint == fingerprint
            && r.intent.len() == 32
            && r.intent.iter().any(|b| *b != 0),
        "transfer request scope"
    );
    match r.action {
        1 => {
            r.job
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("transfer job missing"))?
                .units()?;
            ensure!(
                r.start_nonce.is_empty() && r.chunk == 0 && r.offset == 0 && r.receipt.is_empty(),
                "transfer dispatch shape"
            );
        }
        2 => ensure!(
            r.job.is_none()
                && r.start_nonce.len() == 32
                && r.chunk < 64
                && r.offset < 64 * 1024 * 1024
                && r.receipt.is_empty(),
            "transfer range shape"
        ),
        3 => ensure!(
            r.job.is_none()
                && r.start_nonce.len() == 32
                && r.chunk == 0
                && r.offset == 0
                && !r.receipt.is_empty()
                && r.receipt.len() <= 1024,
            "transfer receipt shape"
        ),
        4 => ensure!(
            r.job.is_none()
                && r.start_nonce.is_empty()
                && r.chunk == 0
                && r.offset == 0
                && r.receipt.is_empty(),
            "transfer status shape"
        ),
        _ => anyhow::bail!("transfer request action"),
    }
    Ok(r)
}

/// Read only the wire version before selecting a strict canonical decoder.
pub fn is_transfer_dispatch(bytes: &[u8]) -> Result<bool> {
    #[derive(Clone, PartialEq, Message)]
    struct Version {
        #[prost(uint32, tag = "1")]
        version: u32,
    }
    ensure!(bytes.len() <= 8192, "dispatch size");
    Ok(Version::decode(bytes)?.version == 3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dainet_identity::Identity;
    use dainet_settlement::service_work::*;
    #[test]
    fn typed_frames_and_evidence_reject_cross_service_scope_and_receipt_tampering() {
        let payer = Identity::generate();
        let provider = Identity::generate();
        let job = TransferJob {
            version: 1,
            genesis: vec![1; 32],
            reservation_genesis: vec![2; 32],
            assignment: vec![3; 32],
            model: vec![4; 32],
            payer: payer.public_key().to_vec(),
            provider: provider.public_key().to_vec(),
            recipient: payer.public_key().to_vec(),
            request_nonce: vec![5; 32],
            chunks: vec![TransferChunk {
                digest: vec![6; 32],
                bytes: 7,
            }],
        };
        let request = Request {
            version: 3,
            network: "test".into(),
            fingerprint: "ab".repeat(32),
            intent: vec![8; 32],
            action: 1,
            job: Some(job.clone()),
            ..Default::default()
        };
        let bytes = request.encode_to_vec();
        assert!(is_transfer_dispatch(&bytes).unwrap());
        assert_eq!(
            validate(&bytes, "test", &request.fingerprint).unwrap(),
            request
        );
        assert!(validate(&bytes, "other", &request.fingerprint).is_err());
        assert!(
            crate::settlement::validate_dispatch(&bytes, "test", &request.fingerprint).is_err()
        );
        for action in 2..=4 {
            let mut wrong = request.clone();
            wrong.action = action;
            assert!(validate(&wrong.encode_to_vec(), "test", &request.fingerprint).is_err());
        }
        let mut extra = bytes;
        extra.extend_from_slice(&[88, 1]);
        assert!(validate(&extra, "test", &request.fingerprint).is_err());
        let receipt = TransferReceipt {
            version: 1,
            job: job.commitment().unwrap().to_vec(),
            intent: request.intent.clone(),
            work_id: vec![9; 32],
            start_nonce: vec![10; 32],
            bytes: 7,
        };
        let receipt = SignedTransferReceipt {
            signature: payer
                .sign(&transfer_receipt_signing_bytes(&receipt))
                .to_vec(),
            receipt: Some(receipt),
        }
        .encode_to_vec();
        let evidence = TransferEvidence {
            version: 3,
            job: Some(job),
            receipt,
        };
        assert!(matches!(
            crate::settlement::provider_evidence(&evidence.encode_to_vec()).unwrap(),
            crate::settlement::ProviderEvidence::Transfer(_)
        ));
        let artifact = crate::settlement::Artifact {
            version: 1,
            kind: 2,
            network_id: request.network,
            profile_fingerprint: request.fingerprint,
            intent: request.intent,
            payer: payer.public_key().to_vec(),
            payload: evidence.encode_to_vec(),
        };
        crate::settlement::validate_payload(&artifact, &provider.public_key()).unwrap();
        assert!(crate::settlement::validate_payload(&artifact, &payer.public_key()).is_err());
        let mut wrong = artifact.clone();
        wrong.intent = vec![11; 32];
        assert!(crate::settlement::validate_payload(&wrong, &provider.public_key()).is_err());
        let mut corrupt = evidence.clone();
        *corrupt.receipt.last_mut().unwrap() ^= 1;
        assert!(crate::settlement::provider_evidence(&corrupt.encode_to_vec()).is_err());
        let mut wrong = evidence;
        wrong.version = 2;
        assert!(crate::settlement::provider_evidence(&wrong.encode_to_vec()).is_err());
    }
}
