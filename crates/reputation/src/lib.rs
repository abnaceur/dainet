//! Local observations plus shared signed evidence; balances never buy trust.
use anyhow::{bail, Result};
use dainet_accounting::credits::Evidence;
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    os::unix::fs::PermissionsExt,
    path::Path,
};
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub reliable_completions: u32,
    pub custodian_proofs: u32,
    pub proposer_contribution_units: u32,
    pub validator_agreements: u32,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            reliable_completions: 4,
            custodian_proofs: 3,
            proposer_contribution_units: 0,
            validator_agreements: 0,
        }
    }
}
impl Policy {
    pub fn validate(&self) -> Result<()> {
        if [
            self.reliable_completions,
            self.custodian_proofs,
            self.proposer_contribution_units,
            self.validator_agreements,
        ]
        .iter()
        .any(|v| *v > 1000000)
        {
            bail!("role threshold bound");
        }
        Ok(())
    }
}
const DIMENSIONS: [&str; 8] = [
    "availability",
    "execution_correctness",
    "performance",
    "reservation_completion",
    "shard_persistence",
    "validation_agreement",
    "protocol_compliance",
    "useful_contribution",
];
#[derive(Clone, Serialize)]
pub struct Dimension {
    pub score: f64,
    pub confidence: f64,
    pub evidence: usize,
}
#[derive(Serialize)]
pub struct Report {
    pub node: String,
    pub dimensions: BTreeMap<String, Dimension>,
    pub roles: Vec<String>,
    pub contribution_units: u64,
    pub completed_calls: u64,
    pub validation_agreements: u64,
}
pub struct Reputation(Connection);
impl Reputation {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        if path != Path::new(":memory:") {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        db.busy_timeout(std::time::Duration::from_secs(3))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        let version: u32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > 1 {
            bail!("reputation schema newer than daemon");
        }
        db.execute_batch("CREATE TABLE IF NOT EXISTS observations(subject TEXT NOT NULL,dimension TEXT NOT NULL,bucket INTEGER NOT NULL,value INTEGER NOT NULL,at INTEGER NOT NULL,PRIMARY KEY(subject,dimension,bucket));")?;
        db.pragma_update(None, "user_version", 1)?;
        Ok(Self(db))
    }
    pub fn observe(&mut self, subject: &str, dimension: &str, value: u32, at: u64) -> Result<()> {
        if !matches!(dimension, "availability" | "performance") || value > 100 {
            bail!("unsupported direct observation");
        }
        self.0.execute(
            "INSERT OR IGNORE INTO observations VALUES(?1,?2,?3,?4,?5)",
            params![subject, dimension, at / 60, value, at],
        )?;
        self.0.execute("DELETE FROM observations WHERE rowid IN (SELECT rowid FROM observations ORDER BY at DESC LIMIT -1 OFFSET 4096)",[])?;
        Ok(())
    }
    pub fn report(
        &self,
        node: &str,
        evidence: &[Evidence],
        policy: &Policy,
        at: u64,
    ) -> Result<Report> {
        policy.validate()?;
        let mut dimensions: BTreeMap<String, (f64, f64, usize)> = DIMENSIONS
            .into_iter()
            .map(|d| (d.into(), (0., 0., 0)))
            .collect();
        let mut add = |dimension: &str, value: f64, time: u64, units: f64| {
            let weight = 2f64.powf(-(at.saturating_sub(time) as f64) / 86400.) * units;
            let v = dimensions.get_mut(dimension).unwrap();
            v.0 += value * weight;
            v.1 += (1. - value) * weight;
            v.2 += 1;
        };
        let mut q = self.0.prepare(
            "SELECT dimension,value,at FROM observations WHERE subject=?1 ORDER BY at LIMIT 4096",
        )?;
        for row in q.query_map([node], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, u32>(1)?,
                r.get::<_, u64>(2)?,
            ))
        })? {
            let (dimension, value, time) = row?;
            add(&dimension, f64::from(value) / 100., time, 1.);
        }
        let mut seen = BTreeSet::new();
        let (mut calls, mut units, mut validations, mut proofs) = (0, 0, 0, 0);
        let mut jobs = BTreeMap::<&str, usize>::new();
        let mut distinct = BTreeSet::new();
        for e in evidence {
            if distinct.insert(&e.id) && e.kind != "validation" {
                *jobs.entry(&e.business).or_default() += 1;
            }
        }
        for e in evidence {
            if e.recipient != node
                || !seen.insert(&e.id)
                || e.kind != "validation" && jobs.get(e.business.as_str()).is_some_and(|n| *n > 1)
            {
                continue;
            }
            if e.kind == "validation" {
                validations += 1;
                add("validation_agreement", 1., e.at, 1.);
                add("execution_correctness", 1., e.at, 1.);
            } else if e.kind == "storage-proof" {
                proofs += 1;
                units += e.units as u64;
                add("shard_persistence", 1., e.at, 1.);
                add("useful_contribution", 1., e.at, 1.);
            } else {
                calls += 1;
                units += e.units as u64;
                add("reservation_completion", 1., e.at, 1.);
                add("useful_contribution", 1., e.at, e.units.min(4) as f64);
            }
            add("protocol_compliance", 1., e.at, 1.);
        }
        let dimensions = dimensions
            .into_iter()
            .map(|(name, (positive, negative, count))| {
                (
                    name,
                    Dimension {
                        score: (positive + 1.) / (positive + negative + 2.),
                        confidence: (positive + negative) / (positive + negative + 2.),
                        evidence: count,
                    },
                )
            })
            .collect();
        let mut roles = vec!["new_peer".into()];
        if calls > 0 {
            roles.push("compute_provider".into());
        }
        if calls >= u64::from(policy.reliable_completions) {
            roles.push("reliable_provider".into());
        }
        if proofs >= u64::from(policy.custodian_proofs) {
            roles.push("shard_custodian".into());
        }
        if units >= u64::from(policy.proposer_contribution_units) {
            roles.push("proposer_threshold_met".into());
        }
        if validations >= u64::from(policy.validator_agreements) {
            roles.push("validator_threshold_met".into());
        }
        Ok(Report {
            node: node.into(),
            dimensions,
            roles,
            contribution_units: units,
            completed_calls: calls,
            validation_agreements: validations,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn evidence_deduplicates_isolates_dimensions_and_decays() {
        let mut rep = Reputation::open(Path::new(":memory:")).unwrap();
        let e = Evidence {
            id: "work:one".into(),
            business: "one".into(),
            kind: "whole-inference".into(),
            sender: "a".into(),
            recipient: "b".into(),
            units: 4,
            at: 60,
        };
        let p = Policy::default();
        rep.observe("b", "availability", 100, 60).unwrap();
        let before = rep.report("b", std::slice::from_ref(&e), &p, 60).unwrap();
        let duplicate = rep.report("b", &[e.clone(), e.clone()], &p, 60).unwrap();
        assert_eq!(before.contribution_units, duplicate.contribution_units);
        rep.observe("b", "availability", 0, 120).unwrap();
        let after = rep.report("b", std::slice::from_ref(&e), &p, 120).unwrap();
        assert!(after.dimensions["availability"].score < before.dimensions["availability"].score);
        assert_eq!(after.dimensions["execution_correctness"].confidence, 0.);
        let custody = Evidence {
            id: "custody:one".into(),
            business: "custody:one".into(),
            kind: "storage-proof".into(),
            units: 2,
            ..e.clone()
        };
        let stored = rep
            .report("b", &[custody.clone(), custody], &p, 120)
            .unwrap();
        assert_eq!(stored.contribution_units, 2);
        assert!(stored.dimensions["shard_persistence"].confidence > 0.);
        assert_eq!(stored.dimensions["execution_correctness"].confidence, 0.);
        assert_eq!(stored.completed_calls, 0);
        let old = rep.report("b", &[e], &p, 864060).unwrap();
        assert!(
            old.dimensions["reservation_completion"].confidence
                < before.dimensions["reservation_completion"].confidence
        );
        assert!(rep.observe("b", "execution_correctness", 0, 120).is_err());
    }
}
