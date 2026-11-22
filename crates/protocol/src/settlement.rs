//! Bounded network and profile binding for settlement artifacts.
//!
//! Authority signatures remain in the existing settlement controls and votes.
//! This context is additionally carried in a signed envelope (kinds 13..=19),
//! binding transport to the selected network, profile and reservation intent.
use anyhow::{ensure, Context, Result};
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
const MAX_EVIDENCE_TRANSCRIPT: usize = 40_000;
const MAX_EVIDENCE_EVENTS: usize = 33;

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
    /// Present only in version 2. The prompt is disclosed solely to the funded
    /// committee participants selected by the authenticated assignment.
    #[prost(string, tag = "5")]
    pub prompt: String,
    #[prost(uint32, tag = "6")]
    pub maximum_output_tokens: u32,
    /// Canonical protobuf length-delimited runtime Events from the provider run.
    #[prost(bytes = "vec", tag = "7")]
    pub events: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProviderEvidence {
    Inference(EvidenceReference),
    Transfer(dainet_settlement::service_work::TransferEvidence),
    Custody(dainet_settlement::custody_work::OfferEvidence),
    Validation(crate::validation::Evidence),
    Pipeline(crate::pipeline::Evidence),
}
/// Explicit evidence version selects a distinct typed decoder. The inference
/// validator never accepts a transfer as a prompt or runtime transcript.
pub fn provider_evidence(bytes: &[u8]) -> Result<ProviderEvidence> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= MAX_ARTIFACT,
        "provider evidence size"
    );
    // Decode only the discriminator. Service-specific fields deliberately have
    // different wire types; decoding them as inference before dispatch would
    // reject valid bounded evidence (or interpret opaque bytes as UTF-8).
    #[derive(Message)]
    struct EvidenceVersion {
        #[prost(uint32, tag = "1")]
        version: u32,
    }
    let version = EvidenceVersion::decode(bytes)?.version;
    if version == 3 {
        Ok(ProviderEvidence::Transfer(
            dainet_settlement::service_work::TransferEvidence::parse(bytes)?,
        ))
    } else if version == 4 {
        Ok(ProviderEvidence::Custody(
            dainet_settlement::custody_work::OfferEvidence::decode_canonical(bytes)?,
        ))
    } else if version == 5 {
        Ok(ProviderEvidence::Validation(
            crate::validation::Evidence::parse(bytes)?,
        ))
    } else if version == 6 {
        Ok(ProviderEvidence::Pipeline(
            crate::pipeline::Evidence::parse(bytes)?,
        ))
    } else {
        let value: EvidenceReference = canonical(bytes)?;
        validate_evidence(&value)?;
        Ok(ProviderEvidence::Inference(value))
    }
}

/// Local provider-to-daemon completion handoff. Both fields retain their
/// canonical encodings so the daemon can validate the signed result and stage
/// the exact evidence artifact before submitting anything to consensus.
#[derive(Clone, PartialEq, Message)]
pub struct ProviderCompletion {
    #[prost(bytes = "vec", tag = "1")]
    pub result_transaction: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub evidence_artifact: Vec<u8>,
}

/// Bounded local request for the daemon-owned governed provider lifecycle.
/// The prompt is never submitted to consensus; it becomes participant-scoped
/// evidence only after the matching result commitment is finalized.
#[derive(Clone, PartialEq, Message)]
pub struct ProviderExecution {
    #[prost(bytes = "vec", tag = "1")]
    pub payer: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub intent: Vec<u8>,
    #[prost(string, tag = "3")]
    pub prompt: String,
    #[prost(uint32, tag = "4")]
    pub maximum_output_tokens: u32,
}

/// Payer-to-provider encrypted dispatch after funding is finalized. This is not
/// a spending authorization or evidence of execution/payment.
#[derive(Clone, PartialEq, Message)]
pub struct ProviderDispatch {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(string, tag = "2")]
    pub network_id: String,
    #[prost(string, tag = "3")]
    pub profile_fingerprint: String,
    #[prost(message, optional, tag = "4")]
    pub execution: Option<ProviderExecution>,
}

pub fn validate_dispatch(
    bytes: &[u8],
    network: &str,
    fingerprint: &str,
) -> Result<ProviderDispatch> {
    ensure!(!bytes.is_empty() && bytes.len() <= 8192, "dispatch size");
    let value = ProviderDispatch::decode(bytes)?;
    let request = value
        .execution
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("missing dispatch execution"))?;
    ensure!(
        value.encode_to_vec() == bytes
            && value.version == 1
            && value.network_id == network
            && value.profile_fingerprint == fingerprint
            && request.payer.len() == 32
            && request.intent.len() == 32
            && !request.prompt.is_empty()
            && request.prompt.len() <= 4096
            && (1..=32).contains(&request.maximum_output_tokens),
        "invalid dispatch scope or request"
    );
    Ok(value)
}

/// Return the content address of a version-2 evidence bundle. The root field is
/// cleared before hashing, avoiding a self-referential encoding while binding
/// every other field byte-for-byte.
pub fn evidence_content_root(evidence: &EvidenceReference) -> Result<String> {
    ensure!(evidence.version == 2, "unsupported inline evidence version");
    let mut committed = evidence.clone();
    committed.content_root.clear();
    Ok(format!(
        "blake3:{}",
        hex::encode(blake3::derive_key(
            "dainet/provider-evidence-bundle/v2",
            &committed.encode_to_vec(),
        ))
    ))
}

