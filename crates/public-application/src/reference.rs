//! Experimental governance and reservations. V3 adds ordered role controls;
//! V4 adds funded review/challenge/adjudication settlement semantics. Runtime
//! grants and public daemon payment activation remain disabled.
pub mod proof;
use crate::{
    decode, OrderedBlock, Outcome, Transaction, MAX_BLOCK_BYTES, MAX_GENESIS_BYTES,
    MAX_TRANSACTIONS, MAX_TRANSACTION_BYTES,
};
use anyhow::{ensure, Context, Result};
use dainet_governance::{wire as g, Governance};
use dainet_settlement::{
    reference_funding::{operation, Assignment, Operation, ReservationBook, ReservationGenesis},
    wire as s,
};
use prost::Message;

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
#[derive(Clone)]
pub struct Application {
    id: Vec<u8>,
    version: u32,
    governance: Governance,
    reservations: ReservationBook,
    assignment: Assignment,
}
impl Application {
    pub fn from_genesis(bytes: &[u8]) -> Result<Self> {
        let genesis: Genesis = decode(bytes, MAX_GENESIS_BYTES)?;
        ensure!(
            matches!(genesis.version, 1..=4)
                && genesis.network.len() == 32
                && genesis.network.iter().any(|b| *b != 0),
            "invalid reference application genesis"
        );
        let mut g = genesis.governance.context("missing governance")?;
        let mut r = genesis.reservations.context("missing reservations")?;
        let assignment = r.assignment.as_mut().context("missing assignment")?;
        let reservation_rules = match genesis.version {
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
        let id =
            blake3::derive_key("dainet/experimental-governed-reference/genesis/v1", bytes).to_vec();
        g.network = id.clone();
        assignment.genesis = id.clone();
        let assignment = assignment.clone();
        Ok(Self {
            id,
            version: genesis.version,
            governance: Governance::from_genesis(&g.encode_to_vec())?,
            reservations: ReservationBook::from_genesis(&r.encode_to_vec())?,
            assignment,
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
    pub fn policy_admits_new_work(&self) -> bool {
        self.governance
            .work_policy(&self.assignment.policy)
            .is_some_and(|p| {
                p.enabled
                    && self
                        .assignment
                        .id()
                        .is_ok_and(|id| p.specification_root == id)
            })
    }
    fn rules(&self) -> u32 {
        match self.version {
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
                                    4,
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
                _ => Outcome::Rejected,
            })
            .collect();
        *self = next;
        Ok(outcomes)
    }
}
