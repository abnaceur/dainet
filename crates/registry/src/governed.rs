//! Canonical public policy bytes. Authority must come from a separately verified
//! assignment; decoding this description never enables local validation.
use crate::{Policy, Result};
use anyhow::{ensure, Context};
use prost::Message;

pub const MAX_POLICY_BYTES: usize = 2048;

#[derive(Clone, PartialEq, Message)]
pub struct GovernedPolicy {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(string, tag = "2")]
    pub network: String,
    #[prost(bytes = "vec", repeated, tag = "3")]
    pub proposers: Vec<Vec<u8>>,
    #[prost(bytes = "vec", repeated, tag = "4")]
    pub validators: Vec<Vec<u8>>,
    #[prost(uint32, tag = "5")]
    pub quorum: u32,
}

impl GovernedPolicy {
    pub fn from_policy(policy: &Policy) -> Result<Self> {
        policy.validate()?;
        let keys = |ids: &[String]| -> Result<Vec<Vec<u8>>> {
            let mut keys = ids
                .iter()
                .map(|id| crate::public(id).map(|key| key.to_vec()))
                .collect::<Result<Vec<_>>>()?;
            keys.sort();
            Ok(keys)
        };
        let value = Self {
            version: 1,
            network: policy.network.clone(),
            proposers: keys(&policy.proposers)?,
            validators: keys(&policy.validators)?,
            quorum: policy.quorum,
        };
        value.policy()?;
        Ok(value)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(
            !bytes.is_empty() && bytes.len() <= MAX_POLICY_BYTES,
            "registry policy size"
        );
        let value = Self::decode(bytes)?;
        ensure!(
            value.encode_to_vec() == bytes,
            "noncanonical registry policy"
        );
        value.policy()?;
        Ok(value)
    }

    pub fn policy(&self) -> Result<Policy> {
        ensure!(
            self.version == 1 && self.encoded_len() <= MAX_POLICY_BYTES,
            "registry policy version/size"
        );
        for keys in [&self.proposers, &self.validators] {
            ensure!(
                keys.iter().all(|key| key.len() == 32)
                    && keys.windows(2).all(|pair| pair[0] < pair[1]),
                "registry policy keys must be sorted and unique"
            );
        }
        let policy = Policy {
            network: self.network.clone(),
            proposers: self.proposers.iter().map(|key| crate::node(key)).collect(),
            validators: self.validators.iter().map(|key| crate::node(key)).collect(),
            quorum: self.quorum,
            allow_validation: false,
        };
        policy.validate()?;
        Ok(policy)
    }

    /// The existing registry content ID, without its textual prefix.
    pub fn digest(&self) -> Result<Vec<u8>> {
        let id = self.policy()?.id()?;
        Ok(hex::decode(
            id.strip_prefix("blake3:").context("registry policy ID")?,
        )?)
    }
}
