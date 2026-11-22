//! Explicit rules-7 scope and terminal-state retirement. No legacy pruning.
use super::{Funding, ReservationBook};
use crate::{commitment, public};
use anyhow::{ensure, Context, Result};
use prost::Message;
use std::collections::BTreeSet;

pub const RETIRED_HOLD_GRACE_BLOCKS: u64 = 64;
const SEQUENCE_HEIGHT_STRIDE: u64 = 128;

/// Derive an intent before collecting price quotes. Prices/lines remain covered
/// by the final payer signature, while scope binds the payer sequence and exact
/// job/provider/assignment/deadlines/maximum debit. Only funding-v3 opts in.
pub fn scoped_intent(funding: &Funding) -> Result<Vec<u8>> {
    ensure!(
        funding.version == 3 && funding.sequence > 0,
        "scoped funding version/sequence"
    );
    for value in [
        &funding.genesis,
        &funding.reservation_genesis,
        &funding.assignment,
        &funding.job,
    ] {
        commitment(value)?;
    }
    public(&funding.payer)?;
    public(&funding.provider)?;
    let mut scope = funding.clone();
    scope.intent.clear();
    scope.lines.clear();
    Ok(blake3::derive_key("dainet/scoped-funding-intent/v3", &scope.encode_to_vec()).to_vec())
}

pub fn scoped_work_id(intent: &[u8], role: u32, payee: &[u8]) -> Result<Vec<u8>> {
    commitment(intent)?;
    public(payee)?;
    ensure!(matches!(role, 1..=3), "scoped funding role");
    let mut bytes = intent.to_vec();
    bytes.extend_from_slice(&role.to_be_bytes());
    bytes.extend_from_slice(payee);
    Ok(blake3::derive_key("dainet/public-funding-work/v1", &bytes).to_vec())
}

impl ReservationBook {
    pub(super) fn new_account_sequence(&self) -> Result<u64> {
        if self.version < 7 {
            return Ok(0);
        }
        let floor = self
            .height
            .checked_mul(SEQUENCE_HEIGHT_STRIDE)
            .context("account sequence floor overflow")?;
        ensure!(
            floor <= i64::MAX as u64 - SEQUENCE_HEIGHT_STRIDE,
            "account sequence floor exhausted"
        );
        Ok(floor)
    }

    /// Called once at the start of an ordered block, never between transactions.
    /// Old controls are scoped to retired intents and cannot revive a new hold.
    pub(super) fn retire_terminal_state(&mut self) -> Result<()> {
        if self.version < 7 {
            return Ok(());
        }
        self.new_account_sequence()?;
        let retired: Vec<_> = self
            .reservations
            .iter()
            .filter_map(|(id, hold)| {
                let funding = hold.funding.as_ref()?;
                (hold.remaining == 0
                    && funding
                        .final_deadline
                        .checked_add(RETIRED_HOLD_GRACE_BLOCKS)
                        .is_some_and(|end| self.height > end))
                .then(|| id.clone())
            })
            .collect();
        for id in retired {
            let hold = self
                .reservations
                .remove(&id)
                .context("retired hold missing")?;
            self.audit_retirement(1, &hold.encode_to_vec());
        }
        let mut accounts = BTreeSet::new();
        let mut assignments = BTreeSet::from([self.assignment.id()?]);
        assignments.extend(self.catalog.values().cloned());
        self.used_work.clear();
        for hold in self.reservations.values() {
            let funding = hold.funding.as_ref().context("retained funding missing")?;
            accounts.insert(funding.payer.clone());
            assignments.insert(funding.assignment.clone());
            for role in &funding.lines {
                let line = role.terms.as_ref().context("retained line missing")?;
                accounts.insert(line.payee.clone());
                ensure!(
                    self.used_work.insert(line.work_id.clone()),
                    "retained work replay"
                );
            }
        }
        let retired: Vec<_> = self
            .accounts
            .iter()
            .filter(|(key, a)| {
                a.available == 0
                    && !accounts.contains(*key)
                    && a.totals.as_ref().is_none_or(|t| t.economically_empty())
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in retired {
            let account = self
                .accounts
                .remove(&key)
                .context("retired account missing")?;
            self.audit_retirement(2, &account.encode_to_vec());
        }
        let retired: Vec<_> = self
            .assignments
            .keys()
            .filter(|id| !assignments.contains(*id))
            .cloned()
            .collect();
        for id in retired {
            let assignment = self
                .assignments
                .remove(&id)
                .context("retired assignment missing")?;
            self.audit_retirement(3, &assignment.encode_to_vec());
        }
        self.check_conservation()
    }

    fn audit_retirement(&mut self, kind: u8, payload: &[u8]) {
        let mut hash = blake3::Hasher::new_derive_key("dainet/terminal-state-audit/v1");
        hash.update(&self.retirement_audit);
        hash.update(&self.height.to_be_bytes());
        hash.update(&[kind]);
        hash.update(&(payload.len() as u64).to_be_bytes());
        hash.update(payload);
        self.retirement_audit = hash.finalize().as_bytes().to_vec();
    }
}
