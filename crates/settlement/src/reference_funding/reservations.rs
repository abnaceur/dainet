//! Ordered funding and role-control prototype.
//! Rules v1 preserve reservation-only history; v2 adds signed role controls;
//! v3 adds quorum-backed funded decisions, challenges and conservative payout.
use super::{Assignment, DecisionCertificate, Funding, ValidatedFunding, MAX_FUNDING_BYTES};
use crate::{
    canonical, public,
    wire::{AccountState, Allocation, OrderedBlock},
    MAX_ACCOUNTS, MAX_BLOCK_BYTES, MAX_HOLDS,
};
use anyhow::{ensure, Context, Result};
use prost::Message;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, PartialEq, Message)]
pub struct ReservationGenesis {
    /// 1 reserves only; 2 adds ordered role controls; 3 adds funded decisions.
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(message, optional, tag = "2")]
    pub assignment: Option<Assignment>,
    #[prost(message, repeated, tag = "3")]
    pub allocations: Vec<Allocation>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Reservation {
    #[prost(message, optional, tag = "1")]
    pub funding: Option<Funding>,
    #[prost(uint64, tag = "2")]
    pub remaining: u64,
    #[prost(bool, tag = "3")]
    pub cancelled: bool,
    #[prost(message, repeated, tag = "4")]
    pub starts: Vec<super::RoleStart>,
    #[prost(bytes = "vec", tag = "5")]
    pub result: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub result_conflict: Vec<u8>,
    #[prost(message, optional, tag = "7")]
    pub review: Option<DecisionCertificate>,
    #[prost(message, optional, tag = "8")]
    pub conflicting_review: Option<DecisionCertificate>,
    #[prost(bytes = "vec", tag = "9")]
    pub challenge: Vec<u8>,
    #[prost(message, optional, tag = "10")]
    pub adjudication: Option<DecisionCertificate>,
    #[prost(bytes = "vec", tag = "11")]
    pub adjudication_conflict: Vec<u8>,
    #[prost(uint64, tag = "12")]
    pub settle_at: u64,
}
#[derive(Clone, PartialEq, Message)]
struct Snapshot {
    #[prost(bytes = "vec", tag = "1")]
    genesis: Vec<u8>,
    #[prost(uint64, tag = "2")]
    height: u64,
    #[prost(message, repeated, tag = "3")]
    accounts: Vec<AccountState>,
    #[prost(message, repeated, tag = "4")]
    reservations: Vec<Reservation>,
}

