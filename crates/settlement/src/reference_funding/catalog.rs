//! Explicit rules-8 current service slots; historical assignments remain immutable.
use super::{Assignment, ReservationBook};
use anyhow::{ensure, Context, Result};
use prost::Message;

pub(super) const MAX_SLOTS: usize = 64;

#[derive(Clone, PartialEq, Message)]
pub(super) struct Slot {
    #[prost(bytes = "vec", tag = "1")]
    pub policy: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub assignment: Vec<u8>,
}

impl ReservationBook {
    /// Includes disabled slots: their current epochs must not be forgotten.
    /// Governance approval is checked by the ordered application, not this view.
    pub fn current_assignments(&self) -> impl Iterator<Item = &Assignment> {
        std::iter::once(&self.assignment)
            .filter(|_| self.version < 8)
            .chain(
                self.catalog
                    .values()
                    .filter_map(|id| self.assignments.get(id)),
            )
    }

    pub fn current_assignment_for(&self, policy: &[u8]) -> Result<&Assignment> {
        if self.version < 8 {
            ensure!(self.assignment.policy == policy, "unknown current policy");
            return Ok(&self.assignment);
        }
        let id = self.catalog.get(policy).context("unknown current policy")?;
        self.assignments
            .get(id)
            .context("current assignment missing")
    }

    pub(super) fn activate_catalog_assignment(&mut self, assignment: Assignment) -> Result<()> {
        ensure!(self.version == 8, "catalog requires explicit rules 8");
        assignment.validate_for_rules(self.version)?;
        ensure!(
            assignment.genesis == self.assignment.genesis,
            "catalog network mismatch"
        );
        let expected_epoch = match self.catalog.get(&assignment.policy) {
            Some(id) => self
                .assignments
                .get(id)
                .context("current assignment missing")?
                .epoch
                .checked_add(1)
                .context("assignment epoch exhausted")?,
            None => {
                ensure!(
                    self.catalog.len() < MAX_SLOTS,
                    "current policy slot capacity"
                );
                1
            }
        };
        ensure!(
            assignment.epoch == expected_epoch,
            "current policy slot epoch"
        );
        let id = assignment.id()?;
        ensure!(
            self.assignments.len() < 1024 && !self.assignments.contains_key(&id),
            "assignment history bound/replay"
        );
        self.catalog.insert(assignment.policy.clone(), id.clone());
        self.assignments.insert(id, assignment.clone());
        if assignment.policy == self.assignment.policy {
            self.assignment = assignment;
        }
        Ok(())
    }

    pub(super) fn catalog_snapshot(&self) -> Vec<Slot> {
        self.catalog
            .iter()
            .map(|(policy, assignment)| Slot {
                policy: policy.clone(),
                assignment: assignment.clone(),
            })
            .collect()
    }

    pub(super) fn restore_catalog(&mut self, slots: Vec<Slot>) -> Result<()> {
        ensure!(
            if self.version == 8 {
                !slots.is_empty() && slots.len() <= MAX_SLOTS
            } else {
                slots.is_empty()
            },
            "checkpoint current policy slots/rules"
        );
        self.catalog.clear();
        for slot in slots {
            let assignment = self
                .assignments
                .get(&slot.assignment)
                .context("checkpoint current assignment absent")?;
            ensure!(
                assignment.policy == slot.policy
                    && assignment.genesis == self.assignment.genesis
                    && self.catalog.insert(slot.policy, slot.assignment).is_none(),
                "checkpoint current policy slot mismatch/duplicate"
            );
        }
        if self.version == 8 {
            ensure!(
                self.current_assignment_for(&self.assignment.policy)? == &self.assignment,
                "checkpoint default assignment differs from current slot"
            );
        }
        Ok(())
    }
}
