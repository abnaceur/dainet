use anyhow::{ensure, Result};
use dainet_governance::{wire::OrderedBlock, Event, Governance};
use dainet_public_application::{Application, Outcome};
use prost::Message;
pub(crate) enum Backend {
    Governance(dainet_governance::journal::Journal),
    Combined(dainet_public_application::journal::Journal),
    Reference(dainet_public_application::journal::GovernedReferenceJournal),
}
pub(crate) struct Evaluation {
    pub governance: Governance,
    pub root: Vec<u8>,
    pub accepted: Vec<bool>,
    pub bytes: Vec<u8>,
}
impl Backend {
    pub fn governance(&self) -> &Governance {
        match self {
            Self::Governance(j) => j.state(),
            Self::Combined(j) => j.state().governance(),
            Self::Reference(j) => j.state().governance(),
        }
    }
    pub fn application(&self) -> Option<&Application> {
        match self {
            Self::Governance(_) | Self::Reference(_) => None,
            Self::Combined(j) => Some(j.state()),
        }
    }
    pub fn reference_application(
        &self,
    ) -> Option<&dainet_public_application::reference::Application> {
        match self {
            Self::Reference(j) => Some(j.state()),
            _ => None,
        }
    }
    pub fn reference_state_at(
        &self,
        height: u64,
    ) -> Result<dainet_public_application::reference::Application> {
        match self {
            Self::Reference(journal) => journal.state_at(height),
            _ => anyhow::bail!("reference application required"),
        }
    }
    pub fn root(&self) -> Vec<u8> {
        match self {
            Self::Governance(j) => j.state().state_root(),
            Self::Combined(j) => j.state().state_root(),
            Self::Reference(j) => j.state().state_root(),
        }
    }
    pub fn transaction_limit(&self) -> usize {
        match self {
            Self::Governance(_) => dainet_governance::MAX_TRANSACTION_BYTES,
            Self::Combined(_) | Self::Reference(_) => {
                dainet_public_application::MAX_TRANSACTION_BYTES
            }
        }
    }
    pub fn append(&mut self, bytes: &[u8]) -> Result<()> {
        match self {
            Self::Governance(j) => {
                j.append_ordered_block(bytes)?;
            }
            Self::Combined(j) => {
                j.append_ordered_block(bytes)?;
            }
            Self::Reference(j) => {
                j.append_ordered_block(bytes)?;
            }
        }
        Ok(())
    }
    pub fn evaluate(&self, height: i64, txs: &[Vec<u8>]) -> Result<Evaluation> {
        ensure!(height > 0 && txs.len() <= 64, "block bounds");
        ensure!(
            txs.iter()
                .all(|t| !t.is_empty() && t.len() <= self.transaction_limit()),
            "transaction bounds"
        );
        match self {
            Self::Governance(j) => {
                let bytes = OrderedBlock {
                    height: height as u64,
                    transactions: txs.to_vec(),
                }
                .encode_to_vec();
                let mut next = j.state().clone();
                let events = next.apply_ordered_block(&bytes)?;
                let accepted = events[events.len() - txs.len()..]
                    .iter()
                    .map(|e| !matches!(e, Event::Rejected(_)))
                    .collect();
                Ok(Evaluation {
                    root: next.state_root(),
                    governance: next,
                    accepted,
                    bytes,
                })
            }
            Self::Combined(j) => {
                let bytes = dainet_public_application::OrderedBlock {
                    height: height as u64,
                    transactions: txs.to_vec(),
                }
                .encode_to_vec();
                let mut next = j.state().clone();
                let outcomes = next.apply_ordered_block(&bytes)?;
                Ok(Evaluation {
                    root: next.state_root(),
                    governance: next.governance().clone(),
                    accepted: outcomes.iter().map(|e| *e == Outcome::Accepted).collect(),
                    bytes,
                })
            }
            Self::Reference(j) => {
                let bytes = dainet_public_application::OrderedBlock {
                    height: height as u64,
                    transactions: txs.to_vec(),
                }
                .encode_to_vec();
                let mut next = j.state().clone();
                let outcomes = next.apply_ordered_block(&bytes)?;
                Ok(Evaluation {
                    root: next.state_root(),
                    governance: next.governance().clone(),
                    accepted: outcomes.iter().map(|e| *e == Outcome::Accepted).collect(),
                    bytes,
                })
            }
        }
    }
}
