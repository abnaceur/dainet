//! Versioned governed reference state: ordered role controls, funded decisions,
//! assignment history (v5), and exact registry policy history (v6). Public client
//! selection is independently pinned; adding rules does not deploy them.
pub mod proof;
use crate::{
    decode, OrderedBlock, Outcome, Transaction, MAX_BLOCK_BYTES, MAX_GENESIS_BYTES,
    MAX_TRANSACTIONS, MAX_TRANSACTION_BYTES,
};
use anyhow::{ensure, Context, Result};
use dainet_governance::{wire as g, Governance};
use dainet_registry::governed::GovernedPolicy;
use dainet_settlement::{
    reference_funding::{operation, Assignment, Operation, ReservationBook, ReservationGenesis},
    wire as s,
};
use prost::Message;
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Message)]
pub struct Genesis {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub network: Vec<u8>,
    #[prost(message, optional, tag = "3")]
    pub governance: Option<g::Genesis>,
    #[prost(message, optional, tag = "4")]
    pub reservations: Option<ReservationGenesis>,
    #[prost(message, optional, tag = "5")]
    pub registry: Option<GovernedPolicy>,
}
#[derive(Clone, PartialEq, Message)]
struct Commitment {
    #[prost(bytes = "vec", tag = "1")]
    genesis: Vec<u8>,
    #[prost(uint64, tag = "2")]
    height: u64,
    #[prost(bytes = "vec", tag = "3")]
    governance: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    reservations: Vec<u8>,
    /// Explicit versioned reservation/settlement rules. This is not itself a
    /// runtime authorization or finality proof.
    #[prost(uint32, tag = "5")]
    rules: u32,
    #[prost(bytes = "vec", tag = "6")]
    proof_index: Vec<u8>,
    #[prost(uint32, tag = "7")]
    proof_count: u32,
    #[prost(uint32, tag = "8")]
    proof_version: u32,
}
#[derive(Clone, PartialEq, Message)]
struct LocalCheckpoint {
    #[prost(uint32, tag = "1")]
    version: u32,
    #[prost(bytes = "vec", tag = "2")]
    commitment: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    governance: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    reservations: Vec<u8>,
    #[prost(message, repeated, tag = "5")]
    registries: Vec<GovernedPolicy>,
}
#[derive(Clone)]
pub struct Application {
    id: Vec<u8>,
    version: u32,
    governance: Governance,
    reservations: ReservationBook,
    assignment: Assignment,
    registries: BTreeMap<Vec<u8>, GovernedPolicy>,
    registry_network: String,
}
impl Application {
    pub fn from_genesis(bytes: &[u8]) -> Result<Self> {
        let genesis: Genesis = decode(bytes, MAX_GENESIS_BYTES)?;
        ensure!(
            matches!(genesis.version, 1..=10)
                && genesis.network.len() == 32
                && genesis.network.iter().any(|b| *b != 0),
            "invalid reference application genesis"
        );
        let mut g = genesis.governance.context("missing governance")?;
        let mut r = genesis.reservations.context("missing reservations")?;
        let assignment = r.assignment.as_mut().context("missing assignment")?;
        let reservation_rules = match genesis.version {
            9 | 10 => 8,
            8 => 7,
            7 => 6,
            6 => 5,
            5 => 4,
            4 => 3,
            3 => 2,
            _ => 1,
        };
        ensure!(
            g.version == 2
                && r.version == reservation_rules
                && g.network == genesis.network
                && assignment.genesis == genesis.network,
            "component rules/network mismatch"
        );
        assignment.validate_for_rules(reservation_rules)?;
        let registries = if genesis.version >= 6 {
            let registry = genesis.registry.context("missing genesis registry")?;
            let digest = registry.digest()?;
            ensure!(
                digest == assignment.registry_policy,
                "genesis registry scope"
            );
            BTreeMap::from([(digest, registry)])
        } else {
            ensure!(
                genesis.registry.is_none(),
                "registry requires application v6"
            );
            BTreeMap::new()
        };
        let id =
            blake3::derive_key("dainet/experimental-governed-reference/genesis/v1", bytes).to_vec();
        g.network = id.clone();
        assignment.genesis = id.clone();
        let assignment = assignment.clone();
        let registry_network = registries
            .values()
            .next()
            .map(|p| p.network.clone())
            .unwrap_or_default();
        let mut reservations = ReservationBook::from_genesis(&r.encode_to_vec())?;
        if genesis.version == 10 {
            reservations.enable_account_totals_at_genesis()?;
        }
        Ok(Self {
            id,
            version: genesis.version,
            governance: Governance::from_genesis(&g.encode_to_vec())?,
            reservations,
            assignment,
            registries,
            registry_network,
        })
    }
    pub fn genesis_id(&self) -> &[u8] {
        &self.id
    }
    pub fn height(&self) -> u64 {
        self.governance.height()
    }
    pub fn governance(&self) -> &Governance {
        &self.governance
    }
    pub fn reservations(&self) -> &ReservationBook {
        &self.reservations
    }
    pub fn assignment(&self) -> &Assignment {
        &self.assignment
    }
    pub fn registries(&self) -> impl Iterator<Item = (&Vec<u8>, &GovernedPolicy)> {
        self.registries.iter()
    }
    pub fn registry(&self) -> Option<&GovernedPolicy> {
        self.registries.get(&self.assignment.registry_policy)
    }
    pub fn policy_admits_new_work(&self) -> bool {
        self.policy_admits_new_work_for(&self.assignment.policy)
    }
    pub fn policy_admits_new_work_for(&self, policy: &[u8]) -> bool {
        let Ok(assignment) = self.reservations.current_assignment_for(policy) else {
            return false;
        };
        self.governance.work_policy(policy).is_some_and(|p| {
            (self.version < 6 || self.registries.contains_key(&assignment.registry_policy))
                && p.enabled
                && assignment.id().is_ok_and(|id| p.specification_root == id)
        })
    }
    fn admits_catalog_funding(&self, bytes: &[u8]) -> bool {
        let Ok(op) = decode::<Operation>(
            bytes,
            dainet_settlement::reference_funding::MAX_FUNDING_BYTES,
        ) else {
            return false;
        };
        let Some(operation::Action::Fund(bytes)) = op.action else {
            return false;
        };
        let Ok(envelope) = decode::<dainet_settlement::reference_funding::SignedFunding>(
            &bytes,
            dainet_settlement::reference_funding::MAX_FUNDING_BYTES,
        ) else {
            return false;
        };
        let Some(funding) = envelope.funding else {
            return false;
        };
        let Ok(assignment) = self.reservations.assignment_for(&funding.assignment) else {
            return false;
        };
        self.policy_admits_new_work_for(&assignment.policy)
            && self
                .reservations
                .current_assignment_for(&assignment.policy)
                .is_ok_and(|current| current == assignment)
    }
    fn rules(&self) -> u32 {
        match self.version {
            9 | 10 => 8,
            8 => 7,
            7 => 6,
            6 => 5,
            5 => 4,
            4 => 3,
            3 => 2,
            _ => 1,
        }
    }
    fn commitment(&self) -> Commitment {
        let items = if self.version >= 2 {
            proof::leaves(self)
        } else {
            vec![]
        };
        Commitment {
            genesis: self.id.clone(),
            height: self.height(),
            governance: self.governance.state_root(),
            reservations: self.reservations.state_root(),
            rules: self.rules(),
            proof_index: if self.version >= 2 {
                crate::proof::tree(&items).to_vec()
            } else {
                vec![]
            },
            proof_count: items.len() as u32,
            proof_version: if self.version >= 2 { 1 } else { 0 },
        }
    }
    pub fn state_root(&self) -> Vec<u8> {
        let c = self.commitment();
        blake3::derive_key(
            "dainet/experimental-governed-reference/state/v1",
            &c.encode_to_vec(),
        )
        .to_vec()
    }
    /// Local journal storage only. Importing this is never network authorization.
    pub fn local_checkpoint(&self) -> Vec<u8> {
        LocalCheckpoint {
            version: 1,
            commitment: self.commitment().encode_to_vec(),
            governance: self.governance.local_checkpoint(),
            reservations: self.reservations.local_checkpoint(),
            registries: self.registries.values().cloned().collect(),
        }
        .encode_to_vec()
    }
    pub fn restore_local_checkpoint(genesis: &[u8], bytes: &[u8], expected: &[u8]) -> Result<Self> {
        let checkpoint: LocalCheckpoint = decode(bytes, 64 * 1024 * 1024)?;
        ensure!(
            checkpoint.version == 1
                && expected.len() == 32
                && checkpoint.registries.len() <= 1024
                && blake3::derive_key(
                    "dainet/experimental-governed-reference/state/v1",
                    &checkpoint.commitment
                ) == expected,
            "application checkpoint commitment/version/bounds"
        );
        let commitment: Commitment = decode(&checkpoint.commitment, 4096)?;
        let mut next = Self::from_genesis(genesis)?;
        ensure!(
            commitment.genesis == next.id && commitment.rules == next.rules(),
            "application checkpoint genesis/rules"
        );
        next.governance = next
            .governance
            .restore_local_checkpoint(&checkpoint.governance, &commitment.governance)?;
        next.reservations = next
            .reservations
            .restore_local_checkpoint(&checkpoint.reservations, &commitment.reservations)?;
        next.assignment = next.reservations.assignment().clone();
        next.registries.clear();
        for registry in checkpoint.registries {
            next.registries.insert(registry.digest()?, registry);
        }
        ensure!(
            next.height() == next.reservations.height()
                && next.state_root() == expected
                && next.local_checkpoint() == bytes,
            "application checkpoint state mismatch"
        );
        Ok(next)
    }
    fn publish_assignment(&mut self, bytes: &[u8]) -> Result<()> {
        ensure!(
            self.version >= 5,
            "assignment publication requires application v5 or newer"
        );
        let assignment: Assignment = decode(bytes, 2048)?;
        let policy = self
            .governance
            .work_policy(&assignment.policy)
            .context("assignment lacks governed policy")?;
        ensure!(
            policy.enabled && policy.specification_root == assignment.id()?,
            "assignment lacks active exact governance approval"
        );
        self.reservations.activate_assignment(assignment.clone())?;
        self.assignment = self.reservations.assignment().clone();
        Ok(())
    }
    fn publish_registry(&mut self, bytes: &[u8]) -> Result<()> {
        ensure!(
            self.version >= 6,
            "registry publication requires application v6"
        );
        let registry = GovernedPolicy::parse(bytes)?;
        let digest = registry.digest()?;
        ensure!(
            self.reservations.current_assignments().any(|assignment| {
                assignment.registry_policy == digest
                    && self
                        .governance
                        .work_policy(&assignment.policy)
                        .is_some_and(|approval| {
                            approval.enabled
                                && assignment
                                    .id()
                                    .is_ok_and(|id| approval.specification_root == id)
                        })
            }),
            "registry lacks active exact assignment approval"
        );
        ensure!(
            registry.network == self.registry_network,
            "registry network mismatch"
        );
        if let Some(previous) = self.registries.get(&digest) {
            ensure!(previous == &registry, "registry history conflict");
        } else {
            ensure!(self.registries.len() < 1024, "registry history bound");
            self.registries.insert(digest, registry);
        }
        Ok(())
    }
    /// Caller must supply quorum-approved ordering. Governance activation is
    /// applied before this height's reservation admission. Retirement therefore
    /// cannot be bypassed by transaction ordering within the activation block.
    pub fn apply_ordered_block(&mut self, bytes: &[u8]) -> Result<Vec<Outcome>> {
        let block: OrderedBlock = decode(bytes, MAX_BLOCK_BYTES)?;
        ensure!(
            block.height == self.height().checked_add(1).context("height overflow")?
                && block.transactions.len() <= MAX_TRANSACTIONS,
            "block height/count"
        );
        let mut routes = Vec::new();
        let mut governance = Vec::new();
        let mut funding = Vec::new();
        let mut assignments = Vec::new();
        let mut registries = Vec::new();
        for bytes in &block.transactions {
            match decode::<Transaction>(bytes, MAX_TRANSACTION_BYTES) {
                Ok(tx)
                    if tx.kind == 1
                        && !tx.payload.is_empty()
                        && tx.payload.len() <= dainet_governance::MAX_TRANSACTION_BYTES =>
                {
                    governance.push(tx.payload);
                    routes.push(1);
                }
                Ok(tx)
                    if tx.kind == 2
                        && !tx.payload.is_empty()
                        && tx.payload.len()
                            <= dainet_settlement::reference_funding::MAX_FUNDING_BYTES =>
                {
                    funding.push(tx.payload);
                    routes.push(2);
                }
                Ok(tx)
                    if self.version >= 5
                        && tx.kind == 3
                        && !tx.payload.is_empty()
                        && tx.payload.len() <= 2048 =>
                {
                    assignments.push(tx.payload);
                    routes.push(3);
                }
                Ok(tx)
                    if self.version >= 6
                        && tx.kind == 4
                        && !tx.payload.is_empty()
                        && tx.payload.len() <= dainet_registry::governed::MAX_POLICY_BYTES =>
                {
                    registries.push(tx.payload);
                    routes.push(4);
                }
                _ => routes.push(0),
            }
        }
        let mut next = self.clone();
        let n = governance.len();
        let events = next.governance.apply_ordered_block(
            &g::OrderedBlock {
                height: block.height,
                transactions: governance,
            }
            .encode_to_vec(),
        )?;
        // Every assignment publication is processed after governance activation,
        // before funding, regardless of its position in the ordered block.
        let mut assignments = assignments.into_iter();
        for route in &mut routes {
            if *route == 3 {
                let bytes = assignments
                    .next()
                    .context("missing assignment publication")?;
                if next.publish_assignment(&bytes).is_err() {
                    *route = 0;
                }
            }
        }
        // Policy bytes follow assignment activation, before any new funding.
        let mut registries = registries.into_iter();
        for route in &mut routes {
            if *route == 4 {
                let bytes = registries.next().context("missing registry publication")?;
                if next.publish_registry(&bytes).is_err() {
                    *route = 0;
                }
            }
        }
        let active = next.policy_admits_new_work();
        // Retirement rejects new funding, but must not strand already funded
        // execution, review, challenge, adjudication or payer cancellation.
        // Decode canonically before classifying the operation as a drain.
        let mut admitted = Vec::new();
        let mut funding = funding.into_iter();
        for route in &mut routes {
            if *route == 2 {
                let bytes = funding.next().context("missing routed operation")?;
                let drain = if next.version >= 3 {
                    decode::<Operation>(
                        &bytes,
                        dainet_settlement::reference_funding::MAX_FUNDING_BYTES,
                    )
                    .is_ok_and(|op| {
                        matches!(
                            (next.version, op.action),
                            (3, Some(operation::Action::Control(_)))
                                | (
                                    4..=10,
                                    Some(
                                        operation::Action::Control(_)
                                            | operation::Action::Review(_)
                                            | operation::Action::Adjudicate(_),
                                    ),
                                )
                        )
                    })
                } else {
                    false
                };
                let active = if next.version >= 9 {
                    next.admits_catalog_funding(&bytes)
                } else {
                    active
                };
                if active || drain {
                    admitted.push(bytes);
                } else {
                    *route = 0;
                }
            }
        }
        let results = next.reservations.apply_ordered_block(
            &s::OrderedBlock {
                height: block.height,
                transactions: admitted,
            }
            .encode_to_vec(),
        )?;
        if next.version >= 8 {
            // Each retained assignment commits its registry digest. Historical
            // authority survives for every retained obligation, not forever.
            let retained: std::collections::BTreeSet<_> = next
                .reservations
                .assignments()
                .map(|(_, a)| a.registry_policy.clone())
                .collect();
            next.registries
                .retain(|digest, _| retained.contains(digest));
        }
        ensure!(
            next.height() == next.reservations.height(),
            "component height mismatch"
        );
        let mut g = events[events.len() - n..].iter();
        let mut r = results.iter();
        let outcomes = routes
            .into_iter()
            .map(|route| match route {
                1 => {
                    if matches!(g.next(), Some(dainet_governance::Event::Rejected(_))) {
                        Outcome::Rejected
                    } else {
                        Outcome::Accepted
                    }
                }
                2 => {
                    if matches!(r.next(), Some(Ok(()))) {
                        Outcome::Accepted
                    } else {
                        Outcome::Rejected
                    }
                }
                3 | 4 => Outcome::Accepted,
                _ => Outcome::Rejected,
            })
            .collect();
        *self = next;
        Ok(outcomes)
    }
}
