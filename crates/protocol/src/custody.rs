//! Bounded sampled-custody messages. A signed request supplies no funding,
//! execution, content admission, historical observation or payment authority.
use anyhow::{ensure, Context, Result};
use dainet_settlement::custody_work::{CustodyJob, SignedChallenge};
use prost::Message;
pub const OPERATION: u32 = 70;
pub const KIND: u32 = 24;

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
    /// 1 dispatch, 2 start sample, 3 sample range, 4 provider status,
    /// 5 retrieve the addressed witness's retained observation and vote.
    #[prost(uint32, tag = "5")]
    pub action: u32,
    #[prost(message, optional, tag = "6")]
    pub job: Option<CustodyJob>,
    #[prost(message, optional, tag = "7")]
    pub challenge: Option<SignedChallenge>,
    #[prost(bytes = "vec", tag = "8")]
    pub challenge_hash: Vec<u8>,
    #[prost(uint64, tag = "9")]
    pub offset: u64,
}
pub fn validate(bytes: &[u8], network: &str, fingerprint: &str) -> Result<Request> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= 8192,
        "custody request size"
    );
    let r = Request::decode(bytes)?;
    ensure!(
        r.encode_to_vec() == bytes
            && r.version == 4
            && !network.is_empty()
            && network.len() <= 128
            && r.network == network
            && fingerprint.len() == 64
            && r.fingerprint == fingerprint
            && r.intent.len() == 32
            && r.intent.iter().any(|b| *b != 0),
        "custody request scope"
    );
    match r.action {
        1 => {
            r.job.as_ref().context("custody dispatch job")?.units()?;
            ensure!(
                r.challenge.is_none() && r.challenge_hash.is_empty() && r.offset == 0,
                "custody dispatch shape"
            );
        }
        2 => {
            let signed = r.challenge.as_ref().context("custody sample challenge")?;
            let c = signed.challenge.as_ref().context("custody sample body")?;
            ensure!(
                r.job.is_none()
                    && r.challenge_hash.is_empty()
                    && r.offset == 0
                    && signed.encoded_len() <= 1024
                    && signed.signature.len() == 64
                    && c.offer.as_ref().is_some_and(|o| o.intent == r.intent),
                "custody sample shape"
            );
            // Exact job, signature, witness start and fresh finality are checked
            // against the retained live provider grant, not peer-selected data.
        }
        3 => ensure!(
            r.job.is_none()
                && r.challenge.is_none()
                && r.challenge_hash.len() == 32
                && r.challenge_hash.iter().any(|b| *b != 0)
                && r.offset < 4 * 1024 * 1024,
            "custody range shape"
        ),
        4 | 5 => ensure!(
            r.job.is_none()
                && r.challenge.is_none()
                && r.challenge_hash.is_empty()
                && r.offset == 0,
            "custody status/history shape"
        ),
        _ => anyhow::bail!("custody request action"),
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custody_scope_bounds_and_action_shapes_are_canonical() {
        let r = Request {
            version: 4,
            network: "test".into(),
            fingerprint: "a".repeat(64),
            intent: vec![1; 32],
            action: 3,
            job: None,
            challenge: None,
            challenge_hash: vec![2; 32],
            offset: 0,
        };
        let check = |r: &Request| validate(&r.encode_to_vec(), "test", &"a".repeat(64));
        assert_eq!(check(&r).unwrap(), r);
        let mut bad = r.clone();
        bad.version = 3;
        assert!(check(&bad).is_err());
        let mut bad = r.clone();
        bad.action = 1;
        assert!(check(&bad).is_err());
        let mut bad = r.clone();
        bad.action = 4;
        assert!(check(&bad).is_err());
        let mut bad = r.clone();
        bad.offset = 4 * 1024 * 1024;
        assert!(check(&bad).is_err());
        let mut bad = r.clone();
        bad.intent = vec![0; 32];
        assert!(check(&bad).is_err());
        assert!(validate(&r.encode_to_vec(), "wrong", &"a".repeat(64)).is_err());
        assert!(validate(&r.encode_to_vec(), "test", &"b".repeat(64)).is_err());
        let mut bytes = r.encode_to_vec();
        bytes.extend_from_slice(&[80, 1]);
        assert!(validate(&bytes, "test", &"a".repeat(64)).is_err());
        let mut history = r;
        history.action = 5;
        history.challenge_hash.clear();
        assert!(check(&history).is_ok());
    }
}
