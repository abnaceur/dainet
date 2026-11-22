//! Inclusion under versioned reference applications with explicit reservation rules. The expected root/height/genesis
//! MUST come from separately verified fresh consensus headers, never this proof.
use super::{Application, Commitment};
use crate::proof::{path, rebuild, Leaf};
use anyhow::{ensure, Context, Result};
use dainet_governance::wire::WorkPolicyApproval;
use dainet_settlement::{
    reference_funding::{Assignment, Funding, Reservation},
    wire::AccountState,
};
use prost::Message;
use sha2::Sha256;
use tendermint::merkle::MerkleHash;
const MAX_LEAF: usize = 24 * 1024;
pub const MAX_PROOF: usize = 26 * 1024;
const MAX_LEAVES: u32 = 4096 + 1024 + 1024 + 1024 + 2;
mod absence;
pub use absence::{verify_absence_for_rules, MAX_ABSENCE_PROOF};
/// Complete bounded current-slot index. Entries are discovery pointers, not
/// enabled-policy, model admission, runtime, or funding authority by themselves.
#[derive(Clone, PartialEq, Message)]
pub struct CatalogIndex {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, repeated, tag = "2")]
    pub entries: Vec<CatalogEntry>,
}
#[derive(Clone, PartialEq, Message)]
pub struct CatalogEntry {
    #[prost(bytes = "vec", tag = "1")]
    pub policy: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub assignment: Vec<u8>,
}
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
    for assignment in app.reservations().current_assignments() {
        if let Some(p) = app.governance().work_policy(&assignment.policy) {
            items.push(Leaf {
                kind: 3,
                key: p.policy_id.clone(),
                value: p.encode_to_vec(),
            });
        }
    }
    items.extend(
        app.reservations()
            .current_assignments()
            .map(|assignment| Leaf {
                kind: 4,
                key: assignment.policy.clone(),
                value: assignment.encode_to_vec(),
            }),
    );
    items.extend(
        app.reservations()
            .assignments()
            .map(|(id, assignment)| Leaf {
                kind: 5,
                key: id.clone(),
                value: assignment.encode_to_vec(),
            }),
    );
    items.extend(app.registries().map(|(id, registry)| Leaf {
        kind: 6,
        key: id.clone(),
        value: registry.encode_to_vec(),
    }));
    if app.version >= 9 {
        items.push(Leaf {
            kind: 7,
            key: app.genesis_id().to_vec(),
            value: CatalogIndex {
                version: 1,
                entries: app
                    .reservations()
                    .current_assignments()
                    .map(|a| CatalogEntry {
                        policy: a.policy.clone(),
                        assignment: a.id().expect("validated current assignment"),
                    })
                    .collect(),
            }
            .encode_to_vec(),
        });
    }
    items
}
impl Application {
    pub fn inclusion_proof(&self, kind: u32, key: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            self.version >= 2,
            "reference proofs require application v2 or newer"
        );
        ensure!(
            (1..=if self.version >= 9 {
                7
            } else if self.version >= 6 {
                6
            } else if self.version >= 5 {
                5
            } else {
                4
            })
                .contains(&kind)
                && key.len() == 32,
            "proof selector"
        );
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
    /// The reservation selects its immutable authority. Query callers supply an
    /// intent, never a replacement assignment chosen by the proof server.
    pub fn funded_assignment_proof(&self, intent: &[u8]) -> Result<Vec<u8>> {
        let funding = self
            .reservations()
            .reservations()
            .find(|(id, _)| id.as_slice() == intent)
            .and_then(|(_, r)| r.funding.as_ref())
            .context("funded reservation absent")?;
        if self.version >= 5 {
            self.inclusion_proof(5, &funding.assignment)
        } else {
            self.inclusion_proof(4, &self.assignment().policy)
        }
    }
    /// Original registry authority for an extant funded reservation. The caller
    /// supplies only the intent; neither the current assignment nor a peer's
    /// proposed registry may replace the funded digest.
    pub fn funded_registry_proof(&self, intent: &[u8]) -> Result<Vec<u8>> {
        ensure!(self.version >= 6, "funded registry requires application v6");
        let funding = self
            .reservations()
            .reservations()
            .find(|(id, _)| id.as_slice() == intent)
            .and_then(|(_, r)| r.funding.as_ref())
            .context("funded reservation absent")?;
        let assignment = self.reservations().assignment_for(&funding.assignment)?;
        self.inclusion_proof(6, &assignment.registry_policy)
    }
    /// Inclusion or authenticated absence, without changing the committed index.
    pub fn state_proof(&self, kind: u32, key: &[u8]) -> Result<Vec<u8>> {
        ensure!(matches!(kind, 1 | 2), "state proof selector");
        if leaves(self)
            .iter()
            .any(|leaf| leaf.kind == kind && leaf.key == key)
        {
            self.inclusion_proof(kind, key)
        } else {
            self.absence_proof(kind, key)
        }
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
    ensure!(matches!(rules, 1..=8), "unsupported reference rules");
    let p: Inclusion = crate::decode(bytes, MAX_PROOF)?;
    ensure!(
        p.total > 0
            && p.total <= MAX_LEAVES + if rules == 8 { 127 } else { 0 }
            && p.index < p.total
            && p.siblings.len() <= 13,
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
    if bytes.first() == Some(&8) {
        verify_absence_for_rules(bytes, genesis, height, root, 1, key, rules)?;
        return Ok(AccountState {
            totals: None,
            key: key.to_vec(),
            available: 0,
            sequence: 0,
        });
    }
    verify_present_account_for_rules(bytes, genesis, height, root, key, rules)
}

/// Inclusion only. An absent retired account cannot establish its old sequence.
pub fn verify_present_account_for_rules(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    key: &[u8],
    rules: u32,
) -> Result<AccountState> {
    let leaf = verified(bytes, genesis, height, root, 1, key, rules)?;
    let value: AccountState = crate::decode(&leaf.value, 256)?;
    if let Some(totals) = &value.totals {
        totals.validate(value.available)?;
    }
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
    value.validate_for_rules(rules)?;
    ensure!(value.policy == key, "assignment mismatch");
    Ok(value)
}

/// Authenticate historical authority for an existing hold. This must never be
/// used in place of the current-assignment proof for new funding.
pub fn verify_funded_assignment_for_rules(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    funding: &Funding,
    rules: u32,
) -> Result<Assignment> {
    let value = if rules >= 4 {
        let leaf = verified(bytes, genesis, height, root, 5, &funding.assignment, rules)?;
        crate::decode::<Assignment>(&leaf.value, MAX_LEAF)?
    } else {
        let policy = funding
            .lines
            .first()
            .and_then(|r| r.terms.as_ref())
            .context("funding has no policy")?;
        verify_assignment_for_rules(bytes, genesis, height, root, &policy.policy, rules)?
    };
    value.validate_for_rules(rules)?;
    ensure!(
        value.genesis == genesis && funding.genesis == genesis && value.id()? == funding.assignment,
        "funded assignment scope mismatch"
    );
    Ok(value)
}

/// Registry authority is useful only when the caller separately authenticates
/// the current assignment and matches its registry_policy digest.
pub fn verify_registry_for_rules(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    key: &[u8],
    rules: u32,
) -> Result<dainet_registry::governed::GovernedPolicy> {
    ensure!(rules >= 5, "registry proofs require rules v5");
    let leaf = verified(bytes, genesis, height, root, 6, key, rules)?;
    let value = dainet_registry::governed::GovernedPolicy::parse(&leaf.value)?;
    ensure!(value.digest()? == key, "registry policy digest mismatch");
    Ok(value)
}

/// Verify the complete current-slot index against an independently authenticated
/// root. Each selected assignment, policy and registry still needs its own proof.
pub fn verify_catalog_for_rules(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    rules: u32,
) -> Result<CatalogIndex> {
    ensure!(rules == 8, "catalog requires explicit rules 8");
    let leaf = verified(bytes, genesis, height, root, 7, genesis, rules)?;
    let index: CatalogIndex = crate::decode(&leaf.value, MAX_LEAF)?;
    ensure!(
        index.version == 1 && (1..=64).contains(&index.entries.len()),
        "catalog index version/bound"
    );
    let mut previous: Option<&Vec<u8>> = None;
    for entry in &index.entries {
        ensure!(
            [&entry.policy, &entry.assignment]
                .iter()
                .all(|v| v.len() == 32 && v.iter().any(|b| *b != 0))
                && previous.is_none_or(|p| p < &entry.policy),
            "catalog slot scope/order"
        );
        previous = Some(&entry.policy);
    }
    Ok(index)
}
