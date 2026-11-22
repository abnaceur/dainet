//! Absence is established by authenticated adjacent positions, not omission.
use super::*;

pub const MAX_ABSENCE_PROOF: usize = 2 * MAX_PROOF + 128;

// Tag 1 is a varint version, distinct from Inclusion's length-delimited tag 1.
#[derive(Clone, PartialEq, Message)]
struct Absence {
    #[prost(uint32, tag = "1")]
    version: u32,
    #[prost(uint32, tag = "2")]
    kind: u32,
    #[prost(bytes = "vec", tag = "3")]
    key: Vec<u8>,
    #[prost(message, optional, tag = "4")]
    left: Option<Inclusion>,
    #[prost(message, optional, tag = "5")]
    right: Option<Inclusion>,
}

impl Application {
    pub fn absence_proof(&self, kind: u32, key: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            self.version >= 2 && matches!(kind, 1 | 2) && key.len() == 32,
            "absence selector"
        );
        let items = leaves(self);
        // This order is part of the existing v1 proof index construction.
        ensure!(
            items
                .windows(2)
                .all(|w| (w[0].kind, &w[0].key) < (w[1].kind, &w[1].key)),
            "unordered proof index"
        );
        let index = items.partition_point(|leaf| (leaf.kind, leaf.key.as_slice()) < (kind, key));
        ensure!(
            !items
                .get(index)
                .is_some_and(|leaf| leaf.kind == kind && leaf.key == key),
            "object is present"
        );
        let neighbor = |index: usize| -> Result<Inclusion> {
            let leaf = &items[index];
            crate::decode(&self.inclusion_proof(leaf.kind, &leaf.key)?, MAX_PROOF)
        };
        let proof = Absence {
            version: 1,
            kind,
            key: key.to_vec(),
            left: index.checked_sub(1).map(neighbor).transpose()?,
            right: (index < items.len()).then(|| neighbor(index)).transpose()?,
        }
        .encode_to_vec();
        ensure!(proof.len() <= MAX_ABSENCE_PROOF, "absence proof size");
        Ok(proof)
    }
}

pub fn verify_absence_for_rules(
    bytes: &[u8],
    genesis: &[u8; 32],
    height: u64,
    root: &[u8; 32],
    kind: u32,
    key: &[u8],
    rules: u32,
) -> Result<()> {
    let proof: Absence = crate::decode(bytes, MAX_ABSENCE_PROOF)?;
    ensure!(
        proof.version == 1
            && matches!(kind, 1 | 2)
            && key.len() == 32
            && proof.kind == kind
            && proof.key == key,
        "absence scope"
    );
    let verify_neighbor = |value: &Inclusion| -> Result<Leaf> {
        let leaf = value.leaf.as_ref().context("absence neighbor missing")?;
        ensure!(
            (1..=if rules >= 8 {
                7
            } else if rules >= 5 {
                6
            } else if rules == 4 {
                5
            } else {
                4
            })
                .contains(&leaf.kind)
                && leaf.key.len() == 32,
            "neighbor selector"
        );
        verified(
            &value.encode_to_vec(),
            genesis,
            height,
            root,
            leaf.kind,
            &leaf.key,
            rules,
        )
    };
    if let Some(left) = &proof.left {
        let leaf = verify_neighbor(left)?;
        ensure!(
            (leaf.kind, leaf.key.as_slice()) < (kind, key),
            "left neighbor does not precede key"
        );
    }
    if let Some(right) = &proof.right {
        let leaf = verify_neighbor(right)?;
        ensure!(
            (kind, key) < (leaf.kind, leaf.key.as_slice()),
            "right neighbor does not follow key"
        );
    }
    match (&proof.left, &proof.right) {
        (Some(left), Some(right)) => ensure!(
            left.total == right.total && left.index.checked_add(1) == Some(right.index),
            "absence neighbors are not adjacent"
        ),
        (None, Some(right)) => ensure!(right.index == 0, "missing left neighbor"),
        (Some(left), None) => ensure!(
            left.index.checked_add(1) == Some(left.total),
            "missing right neighbor"
        ),
        (None, None) => anyhow::bail!("empty absence proof"),
    }
    Ok(())
}
