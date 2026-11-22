//! Experimental adjacent-header verification for the equal-power public design.
//!
//! This verifies consensus commitments using the upstream verifier. It does not
//! establish the honesty of work, authenticate a downloaded network profile, or
//! implement network witness selection or account-state proofs. The separate
//! journal adds durable verification and retains conflicting signed headers.
//! A caller must acquire its initial checkpoint through a separately authenticated
//! trust path and fetch cross-checks from independently administered witnesses.

pub mod journal;
pub mod reference;
mod reference_cancel;
pub mod reference_funding;
pub mod reference_role;
pub mod reference_runtime;
pub mod reference_start;

use anyhow::{bail, ensure, Context, Result};
use std::{collections::BTreeSet, time::Duration};
use tendermint::{account, chain, Hash, Time};
use tendermint_light_client_verifier::{
    options::Options,
    types::{LightBlock, TrustThreshold},
    ProdVerifier, Verdict, Verifier,
};

pub use tendermint::block::Header as ConsensusHeader;
pub use tendermint_light_client_verifier::types::LightBlock as ConsensusLightBlock;

pub const MAX_LIGHT_BLOCK_BYTES: usize = 256 * 1024;
pub const MAX_VALIDATORS: usize = 64;

/// An explicit externally authenticated checkpoint, never inferred from an RPC
/// provider's first response. The chain ID alone does not identify a network.
#[derive(Clone, Debug)]
pub struct Checkpoint {
    pub chain_id: chain::Id,
    pub height: u64,
    pub block_hash: Hash,
}

/// The profile's reviewed trust window must fit its validator accountability and
/// evidence-retention policy. This module cannot establish operator independence.
#[derive(Clone, Copy, Debug)]
pub struct TrustPolicy {
    pub trusting_period: Duration,
    pub clock_drift: Duration,
}

/// A consensus-authenticated *complete* application root. No particular account,
/// reservation, receipt or model is authenticated without its state proof.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedStateRoot {
    pub state_height: u64,
    pub proof_header_height: u64,
    pub proof_header_hash: Hash,
    pub root: [u8; 32],
}

/// In-memory verification session. Constructing a new one is a trust decision;
/// production callers must not reset it to a peer-selected older checkpoint.
#[derive(Clone)]
pub struct FinalityVerifier {
    head: LightBlock,
    policy: Options,
    last_local_time: Time,
}

impl FinalityVerifier {
    pub fn from_checkpoint(
        checkpoint: &Checkpoint,
        block: LightBlock,
        policy: TrustPolicy,
        now: Time,
    ) -> Result<Self> {
        ensure!(
            !policy.trusting_period.is_zero() && policy.clock_drift < policy.trusting_period,
            "invalid trust window"
        );
        validate_shape(&block)?;
        ensure!(
            block.height().value() == checkpoint.height
                && block.signed_header.header.chain_id == checkpoint.chain_id
                && block.signed_header.header.hash() == checkpoint.block_hash,
            "checkpoint identity mismatch"
        );
        let options = Options {
            trust_threshold: TrustThreshold::ONE_THIRD,
            trusting_period: policy.trusting_period,
            clock_drift: policy.clock_drift,
        };
        let verifier = ProdVerifier::default();
        success(verifier.verify_validator_sets(&block.as_untrusted_state()))?;
        success(verifier.verify_commit(&block.as_untrusted_state()))?;
        success(verifier.check_header_is_from_past(&block.as_untrusted_state(), &options, now))?;
        ensure!(
            now < (block.time() + policy.trusting_period).context("trust expiry overflow")?,
            "checkpoint trust expired"
        );
        Ok(Self {
            head: block,
            policy: options,
            last_local_time: now,
        })
    }