/// Decode the inline provider transcript while proving that no alternate wire
/// spelling or unbounded event list was accepted.
pub fn evidence_events(evidence: &EvidenceReference) -> Result<Vec<crate::runtime::Event>> {
    ensure!(
        !evidence.events.is_empty() && evidence.events.len() <= MAX_EVIDENCE_TRANSCRIPT,
        "evidence transcript size"
    );
    let mut remaining = evidence.events.as_slice();
    let mut events = Vec::new();
    while !remaining.is_empty() {
        ensure!(events.len() < MAX_EVIDENCE_EVENTS, "evidence event count");
        events.push(crate::runtime::Event::decode_length_delimited(
            &mut remaining,
        )?);
    }
    let mut canonical = Vec::with_capacity(evidence.events.len());
    for event in &events {
        event.encode_length_delimited(&mut canonical)?;
    }
    ensure!(
        canonical == evidence.events,
        "noncanonical evidence transcript"
    );
    Ok(events)
}

pub fn validate_evidence(evidence: &EvidenceReference) -> Result<()> {
    match evidence.version {
        1 => ensure!(
            evidence.result.len() == 32
                && evidence.transcript.len() == 32
                && evidence.content_root.len() == 71
                && evidence.content_root.starts_with("blake3:")
                && evidence.content_root[7..]
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                && evidence.prompt.is_empty()
                && evidence.maximum_output_tokens == 0
                && evidence.events.is_empty(),
            "evidence reference context"
        ),
        2 => {
            ensure!(
                evidence.result.len() == 32
                    && evidence.transcript.len() == 32
                    && !evidence.prompt.is_empty()
                    && evidence.prompt.len() <= 4096
                    && (1..=32).contains(&evidence.maximum_output_tokens),
                "inline evidence context"
            );
            let events = evidence_events(evidence)?;
            ensure!(
                events.len() >= 2
                    && evidence.transcript
                        == blake3::derive_key(
                            "dainet/provider-event-transcript/v1",
                            &evidence.events,
                        ),
                "inline evidence transcript commitment"
            );
            ensure!(
                evidence.content_root == evidence_content_root(evidence)?,
                "inline evidence content root"
            );
        }
        _ => anyhow::bail!("unsupported evidence version"),
    }
    Ok(())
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
            if let ProviderEvidence::Pipeline(evidence) = provider_evidence(&artifact.payload)? {
                let job = evidence.job.as_ref().context("pipeline evidence job")?;
                ensure!(
                    job.validate()?.payer == artifact.payer
                        && job.provider()? == transport_issuer
                        && evidence.intent == artifact.intent,
                    "pipeline artifact participants/intent"
                );
            }
            if let ProviderEvidence::Validation(evidence) = provider_evidence(&artifact.payload)? {
                let job = evidence.job.as_ref().context("validation evidence job")?;
                ensure!(
                    job.payer == artifact.payer
                        && job.provider == transport_issuer
                        && evidence.intent == artifact.intent,
                    "validation artifact participants/intent"
                );
            }
            if let ProviderEvidence::Custody(evidence) = provider_evidence(&artifact.payload)? {
                let job = evidence.job.as_ref().context("custody evidence job")?;
                let offer = evidence.offer.as_ref().context("custody evidence offer")?;
                ensure!(
                    job.payer == artifact.payer
                        && job.provider == transport_issuer
                        && offer.intent == artifact.intent,
                    "custody artifact participants/intent"
                );
            }
            if let ProviderEvidence::Transfer(evidence) = provider_evidence(&artifact.payload)? {
                let job = evidence
                    .job
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("transfer job"))?;
                let signed = dainet_settlement::service_work::SignedTransferReceipt::decode(
                    evidence.receipt.as_slice(),
                )?;
                let receipt = signed
                    .receipt
                    .ok_or_else(|| anyhow::anyhow!("transfer receipt"))?;
                ensure!(
                    job.payer == artifact.payer
                        && job.provider == transport_issuer
                        && receipt.intent == artifact.intent,
                    "transfer artifact participants/intent"
                );
            }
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

    fn event(kind: u32, generated_tokens: u32) -> crate::runtime::Event {
        crate::runtime::Event {
            version: 1,
            job_id: "0123456789abcdef0123456789abcdef".into(),
            kind,
            token_id: if kind == 1 { 2 } else { 0 },
            generated_tokens,
            input_tokens: 4,
            ..Default::default()
        }
    }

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

    #[test]
    fn inline_evidence_binds_prompt_limits_and_canonical_transcript() {
        let mut events = Vec::new();
        event(1, 1).encode_length_delimited(&mut events).unwrap();
        event(2, 1).encode_length_delimited(&mut events).unwrap();
        let mut evidence = EvidenceReference {
            version: 2,
            result: vec![3; 32],
            transcript: blake3::derive_key("dainet/provider-event-transcript/v1", &events).to_vec(),
            content_root: String::new(),
            prompt: "bounded private prompt".into(),
            maximum_output_tokens: 1,
            events,
        };
        evidence.content_root = evidence_content_root(&evidence).unwrap();
        validate_evidence(&evidence).unwrap();
        assert_eq!(evidence_events(&evidence).unwrap().len(), 2);

        let mut changed = evidence.clone();
        changed.prompt.push('!');
        assert!(validate_evidence(&changed).is_err());
        changed = evidence.clone();
        changed.events.push(0);
        assert!(validate_evidence(&changed).is_err());
        changed = evidence;
        changed.maximum_output_tokens = 33;
        assert!(validate_evidence(&changed).is_err());
    }
}
