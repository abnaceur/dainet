//! Bounded account/hold inclusion proofs for combined genesis versions 3 and 4.
//! Expected roots must come from separately verified fresh consensus headers.
use crate::{Application, Commitment};
use anyhow::{ensure, Context, Result};
use dainet_settlement::{
    wire::{AccountState, HoldState},
    Settlement, MAX_ACCOUNTS, MAX_HOLDS,
};
use prost::Message;
use sha2::Sha256;
use tendermint::merkle::{simple_hash_from_byte_vectors, MerkleHash};

pub const MAX_PROOF_BYTES: usize = 300 * 1024;
const MAX_LEAF_BYTES: usize = 256 * 1024;
const MAX_LEAVES: usize = MAX_ACCOUNTS + MAX_HOLDS;
#[derive(Clone, PartialEq, Message)]
pub struct Leaf {
    #[prost(uint32, tag = "1")]
    pub kind: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub key: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub value: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Inclusion {
    #[prost(message, optional, tag = "1")]
    pub commitment: Option<Commitment>,
    #[prost(message, optional, tag = "2")]
    pub leaf: Option<Leaf>,
    #[prost(uint32, tag = "3")]
    pub total: u32,
    #[prost(uint32, tag = "4")]
    pub index: u32,
    #[prost(bytes = "vec", repeated, tag = "5")]
    pub siblings: Vec<Vec<u8>>,
}
fn leaves(s: &Settlement) -> Vec<Leaf> {
    s.account_states()
        .map(|a| Leaf {
            kind: 1,
            key: a.key.clone(),
            value: a.encode_to_vec(),
        })
        .chain(s.hold_states().map(|(id, h)| Leaf {
            kind: 2,
            key: id.clone(),
            value: h.encode_to_vec(),
        }))
        .collect()
}
pub(crate) fn tree(items: &[Leaf]) -> [u8; 32] {
    simple_hash_from_byte_vectors::<Sha256>(
        &items.iter().map(Message::encode_to_vec).collect::<Vec<_>>(),
    )
}
pub(crate) fn index_root(s: &Settlement) -> Vec<u8> {
    tree(&leaves(s)).to_vec()
}
pub(crate) fn path(items: &[Leaf], index: usize, out: &mut Vec<Vec<u8>>) {
    if items.len() <= 1 {
        return;
    }
    let split = items.len().next_power_of_two() / 2;
    if index < split {
        path(&items[..split], index, out);
        out.push(tree(&items[split..]).to_vec());
    } else {
        path(&items[split..], index - split, out);
        out.push(tree(&items[..split]).to_vec());
    }
}
impl Application {
    pub fn inclusion_proof(&self, kind: u32, key: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            self.version >= 3,
            "inclusion proofs require combined genesis version 3 or 4"
        );
        ensure!(
            (kind == 1 || kind == 2) && key.len() == 32,
            "unsupported proof selector"
        );
        let items = leaves(self.settlement());
        let index = items
            .iter()
            .position(|l| l.kind == kind && l.key == key)
            .context("object absent; no absence proof provided")?;
        ensure!(
            items[index].value.len() <= MAX_LEAF_BYTES,
            "object exceeds proof bound"
        );
        let mut siblings = Vec::new();
        path(&items, index, &mut siblings);
        let proof = Inclusion {
            commitment: Some(self.commitment()),
            leaf: Some(items[index].clone()),
            total: items.len() as u32,
            index: index as u32,
            siblings,
        }
        .encode_to_vec();
        ensure!(proof.len() <= MAX_PROOF_BYTES, "proof size limit");
        Ok(proof)
    }
}
pub(crate) fn rebuild(
    leaf: [u8; 32],
    index: usize,
    total: usize,
    siblings: &[Vec<u8>],
) -> Result<[u8; 32]> {
    if total == 1 {
        ensure!(index == 0 && siblings.is_empty(), "extra proof path");
        return Ok(leaf);
    }
    let (sibling, rest) = siblings.split_last().context("truncated proof path")?;
    let sibling: [u8; 32] = sibling.as_slice().try_into().context("proof hash length")?;
    let split = total.next_power_of_two() / 2;
    let mut h = Sha256::default();
    Ok(if index < split {
        h.inner_hash(rebuild(leaf, index, split, rest)?, sibling)
    } else {
        h.inner_hash(sibling, rebuild(leaf, index - split, total - split, rest)?)
    })
}
fn verified_leaf(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    kind: u32,
    key: &[u8],
) -> Result<Leaf> {
    let p: Inclusion = crate::decode(bytes, MAX_PROOF_BYTES)?;
    ensure!(
        p.total > 0
            && p.total as usize <= MAX_LEAVES
            && p.index < p.total
            && p.siblings.len() <= 13,
        "proof shape bounds"
    );
    let c = p.commitment.context("missing application commitment")?;
    ensure!(
        c.genesis == genesis
            && c.height == height
            && c.governance.len() == 32
            && c.settlement.len() == 32
            && c.proof_index.len() == 32
            && c.proof_count == p.total
            && matches!(c.settlement_rules, 0 | 2),
        "proof state scope"
    );
    ensure!(
        &blake3::derive_key(
            "dainet/draft-public-application/state/v1",
            &c.encode_to_vec()
        ) == root,
        "unverified application commitment"
    );
    let leaf = p.leaf.context("missing proof leaf")?;
    ensure!(
        key.len() == 32
            && leaf.kind == kind
            && leaf.key == key
            && leaf.value.len() <= MAX_LEAF_BYTES,
        "proof object scope"
    );
    let mut h = Sha256::default();
    let calculated = rebuild(
        h.leaf_hash(&leaf.encode_to_vec()),
        p.index as usize,
        p.total as usize,
        &p.siblings,
    )?;
    ensure!(
        calculated.as_slice() == c.proof_index,
        "invalid inclusion path"
    );
    Ok(leaf)
}
pub fn verify_account(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    key: &[u8],
) -> Result<AccountState> {
    let leaf = verified_leaf(bytes, genesis, height, root, 1, key)?;
    let account: AccountState = crate::decode(&leaf.value, 128)?;
    ensure!(
        account.totals.is_none(),
        "legacy application account totals"
    );
    ensure!(account.key == key, "account key mismatch");
    Ok(account)
}
pub fn verify_hold(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    intent: &[u8],
) -> Result<HoldState> {
    let leaf = verified_leaf(bytes, genesis, height, root, 2, intent)?;
    let hold: HoldState = crate::decode(&leaf.value, MAX_LEAF_BYTES)?;
    ensure!(
        hold.terms.as_ref().is_some_and(|t| t.intent == intent),
        "hold intent mismatch"
    );
    Ok(hold)
}