    /// Verify exactly the next header, then update the in-memory checkpoint.
    /// Failure leaves it unchanged. There is deliberately no skipping or fallback
    /// that trusts a fresh committee advertised by a bootstrap or RPC server.
    pub fn advance(&mut self, block: LightBlock, now: Time) -> Result<VerifiedStateRoot> {
        validate_shape(&block)?;
        ensure!(now >= self.last_local_time, "local clock moved backwards");
        let expected = self
            .head
            .height()
            .value()
            .checked_add(1)
            .context("height overflow")?;
        ensure!(
            block.height().value() == expected,
            "expected adjacent header"
        );
        ensure!(
            block.signed_header.header.last_block_id.map(|id| id.hash)
                == Some(self.head.signed_header.header.hash()),
            "previous header hash mismatch"
        );
        success(ProdVerifier::default().verify_update_header(
            block.as_untrusted_state(),
            self.head.as_trusted_state(),
            &self.policy,
            now,
        ))?;
        let verified = state_root(&block)?;
        self.head = block;
        self.last_local_time = now;
        Ok(verified)
    }

    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            chain_id: self.head.signed_header.header.chain_id.clone(),
            height: self.head.height().value(),
            block_hash: self.head.signed_header.header.hash(),
        }
    }

    /// Match a locally reconstructed application root to the current verified
    /// header. ABCI state H is anchored by header H+1, not by commit H.
    pub fn verify_state_root(&self, height: u64, root: &[u8; 32]) -> Result<VerifiedStateRoot> {
        let verified = state_root(&self.head)?;
        ensure!(
            verified.state_height == height,
            "state/header height mismatch"
        );
        ensure!(&verified.root == root, "application root mismatch");
        Ok(verified)
    }
}

/// Bound serialized input before allocating upstream domain objects. Other
/// transports must enforce an equivalent byte cap before calling the typed API.
pub fn decode_light_block_json(bytes: &[u8]) -> Result<LightBlock> {
    ensure!(
        bytes.len() <= MAX_LIGHT_BLOCK_BYTES,
        "light block exceeds byte limit"
    );
    let block = serde_json::from_slice(bytes).context("invalid light block")?;
    validate_shape(&block)?;
    Ok(block)
}

fn state_root(block: &LightBlock) -> Result<VerifiedStateRoot> {
    Ok(VerifiedStateRoot {
        state_height: block
            .height()
            .value()
            .checked_sub(1)
            .context("invalid height")?,
        proof_header_height: block.height().value(),
        proof_header_hash: block.signed_header.header.hash(),
        root: block
            .signed_header
            .header
            .app_hash
            .as_bytes()
            .try_into()
            .context("expected 32-byte application root")?,
    })
}

fn validate_shape(block: &LightBlock) -> Result<()> {
    ensure!(
        block.height().value() > 0 && block.height().value() < i64::MAX as u64,
        "unsupported header height"
    );
    ensure!(
        block.signed_header.header.version.block == 11,
        "unsupported consensus block version"
    );
    ensure!(
        block.signed_header.commit.height == block.height(),
        "commit height mismatch"
    );
    ensure!(
        block.signed_header.header.app_hash.as_bytes().len() == 32,
        "expected 32-byte application root"
    );
    validate_validators(&block.validators)?;
    validate_validators(&block.next_validators)?;
    ensure!(
        block.signed_header.commit.signatures.len() == block.validators.validators.len(),
        "commit signature count mismatch"
    );
    Ok(())
}

fn validate_validators(set: &tendermint::validator::Set) -> Result<()> {
    ensure!(
        (4..=MAX_VALIDATORS).contains(&set.validators.len()),
        "validator count outside policy"
    );
    let mut addresses = BTreeSet::new();
    for validator in &set.validators {
        ensure!(
            validator.pub_key.ed25519().is_some(),
            "validator must use Ed25519"
        );
        let key_bytes: [u8; 32] = validator
            .pub_key
            .to_bytes()
            .try_into()
            .map_err(|_| anyhow::anyhow!("invalid validator key length"))?;
        let key =
            ed25519_dalek::VerifyingKey::from_bytes(&key_bytes).context("invalid validator key")?;
        ensure!(!key.is_weak(), "weak validator key");
        ensure!(
            validator.power.value() == 1,
            "validator power must equal one"
        );
        ensure!(
            validator.address == account::Id::from(validator.pub_key),
            "validator key/address mismatch"
        );
        ensure!(addresses.insert(validator.address), "duplicate validator");
    }
    ensure!(
        set.total_voting_power.value() == set.validators.len() as u64,
        "invalid total voting power"
    );
    ensure!(
        set.validators
            .windows(2)
            .all(|pair| pair[0].address < pair[1].address),
        "noncanonical validator order"
    );
    Ok(())
}

fn success(verdict: Verdict) -> Result<()> {
    match verdict {
        Verdict::Success => Ok(()),
        // Do not emit upstream error details containing signatures or peer input.
        Verdict::NotEnoughTrust(_) => bail!("insufficient validator trust"),
        Verdict::Invalid(_) => bail!("invalid consensus proof"),
    }
}

/// Experimental reference-work admission; does not start an ML worker.
pub mod work;
