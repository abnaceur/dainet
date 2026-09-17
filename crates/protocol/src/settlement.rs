//! Bounded network and profile binding for settlement artifacts.
//!
//! Authority signatures remain in the existing settlement controls and votes.
//! This context is additionally carried in a signed envelope (kinds 13..=19),
//! binding transport to the selected network, profile and reservation intent.
use anyhow::{ensure, Result};
use dainet_settlement::reference_funding::{
    control_signing_bytes, decision_vote_signing_bytes, DecisionCertificate, SignedControl,
};
use ed25519_dalek::{Signature, VerifyingKey};
use prost::Message;

pub const FIRST_ENVELOPE_KIND: u32 = 13;
pub const LAST_ENVELOPE_KIND: u32 = 19;
pub const FIRST_OPERATION: u32 = 60;
pub const LAST_OPERATION: u32 = 66;
const MAX_ARTIFACT: usize = 49_152;

#[derive(Clone, PartialEq, Message)]
pub struct Artifact {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    /// 1 provider result, 2 evidence reference, 3 reviewer vote,
    /// 4 review certificate, 5 challenge, 6 adjudicator vote,
    /// 7 adjudication certificate.
    #[prost(uint32, tag = "2")]
    pub kind: u32,
    #[prost(string, tag = "3")]
    pub network_id: String,
    #[prost(string, tag = "4")]
    pub profile_fingerprint: String,
    #[prost(bytes = "vec", tag = "5")]
    pub intent: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub payload: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub payer: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct EvidenceReference {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub result: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub transcript: Vec<u8>,
    #[prost(string, tag = "4")]
    pub content_root: String,
}

pub fn envelope_kind(operation: u32) -> Result<u32> {
    ensure!(
        (FIRST_OPERATION..=LAST_OPERATION).contains(&operation),
        "unsupported settlement transport operation"
    );
    Ok(FIRST_ENVELOPE_KIND + operation - FIRST_OPERATION)
}

pub fn validate(
    bytes: &[u8],
    expected_kind: u32,
    network_id: &str,
    profile_fingerprint: &str,
) -> Result<Artifact> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= MAX_ARTIFACT,
        "artifact size"
    );
    let artifact = Artifact::decode(bytes)?;
    ensure!(artifact.encode_to_vec() == bytes, "noncanonical artifact");
    ensure!(
        artifact.version == 1 && artifact.kind == expected_kind && (1..=7).contains(&artifact.kind),
        "artifact version or kind"
    );
    ensure!(
        !network_id.is_empty()
            && network_id.len() <= 128
            && artifact.network_id == network_id
            && profile_fingerprint.len() == 64
            && artifact.profile_fingerprint == profile_fingerprint,
        "artifact network or profile mismatch"
    );
    ensure!(
        artifact.intent.len() == 32 && artifact.payer.len() == 32,
        "artifact payer or intent"
    );
    ensure!(
        !artifact.payload.is_empty() && artifact.payload.len() <= MAX_ARTIFACT,
        "artifact payload size"
    );
    Ok(artifact)
}

fn canonical<T: Message + Default>(bytes: &[u8]) -> Result<T> {
    let value = T::decode(bytes)?;
    ensure!(
        value.encode_to_vec() == bytes,
        "noncanonical artifact payload"
    );
    Ok(value)
}

