//! Experimental atomic governance/credit application. Caller still supplies order.
//! No worker may treat an unverified local root as public authorization.
pub mod journal;
pub mod proof;
pub mod reference;
use anyhow::{ensure, Context, Result};
use dainet_governance::{wire as gov, Governance};
use dainet_settlement::{wire as credit, Settlement};
use prost::Message;

pub const MAX_BLOCK_BYTES: usize = 393_216;
pub const MAX_GENESIS_BYTES: usize = 294_912;
pub const MAX_TRANSACTIONS: usize = 64;
pub const MAX_TRANSACTION_BYTES: usize = 16_400;

#[derive(Clone, PartialEq, Message)]
pub struct Genesis {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    /// A common operator-selected network seed. Component signing contexts are
    /// derived from the complete combined genesis, including finite allocations.
    #[prost(bytes = "vec", tag = "2")]
    pub network: Vec<u8>,
    #[prost(message, optional, tag = "3")]
    pub governance: Option<gov::Genesis>,
    #[prost(message, optional, tag = "4")]
    pub settlement: Option<credit::Genesis>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Transaction {
    /// 1 governance, 2 settlement. Signed component domains prevent relabeling.
    #[prost(uint32, tag = "1")]
    pub kind: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub payload: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct OrderedBlock {
    #[prost(uint64, tag = "1")]
    pub height: u64,
    #[prost(bytes = "vec", repeated, tag = "2")]
    pub transactions: Vec<Vec<u8>>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Commitment {
    #[prost(bytes = "vec", tag = "1")]
    pub genesis: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub height: u64,
    #[prost(bytes = "vec", tag = "3")]
    pub governance: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub settlement: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub proof_index: Vec<u8>,
    #[prost(uint32, tag = "6")]
    pub proof_count: u32,
    /// 0 preserves legacy v1–v3 encoding; 2 requires ordered-start settlement.
    #[prost(uint32, tag = "7")]
    pub settlement_rules: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Accepted,
    Rejected,
}
#[derive(Clone)]
pub struct Application {
    id: Vec<u8>,
    version: u32,
    governance: Governance,
    settlement: Settlement,
}
fn decode<M: Message + Default>(bytes: &[u8], max: usize) -> Result<M> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= max,
        "application encoding size"
    );
    let value = M::decode(bytes)?;
    ensure!(
        value.encode_to_vec() == bytes,
        "noncanonical application encoding"
    );
    Ok(value)
}
impl Application {
    pub fn from_genesis(bytes: &[u8]) -> Result<Self> {
        let genesis: Genesis = decode(bytes, MAX_GENESIS_BYTES)?;
        ensure!(
            (1..=4).contains(&genesis.version)
                && genesis.network.len() == 32
                && genesis.network.iter().any(|b| *b != 0),
            "invalid application genesis"
        );
        let id = blake3::derive_key("dainet/draft-public-application/genesis/v1", bytes).to_vec();
        let mut g = genesis.governance.context("missing governance genesis")?;
        let mut s = genesis.settlement.context("missing settlement genesis")?;
        ensure!(
            g.version == 1
                && g.network == genesis.network
                && s.network == genesis.network
                && s.version == if genesis.version == 4 { 2 } else { 1 },
            "component network mismatch"
        );
        // Prevent replay of a governance vote when the same initial committee
        // is reused with different credit allocations/policies (or vice versa).
        g.network = id.clone();
        s.network = id.clone();
        let governance = Governance::from_genesis(&g.encode_to_vec())?;
        let mut settlement = Settlement::from_genesis(&s.encode_to_vec())?;
        if genesis.version >= 2 {
            settlement.apply_governance_authority(
                0,
                governance.members().iter().map(|m| m.key.clone()).collect(),
            )?;
        }
        Ok(Self {
            id,
            version: genesis.version,
            governance,
            settlement,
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
    pub fn settlement(&self) -> &Settlement {
        &self.settlement
    }
    pub fn commitment(&self) -> Commitment {
        Commitment {
            genesis: self.id.clone(),
            height: self.height(),
            governance: self.governance.state_root(),
            settlement: self.settlement.state_root(),
            proof_index: if self.version >= 3 {
                proof::index_root(&self.settlement)
            } else {
                Vec::new()
            },
            settlement_rules: if self.version == 4 { 2 } else { 0 },
            proof_count: if self.version >= 3 {
                (self.settlement.account_states().count() + self.settlement.hold_states().count())
                    as u32
            } else {
                0
            },
        }
    }
    pub fn state_root(&self) -> Vec<u8> {
        blake3::derive_key(
            "dainet/draft-public-application/state/v1",
            &self.commitment().encode_to_vec(),
        )
        .to_vec()
    }
    /// Both modules advance exactly once. Activation/payment happens before
    /// that height's module commands. Relative order within each module is the
    /// original order; governed work authority activates before credit commands.
    pub fn apply_ordered_block(&mut self, bytes: &[u8]) -> Result<Vec<Outcome>> {
        let block: OrderedBlock = decode(bytes, MAX_BLOCK_BYTES)?;
        ensure!(
            block.height == self.height().checked_add(1).context("height exhausted")?
                && block.transactions.len() <= MAX_TRANSACTIONS,
            "block height/count"
        );
        let mut g = Vec::new();
        let mut s = Vec::new();
        let mut routes = Vec::new();
        for encoded in &block.transactions {
            let tx = decode::<Transaction>(encoded, MAX_TRANSACTION_BYTES);
            match tx {
                Ok(tx)
                    if tx.kind == 1
                        && !tx.payload.is_empty()
                        && tx.payload.len() <= dainet_governance::MAX_TRANSACTION_BYTES =>
                {
                    g.push(tx.payload);
                    routes.push(1);
                }
                Ok(tx)
                    if tx.kind == 2
                        && !tx.payload.is_empty()
                        && tx.payload.len() <= dainet_settlement::MAX_TRANSACTION_BYTES =>
                {
                    s.push(tx.payload);
                    routes.push(2);
                }
                _ => routes.push(0),
            }
        }
        let mut next = self.clone();
        let ge = next.governance.apply_ordered_block(
            &gov::OrderedBlock {
                height: block.height,
                transactions: g.clone(),
            }
            .encode_to_vec(),
        )?;
        if next.version >= 2 {
            next.settlement.apply_governance_authority(
                next.governance.epoch(),
                next.governance
                    .members()
                    .iter()
                    .map(|m| m.key.clone())
                    .collect(),
            )?;
        }
        let se = next.settlement.apply_ordered_block(
            &credit::OrderedBlock {
                height: block.height,
                transactions: s.clone(),
            }
            .encode_to_vec(),
        )?;
        ensure!(
            next.governance.height() == next.settlement.height(),
            "component height divergence"
        );
        // Module activation events are prepended; each command contributes one
        // final Accepted/Rejected outcome, preserving the input receipt index.
        let mut gi = ge[ge.len() - g.len()..].iter();
        let mut si = se[se.len() - s.len()..].iter();
        let outcomes = routes
            .into_iter()
            .map(|kind| match kind {
                1 => {
                    if matches!(gi.next(), Some(dainet_governance::Event::Rejected(_))) {
                        Outcome::Rejected
                    } else {
                        Outcome::Accepted
                    }
                }
                2 => {
                    if matches!(si.next(), Some(dainet_settlement::Event::Rejected(_))) {
                        Outcome::Rejected
                    } else {
                        Outcome::Accepted
                    }
                }
                _ => Outcome::Rejected,
            })
            .collect();
        next.settlement.check_conservation()?;
        *self = next;
        Ok(outcomes)
    }
}
