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
    /// 1 reserves only; 2 adds controls; 3 adds decisions; 4 retains assignments.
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
    // Absent under legacy rules, preserving their exact commitments.
    #[prost(message, repeated, tag = "5")]
    assignments: Vec<Assignment>,
    #[prost(bytes = "vec", tag = "6")]
    current_assignment: Vec<u8>,
    /// Rules 7 only. Legacy snapshots omit the field and preserve exact roots.
    #[prost(bytes = "vec", tag = "7")]
    retirement_audit: Vec<u8>,
    /// Rules 8 only; legacy commitments omit this field.
    #[prost(message, repeated, tag = "8")]
    catalog: Vec<super::catalog::Slot>,
}

#[derive(Clone)]
pub struct ReservationBook {
    totals_enabled: bool,
    pub(super) id: Vec<u8>,
    pub(super) version: u32,
    pub(super) assignment: Assignment,
    pub(super) assignments: BTreeMap<Vec<u8>, Assignment>,
    pub(super) height: u64,
    supply: u64,
    pub(super) accounts: BTreeMap<Vec<u8>, AccountState>,
    pub(super) reservations: BTreeMap<Vec<u8>, Reservation>,
    pub(super) used_work: BTreeSet<Vec<u8>>,
    pub(super) retirement_audit: Vec<u8>,
    pub(super) catalog: BTreeMap<Vec<u8>, Vec<u8>>,
}
impl ReservationBook {
    pub fn from_genesis(bytes: &[u8]) -> Result<Self> {
        let g: ReservationGenesis = canonical(bytes, 262_144)?;
        ensure!(matches!(g.version, 1..=8), "unsupported reservation rules");
        let assignment = g.assignment.context("missing assignment")?;
        assignment.validate_for_rules(g.version)?;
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
                    totals: None,
                    key: allocation.account.clone(),
                    available: allocation.amount,
                    sequence: 0,
                },
            );
        }
        Ok(Self {
            totals_enabled: false,
            id: blake3::derive_key(
                "dainet/experimental-reference-reservation-genesis/v1",
                bytes,
            )
            .to_vec(),
            assignments: if g.version >= 4 {
                BTreeMap::from([(assignment.id()?, assignment.clone())])
            } else {
                BTreeMap::new()
            },
            catalog: if g.version == 8 {
                BTreeMap::from([(assignment.policy.clone(), assignment.id()?)])
            } else {
                BTreeMap::new()
            },
            assignment,
            version: g.version,
            height: 0,
            supply,
            accounts,
            reservations: BTreeMap::new(),
            used_work: BTreeSet::new(),
            retirement_audit: if g.version >= 7 { vec![0; 32] } else { vec![] },
        })
    }
    /// Called only by explicit application-v10 genesis, never on a live book.
    pub fn enable_account_totals_at_genesis(&mut self) -> Result<()> {
        ensure!(
            self.version == 8
                && self.height == 0
                && self.reservations.is_empty()
                && !self.totals_enabled,
            "account totals require new catalog genesis"
        );
        for account in self.accounts.values_mut() {
            ensure!(
                account.sequence == 0 && account.totals.is_none(),
                "account totals genesis state"
            );
            account.totals = Some(crate::account_totals::AccountTotals::initial(
                account.available,
            ));
        }
        self.totals_enabled = true;
        self.check_conservation()
    }
    /// The caller must separately establish ordered governance approval. This
    /// adapter validates only scope, monotonicity and immutable history.
    pub fn activate_assignment(&mut self, assignment: Assignment) -> Result<()> {
        if self.version == 8 {
            return self.activate_catalog_assignment(assignment);
        }
        ensure!(
            self.version >= 4,
            "assignment rotation requires rules v4 or newer"
        );
        assignment.validate_for_rules(self.version)?;
        let id = assignment.id()?;
        ensure!(
            assignment.genesis == self.assignment.genesis
                && assignment.policy == self.assignment.policy
                && assignment.epoch
                    == self
                        .assignment
                        .epoch
                        .checked_add(1)
                        .context("assignment epoch exhausted")?,
            "replacement assignment scope/epoch"
        );
        ensure!(
            self.assignments.len() < 1024 && !self.assignments.contains_key(&id),
            "assignment history bound/replay"
        );
        self.assignments.insert(id, assignment.clone());
        self.assignment = assignment;
        Ok(())
    }
    pub fn assignment(&self) -> &Assignment {
        &self.assignment
    }
    pub fn assignments(&self) -> impl Iterator<Item = (&Vec<u8>, &Assignment)> {
        self.assignments.iter()
    }
    pub fn assignment_for(&self, id: &[u8]) -> Result<&Assignment> {
        if self.version >= 4 {
            self.assignments
                .get(id)
                .context("unknown funded assignment")
        } else {
            ensure!(self.assignment.id()? == id, "funded assignment mismatch");
            Ok(&self.assignment)
        }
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
    /// Complete local persistence image; it does not establish finality.
    pub fn local_checkpoint(&self) -> Vec<u8> {
        let snapshot = Snapshot {
            genesis: self.id.clone(),
            height: self.height,
            accounts: self.accounts.values().cloned().collect(),
            reservations: self.reservations.values().cloned().collect(),
            assignments: self.assignments.values().cloned().collect(),
            current_assignment: if self.version >= 4 {
                // Assignment validation is an invariant of construction/activation.
                self.assignment.id().expect("validated assignment")
            } else {
                vec![]
            },
            retirement_audit: self.retirement_audit.clone(),
            catalog: self.catalog_snapshot(),
        };
        snapshot.encode_to_vec()
    }
    pub fn state_root(&self) -> Vec<u8> {
        blake3::derive_key(
            "dainet/experimental-reference-reservations/v1",
            &self.local_checkpoint(),
        )
        .to_vec()
    }
    pub fn restore_local_checkpoint(&self, bytes: &[u8], expected: &[u8]) -> Result<Self> {
        ensure!(
            expected.len() == 32
                && blake3::derive_key("dainet/experimental-reference-reservations/v1", bytes)
                    == expected,
            "reservation checkpoint commitment mismatch"
        );
        let state: Snapshot = canonical(bytes, 64 * 1024 * 1024)?;
        ensure!(
            state.genesis == self.id
                && state.accounts.len() <= MAX_ACCOUNTS
                && state.reservations.len() <= MAX_HOLDS
                && state.assignments.len() <= 1024,
            "reservation checkpoint scope/bounds"
        );
        let mut next = self.clone();
        next.height = state.height;
        ensure!(
            if self.version >= 7 {
                state.retirement_audit.len() == 32
            } else {
                state.retirement_audit.is_empty()
            },
            "checkpoint retirement rules"
        );
        next.retirement_audit = state.retirement_audit;
        next.accounts = state
            .accounts
            .into_iter()
            .map(|a| (a.key.clone(), a))
            .collect();
        next.assignments.clear();
        for assignment in state.assignments {
            assignment.validate_for_rules(self.version)?;
            next.assignments.insert(assignment.id()?, assignment);
        }
        if self.version >= 4 {
            next.assignment = next
                .assignments
                .get(&state.current_assignment)
                .context("checkpoint current assignment missing")?
                .clone();
        }
        next.restore_catalog(state.catalog)?;
        next.reservations.clear();
        next.used_work.clear();
        for reservation in state.reservations {
            let funding = reservation
                .funding
                .as_ref()
                .context("checkpoint funding missing")?;
            ensure!(
                next.accounts.contains_key(&funding.payer),
                "checkpoint payer missing"
            );
            next.assignment_for(&funding.assignment)?;
            for role in &funding.lines {
                let terms = role.terms.as_ref().context("checkpoint role missing")?;
                ensure!(
                    next.accounts.contains_key(&terms.payee)
                        && next.used_work.insert(terms.work_id.clone()),
                    "checkpoint work replay/account"
                );
            }
            next.reservations
                .insert(funding.intent.clone(), reservation);
        }
        next.check_conservation()?;
        ensure!(
            next.local_checkpoint() == bytes,
            "reservation checkpoint ordering"
        );
        Ok(next)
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
        let mut allocated = 0u128;
        for account in self.accounts.values() {
            ensure!(
                account.totals.is_some() == self.totals_enabled,
                "account totals activation mismatch"
            );
            if let Some(totals) = &account.totals {
                totals.validate(account.available)?;
                allocated += u128::from(totals.allocated);
                let reserved = self
                    .reservations
                    .values()
                    .filter(|r| r.funding.as_ref().is_some_and(|f| f.payer == account.key))
                    .map(|r| u128::from(r.remaining))
                    .sum::<u128>();
                ensure!(
                    reserved == u128::from(totals.reserved),
                    "account reserved total mismatch"
                );
            }
        }
        ensure!(
            !self.totals_enabled || allocated == u128::from(self.supply),
            "account allocation totals mismatch"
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
        next.retire_terminal_state()?;
        if next.version >= 3 {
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
        let funding_version = if self.version >= 7 {
            3
        } else if self.version >= 3 {
            2
        } else {
            1
        };
        let assignment = if self.version == 8 {
            let envelope: super::SignedFunding = canonical(bytes, MAX_FUNDING_BYTES)?;
            let funding = envelope.funding.context("missing funding")?;
            let assignment = self.assignment_for(&funding.assignment)?;
            ensure!(
                self.current_assignment_for(&assignment.policy)? == assignment,
                "historical assignment cannot authorize new funding"
            );
            assignment
        } else {
            &self.assignment
        };
        let valid =
            ValidatedFunding::verify_for_rules(bytes, assignment, self.height, funding_version)?;
        let funding = valid.terms();
        ensure!(
            (self.version <= 2 && funding.version == 1)
                || ((3..=6).contains(&self.version) && funding.version == 2)
                || (self.version >= 7 && funding.version == 3),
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
                        totals: self
                            .totals_enabled
                            .then(|| crate::account_totals::AccountTotals::initial(0)),
                        key: line.payee.clone(),
                        available: 0,
                        sequence: self.new_account_sequence()?,
                    },
                );
            }
        }
        let payer = self
            .accounts
            .get_mut(&funding.payer)
            .context("missing payer")?;
        crate::account_totals::AccountTotals::reserve(payer, valid.reserved())?;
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
