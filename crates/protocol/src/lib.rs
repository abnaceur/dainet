pub mod custody;
pub mod pipeline;
pub mod public_work;
pub mod reference_result;
pub mod runtime;
pub mod settlement;
pub mod transfer;
pub mod validation;
use anyhow::{bail, Context, Result};
use dainet_identity::Identity;
use ed25519_dalek::{Signature, VerifyingKey};
use prost::Message;

const DOMAIN: &[u8] = b"dainet/signed-envelope/v1\0";
const CAPABILITY_DOMAIN: &[u8] = b"dainet/capability-envelope/v2\0";
pub const CAPABILITY_EPOCH_SECONDS: u64 = 300;
pub const MAX_ENVELOPE: usize = 65536;
#[derive(Clone, PartialEq, Message)]
pub struct EnvelopeBody {
    #[prost(string, tag = "1")]
    pub protocol: String,
    #[prost(uint32, tag = "2")]
    pub version: u32,
    #[prost(uint32, tag = "3")]
    pub kind: u32,
    #[prost(bytes = "vec", tag = "4")]
    pub issuer: Vec<u8>,
    #[prost(uint64, tag = "5")]
    pub sequence: u64,
    #[prost(bytes = "vec", tag = "6")]
    pub nonce: Vec<u8>,
    #[prost(uint64, tag = "7")]
    pub issued_at: u64,
    #[prost(uint64, tag = "8")]
    pub expires_at: u64,
    #[prost(bytes = "vec", tag = "9")]
    pub payload_hash: Vec<u8>,
    #[prost(bytes = "vec", tag = "10")]
    pub payload: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct SignedEnvelope {
    #[prost(message, optional, tag = "1")]
    pub body: Option<EnvelopeBody>,
    #[prost(bytes = "vec", tag = "2")]
    pub signature: Vec<u8>,
}
// Constructor is private: only successful cryptographic validation yields evidence.
pub struct VerifiedEnvelope {
    body: EnvelopeBody,
    id: [u8; 32],
}
impl VerifiedEnvelope {
    pub fn body(&self) -> &EnvelopeBody {
        &self.body
    }
    pub fn id(&self) -> [u8; 32] {
        self.id
    }
}
fn sign_bytes(body: &EnvelopeBody) -> Vec<u8> {
    let mut bytes = if body.version == 2 {
        CAPABILITY_DOMAIN
    } else {
        DOMAIN
    }
    .to_vec();
    bytes.extend(body.encode_to_vec());
    bytes
}
pub fn sign(
    identity: &Identity,
    kind: u32,
    sequence: u64,
    issued_at: u64,
    expires_at: u64,
    payload: Vec<u8>,
) -> Result<Vec<u8>> {
    sign_version(identity, 1, kind, sequence, issued_at, expires_at, payload)
}

/// Opt-in discovery only. Existing financial envelopes always use `sign`/v1.
pub fn sign_capability(
    identity: &Identity,
    sequence: u64,
    issued_at: u64,
    payload: Vec<u8>,
) -> Result<Vec<u8>> {
    let end = (issued_at / CAPABILITY_EPOCH_SECONDS + 1)
        .checked_mul(CAPABILITY_EPOCH_SECONDS)
        .context("capability epoch overflow")?;
    let expires = issued_at
        .checked_add(60)
        .context("capability expiry overflow")?
        .min(end);
    sign_version(identity, 2, 1, sequence, issued_at, expires, payload)
}

fn sign_version(
    identity: &Identity,
    version: u32,
    kind: u32,
    sequence: u64,
    issued_at: u64,
    expires_at: u64,
    payload: Vec<u8>,
) -> Result<Vec<u8>> {
    let body = EnvelopeBody {
        protocol: "dainet".into(),
        version,
        kind,
        issuer: identity.public_key().to_vec(),
        sequence,
        nonce: rand::random::<[u8; 32]>().to_vec(),
        issued_at,
        expires_at,
        payload_hash: blake3::hash(&payload).as_bytes().to_vec(),
        payload,
    };
    let signature = identity.sign(&sign_bytes(&body)).to_vec();
    let bytes = SignedEnvelope {
        body: Some(body),
        signature,
    }
    .encode_to_vec();
    verify(&bytes, kind, issued_at)?;
    Ok(bytes)
}
pub fn verify(bytes: &[u8], expected_kind: u32, now: u64) -> Result<VerifiedEnvelope> {
    if bytes.is_empty() || bytes.len() > MAX_ENVELOPE {
        bail!("envelope size invalid");
    }
    let envelope = SignedEnvelope::decode(bytes)?;
    if envelope.encode_to_vec() != bytes {
        bail!("noncanonical envelope");
    }
    let body = envelope.body.context("missing envelope body")?;
    if body.protocol != "dainet"
        || !(body.version == 1 || (body.version == 2 && body.kind == 1))
        || body.kind != expected_kind
        || !(1..=26).contains(&body.kind)
    {
        bail!("envelope domain or version mismatch");
    }
    if body.sequence == 0 || body.sequence > i64::MAX as u64 || body.nonce.len() != 32 {
        bail!("invalid sequence or nonce");
    }
    if body.issued_at > now.saturating_add(120)
        || body.expires_at <= now
        || body.expires_at <= body.issued_at
        || body.expires_at - body.issued_at > 86400
        || body.expires_at > i64::MAX as u64
    {
        bail!("expired or invalid envelope lifetime");
    }
    if body.version == 2 {
        let epoch = body.issued_at / CAPABILITY_EPOCH_SECONDS;
        let end = (epoch + 1)
            .checked_mul(CAPABILITY_EPOCH_SECONDS)
            .context("capability epoch overflow")?;
        if epoch != now / CAPABILITY_EPOCH_SECONDS
            || body.expires_at > end
            || body.expires_at - body.issued_at > 60
        {
            bail!("capability epoch or lifetime mismatch");
        }
    }
    if body.payload_hash.as_slice() != blake3::hash(&body.payload).as_bytes() {
        bail!("payload commitment mismatch");
    }
    let public: [u8; 32] = body
        .issuer
        .as_slice()
        .try_into()
        .context("invalid issuer key length")?;
    let key = VerifyingKey::from_bytes(&public)?;
    key.verify_strict(
        &sign_bytes(&body),
        &Signature::from_slice(&envelope.signature)?,
    )?;
    Ok(VerifiedEnvelope {
        body,
        id: *blake3::hash(bytes).as_bytes(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signatures_domains_canonical_encoding_and_expiry() {
        let key = Identity::generate();
        let bytes = sign(&key, 1, 1, 1000, 1100, b"test".to_vec()).unwrap();
        verify(&bytes, 1, 1000).unwrap();
        assert!(verify(&bytes, 2, 1000).is_err());
        assert!(verify(&bytes, 1, 1100).is_err());
        assert!(verify(&bytes, 1, 879).is_err());
        let mut extra = bytes.clone();
        extra.extend([0x18, 0x01]);
        assert!(verify(&extra, 1, 1000).is_err());
        let mut message = SignedEnvelope::decode(bytes.as_slice()).unwrap();
        message.body.as_mut().unwrap().payload[0] ^= 1;
        assert!(verify(&message.encode_to_vec(), 1, 1000).is_err());
        let mut message = SignedEnvelope::decode(bytes.as_slice()).unwrap();
        message.signature[0] ^= 1;
        assert!(verify(&message.encode_to_vec(), 1, 1000).is_err());
        assert!(sign(&key, 1, 0, 1000, 1100, vec![]).is_err());
        assert!(sign(&key, 1, 1, 1000, 1000 + 86401, vec![]).is_err());
    }
}

#[cfg(test)]
mod capability_epoch_tests {
    use super::*;
    #[test]
    fn epoch_expiry_domain_and_kind_are_bound() {
        let key = Identity::generate();
        let bytes = sign_capability(&key, 1, 599, vec![7]).unwrap();
        let verified = verify(&bytes, 1, 599).unwrap();
        assert_eq!(verified.body().expires_at, 600);
        assert!(verify(&bytes, 1, 600).is_err());
        assert!(verify(&bytes, 2, 599).is_err());
        let next = sign_capability(&key, 1, 600, vec![7]).unwrap();
        assert!(verify(&next, 1, 599).is_err());
        verify(&next, 1, 600).unwrap();
        for change in 0..3 {
            let mut value = SignedEnvelope::decode(bytes.as_slice()).unwrap();
            let body = value.body.as_mut().unwrap();
            match change {
                0 => body.version = 1,
                1 => body.kind = 2,
                _ => body.expires_at = 601,
            };
            // Even correctly signed malformed epoch/kind scope must reject.
            if change != 0 {
                value.signature = key.sign(&sign_bytes(body)).to_vec();
            }
            assert!(verify(&value.encode_to_vec(), if change == 1 { 2 } else { 1 }, 599).is_err());
        }
        let old = sign(&key, 1, 1, 599, 659, vec![7]).unwrap();
        verify(&old, 1, 600).unwrap();
    }
}
