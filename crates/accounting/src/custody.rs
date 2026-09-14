//! Signed sampled custody evidence. The configured witness remains a trust boundary.
use anyhow::{bail, Result};
use dainet_scheduler as work;
use prost::Message;
#[derive(Clone, PartialEq, Message)]
pub struct Lease {
    #[prost(string, tag = "1")]
    pub root: String,
    #[prost(string, tag = "2")]
    pub policy: String,
    #[prost(uint32, tag = "3")]
    pub state: u32,
    #[prost(string, tag = "4")]
    pub domain: String,
    #[prost(uint32, tag = "5")]
    pub reward: u32,
}
#[derive(Clone, PartialEq, Message)]
pub struct Challenge {
    #[prost(bytes = "vec", tag = "1")]
    pub lease: Vec<u8>,
    #[prost(string, tag = "2")]
    pub chunk: String,
    #[prost(uint64, tag = "3")]
    pub offset: u64,
    #[prost(bytes = "vec", tag = "4")]
    pub nonce: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Answer {
    #[prost(bytes = "vec", tag = "1")]
    pub challenge: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub sample: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Evidence {
    #[prost(bytes = "vec", tag = "1")]
    pub challenge: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub answer: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub acknowledgment: Vec<u8>,
}
pub fn lease(
    bytes: &[u8],
    policy: &dainet_registry::Policy,
) -> Result<(Lease, dainet_protocol::VerifiedEnvelope)> {
    let signed = work::archived(bytes, 9)?;
    let value: Lease = work::decode(&signed.body().payload)?;
    dainet_store::manifest::validate_hash(&value.root)?;
    if signed.body().issued_at > work::now()?.saturating_add(120)
        || signed.body().expires_at - signed.body().issued_at > 3600
        || value.policy != policy.id()?
        || value.state > 1
        || !(1..=3).contains(&value.reward)
        || value.domain.is_empty()
        || value.domain.len() > 64
        || !value
            .domain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        bail!("custody lease policy");
    }
    Ok((value, signed))
}
pub fn verify(
    value: &Evidence,
    policy: &dainet_registry::Policy,
) -> Result<super::credits::Evidence> {
    let c = work::archived(&value.challenge, 10)?;
    let challenge: Challenge = work::decode(&c.body().payload)?;
    let (l, signed) = lease(&challenge.lease, policy)?;
    let a = work::archived(&value.answer, 11)?;
    let answer: Answer = work::decode(&a.body().payload)?;
    let ack = work::archived(&value.acknowledgment, 12)?;
    let commitment: work::Ack = work::decode(&ack.body().payload)?;
    let custodian = super::credits::node(&signed.body().issuer);
    let witness = super::credits::node(&c.body().issuer);
    let id = hex::encode(work::hash(
        format!("{}:{}:{}", l.root, custodian, c.body().issued_at / 3600).as_bytes(),
    ));
    if l.state != 1
        || !policy.validators.contains(&witness)
        || witness == custodian
        || c.body().issued_at < signed.body().issued_at.saturating_add(10)
        || c.body().issued_at >= signed.body().expires_at
        || a.body().issuer != signed.body().issuer
        || a.body().issued_at < c.body().issued_at
        || a.body().issued_at > c.body().expires_at
        || ack.body().issuer != c.body().issuer
        || ack.body().issued_at < a.body().issued_at
        || ack.body().issued_at > c.body().expires_at
        || ack.body().issued_at > work::now()?.saturating_add(120)
        || challenge.offset >= dainet_store::manifest::MAX_CHUNK
        || challenge.nonce.len() != 32
        || answer.challenge != work::hash(&value.challenge)
        || answer.sample.is_empty()
        || answer.sample.len() > 256
        || commitment.job != id
        || commitment.receipt != work::hash(&value.answer)
    {
        bail!("custody proof binding");
    }
    dainet_store::manifest::validate_hash(&challenge.chunk)?;
    Ok(super::credits::Evidence {
        id: format!("custody:{id}:{}", l.reward),
        business: format!("custody:{id}"),
        kind: "storage-proof".into(),
        sender: String::new(),
        recipient: custodian,
        units: i64::from(l.reward),
        at: c.body().issued_at,
    })
}
pub fn id(challenge: &[u8], policy: &dainet_registry::Policy) -> Result<String> {
    let signed = work::archived(challenge, 10)?;
    let c: Challenge = work::decode(&signed.body().payload)?;
    let (l, s) = lease(&c.lease, policy)?;
    Ok(hex::encode(work::hash(
        format!(
            "{}:{}:{}",
            l.root,
            super::credits::node(&s.body().issuer),
            signed.body().issued_at / 3600
        )
        .as_bytes(),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dainet_identity::Identity;
    #[test]
    fn custody_signatures_timing_binding_and_reward_deduplication() {
        let provider = Identity::generate();
        let witness = Identity::generate();
        let other = Identity::generate();
        let policy = dainet_registry::Policy {
            network: "custody-test".into(),
            proposers: vec![other.node_id()],
            validators: vec![witness.node_id(), other.node_id()],
            quorum: 2,
            allow_validation: true,
        };
        let at = work::now().unwrap();
        let root = format!("blake3:{}", "a".repeat(64));
        let signed_lease = dainet_protocol::sign(
            &provider,
            9,
            1,
            at - 20,
            at + 60,
            Lease {
                root: root.clone(),
                policy: policy.id().unwrap(),
                state: 1,
                domain: "unit".into(),
                reward: 2,
            }
            .encode_to_vec(),
        )
        .unwrap();
        let challenge = dainet_protocol::sign(
            &witness,
            10,
            1,
            at,
            at + 15,
            Challenge {
                lease: signed_lease,
                chunk: root,
                offset: 0,
                nonce: vec![7; 32],
            }
            .encode_to_vec(),
        )
        .unwrap();
        let answer = dainet_protocol::sign(
            &provider,
            11,
            1,
            at,
            at + 15,
            Answer {
                challenge: work::hash(&challenge),
                sample: vec![3; 256],
            }
            .encode_to_vec(),
        )
        .unwrap();
        let ack = work::Ack {
            job: id(&challenge, &policy).unwrap(),
            receipt: work::hash(&answer),
        };
        let acknowledgment =
            dainet_protocol::sign(&witness, 12, 1, at, at + 15, ack.encode_to_vec()).unwrap();
        let value = Evidence {
            challenge,
            answer,
            acknowledgment,
        };
        assert_eq!(verify(&value, &policy).unwrap().units, 2);
        let mut ledger =
            super::super::credits::Ledger::open(std::path::Path::new(":memory:"), policy.clone())
                .unwrap();
        let bytes = super::super::credits::Object {
            work: None,
            grant: None,
            custody: Some(value.clone()),
        }
        .encode_to_vec();
        assert!(ledger.ingest(&bytes).unwrap());
        assert!(!ledger.ingest(&bytes).unwrap());
        assert_eq!(ledger.balance(&provider.node_id()).unwrap().available, 2);
        let mut c: Challenge =
            work::decode(&work::archived(&value.challenge, 10).unwrap().body().payload).unwrap();
        let (mut l, _) = lease(&c.lease, &policy).unwrap();
        l.reward = 3;
        c.lease =
            dainet_protocol::sign(&provider, 9, 2, at - 20, at + 60, l.encode_to_vec()).unwrap();
        c.nonce = vec![8; 32];
        let challenge =
            dainet_protocol::sign(&witness, 10, 2, at, at + 15, c.encode_to_vec()).unwrap();
        let answer = dainet_protocol::sign(
            &provider,
            11,
            2,
            at,
            at + 15,
            Answer {
                challenge: work::hash(&challenge),
                sample: vec![3; 256],
            }
            .encode_to_vec(),
        )
        .unwrap();
        let acknowledgment = dainet_protocol::sign(
            &witness,
            12,
            2,
            at,
            at + 15,
            work::Ack {
                job: id(&challenge, &policy).unwrap(),
                receipt: work::hash(&answer),
            }
            .encode_to_vec(),
        )
        .unwrap();
        let higher = super::super::credits::Object {
            work: None,
            grant: None,
            custody: Some(Evidence {
                challenge,
                answer,
                acknowledgment,
            }),
        }
        .encode_to_vec();
        ledger.ingest(&higher).unwrap();
        assert_eq!(ledger.balance(&provider.node_id()).unwrap().available, 3);
        let report = ledger.account_report(&provider.node_id()).unwrap();
        assert_eq!(report.received, 3);
        assert_eq!(report.private_grants_received, 3);
        assert_eq!(report.service_received, 0);
        assert!(report
            .recent
            .iter()
            .any(|row| row.projection == "superseded"));
        let mut reverse =
            super::super::credits::Ledger::open(std::path::Path::new(":memory:"), policy.clone())
                .unwrap();
        reverse.ingest(&higher).unwrap();
        reverse.ingest(&bytes).unwrap();
        assert_eq!(reverse.balance(&provider.node_id()).unwrap().available, 3);
        assert_eq!(
            reverse.balance(&provider.node_id()).unwrap().digest,
            ledger.balance(&provider.node_id()).unwrap().digest
        );
        let mut wrong = value.clone();
        wrong.acknowledgment =
            dainet_protocol::sign(&other, 12, 1, at, at + 15, ack.encode_to_vec()).unwrap();
        assert!(verify(&wrong, &policy).is_err());
        wrong = value;
        wrong.answer[20] ^= 1;
        assert!(verify(&wrong, &policy).is_err());
    }
}