pub fn validate_payload(artifact: &Artifact, transport_issuer: &[u8]) -> Result<()> {
    ensure!(transport_issuer.len() == 32, "transport issuer");
    match artifact.kind {
        1 | 5 => {
            let signed: SignedControl = canonical(&artifact.payload)?;
            let control = signed
                .command
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("control"))?;
            ensure!(
                control.intent == artifact.intent
                    && control.issuer == transport_issuer
                    && control.action == if artifact.kind == 1 { 3 } else { 4 },
                "settlement control context"
            );
            let key: [u8; 32] = control.issuer.as_slice().try_into()?;
            VerifyingKey::from_bytes(&key)?.verify_strict(
                &control_signing_bytes(control),
                &Signature::from_slice(&signed.signature)?,
            )?;
        }
        2 => {
            let evidence: EvidenceReference = canonical(&artifact.payload)?;
            ensure!(
                evidence.version == 1
                    && evidence.result.len() == 32
                    && evidence.transcript.len() == 32
                    && evidence.content_root.len() == 71
                    && evidence.content_root.starts_with("blake3:")
                    && evidence.content_root[7..]
                        .bytes()
                        .all(|byte| byte.is_ascii_hexdigit()),
                "evidence reference context"
            );
        }
        3 | 4 | 6 | 7 => {
            let certificate: DecisionCertificate = canonical(&artifact.payload)?;
            let decision = certificate
                .decision
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("decision"))?;
            let phase = if artifact.kind <= 4 { 1 } else { 2 };
            ensure!(
                decision.version == 1
                    && decision.phase == phase
                    && decision.intent == artifact.intent
                    && !certificate.votes.is_empty()
                    && certificate.votes.len() <= 16
                    && (!matches!(artifact.kind, 3 | 6) || certificate.votes.len() == 1),
                "decision artifact context"
            );
            for vote in &certificate.votes {
                ensure!(
                    vote.key.len() == 32
                        && vote.work_id.len() == 32
                        && vote.start_nonce.len() == 32,
                    "decision vote context"
                );
                if matches!(artifact.kind, 3 | 6) {
                    ensure!(
                        vote.key == transport_issuer,
                        "decision voter transport signer"
                    );
                }
                let key: [u8; 32] = vote.key.as_slice().try_into()?;
                VerifyingKey::from_bytes(&key)?.verify_strict(
                    &decision_vote_signing_bytes(decision, &vote.work_id, &vote.start_nonce),
                    &Signature::from_slice(&vote.signature)?,
                )?;
            }
        }
        _ => anyhow::bail!("unsupported artifact kind"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dainet_identity::Identity;
    use dainet_settlement::reference_funding::{Control, SignedControl};

    #[test]
    fn canonical_artifacts_bind_operation_network_profile_and_intent() {
        let fingerprint = "11".repeat(32);
        let value = Artifact {
            version: 1,
            kind: 3,
            network_id: "dainet-test".into(),
            profile_fingerprint: fingerprint.clone(),
            intent: vec![7; 32],
            payload: vec![9; 64],
            payer: vec![8; 32],
        }
        .encode_to_vec();
        validate(&value, 3, "dainet-test", &fingerprint).unwrap();
        assert!(validate(&value, 6, "dainet-test", &fingerprint).is_err());
        assert!(validate(&value, 3, "other", &fingerprint).is_err());
        let mut noncanonical = value;
        noncanonical.extend([0x38, 0x00]);
        assert!(validate(&noncanonical, 3, "dainet-test", &fingerprint).is_err());
        assert_eq!(envelope_kind(60).unwrap(), 13);
        assert_eq!(envelope_kind(66).unwrap(), 19);
        assert!(envelope_kind(67).is_err());
    }

    #[test]
    fn provider_result_requires_matching_embedded_authority_signature() {
        let provider = Identity::generate();
        let intent = vec![3; 32];
        let control = Control {
            genesis: vec![1; 32],
            issuer: provider.public_key().to_vec(),
            sequence: 2,
            intent: intent.clone(),
            action: 3,
            work_id: vec![4; 32],
            nonce: vec![5; 32],
            result: vec![6; 32],
        };
        let signed = SignedControl {
            signature: provider.sign(&control_signing_bytes(&control)).to_vec(),
            command: Some(control),
        };
        let artifact = Artifact {
            version: 1,
            kind: 1,
            network_id: "test".into(),
            profile_fingerprint: "11".repeat(32),
            intent,
            payload: signed.encode_to_vec(),
            payer: vec![8; 32],
        };
        validate_payload(&artifact, &provider.public_key()).unwrap();
        assert!(validate_payload(&artifact, &Identity::generate().public_key()).is_err());
        let mut malformed = artifact;
        malformed.payload.push(0);
        assert!(validate_payload(&malformed, &provider.public_key()).is_err());
    }
}