#[derive(Clone)]
pub struct ReservationBook {
    pub(super) id: Vec<u8>,
    pub(super) version: u32,
    pub(super) assignment: Assignment,
    pub(super) height: u64,
    supply: u64,
    pub(super) accounts: BTreeMap<Vec<u8>, AccountState>,
    pub(super) reservations: BTreeMap<Vec<u8>, Reservation>,
    used_work: BTreeSet<Vec<u8>>,
}
impl ReservationBook {
    pub fn from_genesis(bytes: &[u8]) -> Result<Self> {
        let g: ReservationGenesis = canonical(bytes, 262_144)?;
        ensure!(
            matches!(g.version, 1 | 2 | 3),
            "unsupported reservation rules"
        );
        let assignment = g.assignment.context("missing assignment")?;
        assignment.validate()?;
        ensure!(
            !g.allocations.is_empty() && g.allocations.len() <= MAX_ACCOUNTS,
            "allocation bound"
        );
        let mut accounts = BTreeMap::new();
        let mut supply = 0_u64;
        let mut previous: Option<&Vec<u8>> = None;
        for allocation in &g.allocations {
            public(&allocation.account)?;
            ensure!(
                allocation.amount > 0 && previous.is_none_or(|p| p < &allocation.account),
                "allocation order/amount"
            );
            previous = Some(&allocation.account);
            supply = supply
                .checked_add(allocation.amount)
                .context("supply overflow")?;
            accounts.insert(
                allocation.account.clone(),
                AccountState {
                    key: allocation.account.clone(),
                    available: allocation.amount,
                    sequence: 0,
                },
            );
        }
        Ok(Self {
            id: blake3::derive_key(
                "dainet/experimental-reference-reservation-genesis/v1",
                bytes,
            )
            .to_vec(),
            assignment,
            version: g.version,
            height: 0,
            supply,
            accounts,
            reservations: BTreeMap::new(),
            used_work: BTreeSet::new(),
        })
    }
    pub fn accounts(&self) -> impl Iterator<Item = &AccountState> {
        self.accounts.values()
    }
    pub fn reservations(&self) -> impl Iterator<Item = (&Vec<u8>, &Reservation)> {
        self.reservations.iter()
    }
    pub fn genesis_id(&self) -> &[u8] {
        &self.id
    }
    pub fn height(&self) -> u64 {
        self.height
    }
    pub fn account(&self, key: &[u8]) -> Option<&AccountState> {
        self.accounts.get(key)
    }
    pub fn reserved(&self, intent: &[u8]) -> Option<u64> {
        self.reservations.get(intent).map(|r| r.remaining)
    }
    pub fn state_root(&self) -> Vec<u8> {
        let snapshot = Snapshot {
            genesis: self.id.clone(),
            height: self.height,
            accounts: self.accounts.values().cloned().collect(),
            reservations: self.reservations.values().cloned().collect(),
        };
        blake3::derive_key(
            "dainet/experimental-reference-reservations/v1",
            &snapshot.encode_to_vec(),
        )
        .to_vec()
    }
    pub fn check_conservation(&self) -> Result<()> {
        let total: u128 = self
            .accounts
            .values()
            .map(|a| u128::from(a.available))
            .sum::<u128>()
            + self
                .reservations
                .values()
                .map(|r| u128::from(r.remaining))
                .sum::<u128>();
        ensure!(
            total == u128::from(self.supply),
            "supply conservation failure"
        );
        Ok(())
    }
    /// Ordered heights are supplied by the caller; this does NOT establish
    /// quorum/finality. No local timer can expire a reservation. Invalid block
    /// framing changes nothing; invalid transactions consume no sequence/budget.
    pub fn apply_ordered_block(&mut self, bytes: &[u8]) -> Result<Vec<Result<()>>> {
        let block: OrderedBlock = canonical(bytes, MAX_BLOCK_BYTES)?;
        ensure!(
            block.height == self.height.checked_add(1).context("height overflow")?,
            "nonsequential height"
        );
        ensure!(
            block.transactions.len() <= 64
                && block
                    .transactions
                    .iter()
                    .all(|t| t.len() <= MAX_FUNDING_BYTES),
            "block bounds"
        );
        let mut next = self.clone();
        next.height = block.height;
        if next.version == 3 {
            // Settlement happens only from an already committed, quorum-backed
            // certificate. Challenges suppress initial settlement; unresolved or
            // conflicting histories refund at the ordered final deadline.
            next.advance_v3()?;
        } else {
            // Legacy rules never pay earned claims; they only refund at expiry.
            for reservation in next.reservations.values_mut() {
                let funding = reservation
                    .funding
                    .as_ref()
                    .context("missing stored terms")?;
                if reservation.remaining > 0 && funding.final_deadline <= next.height {
                    let payer = next
                        .accounts
                        .get_mut(&funding.payer)
                        .context("missing payer")?;
                    payer.available = payer
                        .available
                        .checked_add(reservation.remaining)
                        .context("refund overflow")?;
                    reservation.remaining = 0;
                }
            }
        }
        let mut results = Vec::with_capacity(block.transactions.len());
        for bytes in block.transactions {
            // Bounded copy makes every validation/error path atomic, including
            // exhausted account capacity and arithmetic failures.
            let mut candidate = next.clone();
            let result = candidate
                .operation(&bytes)
                .and_then(|()| candidate.check_conservation());
            if result.is_ok() {
                next = candidate;
            }
            results.push(result);
        }
        next.check_conservation()?;
        *self = next;
        Ok(results)
    }
    pub(super) fn reserve(&mut self, bytes: &[u8]) -> Result<()> {
        let funding_version = if self.version == 3 { 2 } else { 1 };
        let valid = ValidatedFunding::verify_for_rules(
            bytes,
            &self.assignment,
            self.height,
            funding_version,
        )?;
        let funding = valid.terms();
        ensure!(
            (self.version <= 2 && funding.version == 1)
                || (self.version == 3 && funding.version == 2),
            "funding/rules version mismatch"
        );
        ensure!(
            funding.reservation_genesis == self.id,
            "foreign reservation genesis"
        );
        ensure!(
            self.reservations.len() < MAX_HOLDS && !self.reservations.contains_key(&funding.intent),
            "reservation bound/replay"
        );
        let payer = self
            .accounts
            .get(&funding.payer)
            .context("unfunded payer")?;
        ensure!(
            funding.sequence
                == payer
                    .sequence
                    .checked_add(1)
                    .context("sequence exhausted")?,
            "payer sequence"
        );
        ensure!(
            payer.available >= valid.reserved(),
            "insufficient funded balance"
        );
        for role in &funding.lines {
            let line = role.terms.as_ref().context("missing role")?;
            ensure!(
                self.used_work.insert(line.work_id.clone()),
                "business work already reserved"
            );
            if !self.accounts.contains_key(&line.payee) {
                ensure!(self.accounts.len() < MAX_ACCOUNTS, "account capacity");
                self.accounts.insert(
                    line.payee.clone(),
                    AccountState {
                        key: line.payee.clone(),
                        available: 0,
                        sequence: 0,
                    },
                );
            }
        }
        let payer = self
            .accounts
            .get_mut(&funding.payer)
            .context("missing payer")?;
        payer.available -= valid.reserved();
        payer.sequence = funding.sequence;
        self.reservations.insert(
            funding.intent.clone(),
            Reservation {
                funding: Some(funding.clone()),
                remaining: valid.reserved(),
                cancelled: false,
                starts: vec![],
                result: vec![],
                result_conflict: vec![],
                review: None,
                conflicting_review: None,
                challenge: vec![],
                adjudication: None,
                adjudication_conflict: vec![],
                settle_at: 0,
            },
        );
        Ok(())
    }
}
