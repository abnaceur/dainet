//! Inclusion under reference application v2/v3/v4 with explicit reservation rules. The expected root/height/genesis
//! MUST come from separately verified fresh consensus headers, never this proof.
use super::{Application, Commitment};
use crate::proof::{path, rebuild, Leaf};
use anyhow::{ensure, Context, Result};
use dainet_governance::wire::WorkPolicyApproval;
use dainet_settlement::{
    reference_funding::{Assignment, Reservation},
    wire::AccountState,
};
use prost::Message;
use sha2::Sha256;
use tendermint::merkle::MerkleHash;
const MAX_LEAF: usize = 24 * 1024;
pub const MAX_PROOF: usize = 26 * 1024;
const MAX_LEAVES: u32 = 4096 + 1024 + 2;
#[derive(Clone, PartialEq, Message)]
struct Inclusion {
    #[prost(message, optional, tag = "1")]
    commitment: Option<Commitment>,
    #[prost(message, optional, tag = "2")]
    leaf: Option<Leaf>,
    #[prost(uint32, tag = "3")]
    total: u32,
    #[prost(uint32, tag = "4")]
    index: u32,
    #[prost(bytes = "vec", repeated, tag = "5")]
    siblings: Vec<Vec<u8>>,
}
pub(super) fn leaves(app: &Application) -> Vec<Leaf> {
    let mut items: Vec<_> = app
        .reservations()
        .accounts()
        .map(|a| Leaf {
            kind: 1,
            key: a.key.clone(),
            value: a.encode_to_vec(),
        })
        .chain(app.reservations().reservations().map(|(id, r)| Leaf {
            kind: 2,
            key: id.clone(),
            value: r.encode_to_vec(),
        }))
        .collect();
    if let Some(p) = app.governance().work_policy(&app.assignment().policy) {
        items.push(Leaf {
            kind: 3,
            key: p.policy_id.clone(),
            value: p.encode_to_vec(),
        });
    }
    items.push(Leaf {
        kind: 4,
        key: app.assignment().policy.clone(),
        value: app.assignment().encode_to_vec(),
    });
    items
}
impl Application {
    pub fn inclusion_proof(&self, kind: u32, key: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            self.version >= 2,
            "reference proofs require application v2 or newer"
        );
        ensure!((1..=4).contains(&kind) && key.len() == 32, "proof selector");
        let items = leaves(self);
        let index = items
            .iter()
            .position(|l| l.kind == kind && l.key == key)
            .context("object absent; no absence proof")?;
        ensure!(items[index].value.len() <= MAX_LEAF, "leaf bound");
        let mut siblings = vec![];
        path(&items, index, &mut siblings);
        let encoded = Inclusion {
            commitment: Some(self.commitment()),
            leaf: Some(items[index].clone()),
            total: items.len() as u32,
            index: index as u32,
            siblings,
        }
        .encode_to_vec();
        ensure!(encoded.len() <= MAX_PROOF, "proof bound");
        Ok(encoded)
    }
}
fn verified(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    kind: u32,
    key: &[u8],
    rules: u32,
) -> Result<Leaf> {
    ensure!(matches!(rules, 1 | 2 | 3), "unsupported reference rules");
    let p: Inclusion = crate::decode(bytes, MAX_PROOF)?;
    ensure!(
        p.total > 0 && p.total <= MAX_LEAVES && p.index < p.total && p.siblings.len() <= 13,
        "proof shape"
    );
    let c = p.commitment.context("missing commitment")?;
    ensure!(
        c.genesis == genesis
            && c.height == height
            && c.rules == rules
            && c.proof_version == 1
            && c.proof_count == p.total
            && c.proof_index.len() == 32
            && c.governance.len() == 32
            && c.reservations.len() == 32,
        "proof scope/version"
    );
    ensure!(
        &blake3::derive_key(
            "dainet/experimental-governed-reference/state/v1",
            &c.encode_to_vec()
        ) == root,
        "unverified commitment"
    );
    let leaf = p.leaf.context("missing leaf")?;
    ensure!(
        key.len() == 32 && leaf.key == key && leaf.kind == kind && leaf.value.len() <= MAX_LEAF,
        "object scope"
    );
    let hash = rebuild(
        Sha256::default().leaf_hash(&leaf.encode_to_vec()),
        p.index as usize,
        p.total as usize,
        &p.siblings,
    )?;
    ensure!(hash.as_slice() == c.proof_index, "invalid inclusion path");
    Ok(leaf)
}
pub fn verify_account(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    key: &[u8],
) -> Result<AccountState> {
    verify_account_for_rules(bytes, genesis, height, root, key, 1)
}
pub fn verify_account_for_rules(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    key: &[u8],
    rules: u32,
) -> Result<AccountState> {
    let leaf = verified(bytes, genesis, height, root, 1, key, rules)?;
    let value: AccountState = crate::decode(&leaf.value, 128)?;
    ensure!(value.key == key, "account mismatch");
    Ok(value)
}
pub fn verify_reservation(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    key: &[u8],
) -> Result<Reservation> {
    verify_reservation_for_rules(bytes, genesis, height, root, key, 1)
}
pub fn verify_reservation_for_rules(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    key: &[u8],
    rules: u32,
) -> Result<Reservation> {
    let leaf = verified(bytes, genesis, height, root, 2, key, rules)?;
    let value: Reservation = crate::decode(&leaf.value, MAX_LEAF)?;
    ensure!(
        value.funding.as_ref().is_some_and(|f| f.intent == key),
        "reservation mismatch"
    );
    Ok(value)
}
pub fn verify_policy(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    key: &[u8],
) -> Result<WorkPolicyApproval> {
    verify_policy_for_rules(bytes, genesis, height, root, key, 1)
}
pub fn verify_policy_for_rules(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    key: &[u8],
    rules: u32,
) -> Result<WorkPolicyApproval> {
    let leaf = verified(bytes, genesis, height, root, 3, key, rules)?;
    let value: WorkPolicyApproval = crate::decode(&leaf.value, 256)?;
    ensure!(value.policy_id == key, "policy mismatch");
    Ok(value)
}
pub fn verify_assignment(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    key: &[u8],
) -> Result<Assignment> {
    verify_assignment_for_rules(bytes, genesis, height, root, key, 1)
}
pub fn verify_assignment_for_rules(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    key: &[u8],
    rules: u32,
) -> Result<Assignment> {
    let leaf = verified(bytes, genesis, height, root, 4, key, rules)?;
    let value: Assignment = crate::decode(&leaf.value, MAX_LEAF)?;
    value.validate()?;
    ensure!(value.policy == key, "assignment mismatch");
    Ok(value)
}