/// Require an explicit execution rule set in the authenticated application root.
/// Expected roots still require separate consensus/freshness verification.
pub fn verify_hold_for_rules(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    intent: &[u8],
    rules: u32,
) -> Result<HoldState> {
    ensure!(matches!(rules, 0 | 2), "unsupported settlement rules");
    let inclusion: Inclusion = crate::decode(bytes, MAX_PROOF_BYTES)?;
    ensure!(
        inclusion
            .commitment
            .as_ref()
            .is_some_and(|c| c.settlement_rules == rules),
        "hold uses incompatible settlement rules"
    );
    verify_hold(bytes, genesis, height, root, intent)
}
/// Verify the exact locally selected start under ordered rules. This function
/// does not generate a nonce, establish finality, or grant runtime authority.
pub fn verify_started_hold(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    expected: &dainet_settlement::wire::Start,
    provider: &[u8],
) -> Result<HoldState> {
    ensure!(
        expected.nonce.len() == 32 && expected.nonce.iter().any(|v| *v != 0),
        "invalid expected start challenge"
    );
    let proposed = expected
        .line
        .as_ref()
        .context("missing expected start line")?;
    ensure!(
        provider.len() == 32 && proposed.payee == provider,
        "wrong start provider"
    );
    let hold = verify_hold_for_rules(bytes, genesis, height, root, &expected.intent, 2)?;
    let terms = hold.terms.as_ref().context("missing started hold terms")?;
    ensure!(
        !hold.closed
            && hold.lines.len() == 1
            && terms.claim_deadline == expected.claim_deadline
            && height <= terms.claim_deadline
            && hold.remaining > 0,
        "started hold unavailable or late"
    );
    let line = &hold.lines[0];
    ensure!(
        line.terms.as_ref() == Some(proposed)
            && line.pending.is_none()
            && line.settled_units == 0
            && line.rejected_attestations.is_empty(),
        "started line differs or used"
    );
    let start = line.started.as_ref().context("start not committed")?;
    ensure!(
        start.nonce == expected.nonce && start.height > 0 && start.height <= height,
        "start challenge or height mismatch"
    );
    Ok(hold)
}
