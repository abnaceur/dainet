//! Local finite spending consent; it grants no peer or settlement authority.
use crate::Journal;
use anyhow::{ensure, Context, Result};
use dainet_protocol::public_work::{Plan, Specification};
use dainet_settlement::reference_funding::Funding;
use prost::Message;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub version: u32,
    pub nonce: String,
    pub network: String,
    pub fingerprint: String,
    pub genesis: String,
    pub reservation_genesis: String,
    pub assignment: String,
    pub payer: String,
    pub root: String,
    pub chunks: Vec<String>,
    pub providers: Vec<String>,
    pub slots: u32,
    pub maximum_attempts: u32,
    pub maximum_debit: u64,
    pub attempt_debit: u64,
    pub lease_seconds: u64,
    pub response_seconds: u64,
    pub created: u64,
    pub expires: u64,
}
fn digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
impl Policy {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1 && digest(&self.nonce),
            "replica policy version/nonce"
        );
        ensure!(
            !self.network.is_empty() && self.network.len() <= 128,
            "replica network"
        );
        ensure!(
            [
                &self.fingerprint,
                &self.genesis,
                &self.reservation_genesis,
                &self.assignment,
                &self.payer
            ]
            .into_iter()
            .all(|s| digest(s)),
            "replica scope"
        );
        dainet_store::manifest::validate_hash(&self.root)?;
        ensure!(
            (1..=16).contains(&self.chunks.len()) && self.chunks.windows(2).all(|w| w[0] < w[1]),
            "replica chunks must be explicit, sorted and unique"
        );
        for chunk in &self.chunks {
            dainet_store::manifest::validate_hash(chunk)?;
        }
        ensure!(
            (1..=8).contains(&self.providers.len())
                && self.providers.windows(2).all(|w| w[0] < w[1])
                && self.providers.iter().all(|p| digest(p) && p != &self.payer),
            "replica provider keys"
        );
        ensure!(
            (1..=4).contains(&self.slots)
                && self.slots as usize <= self.providers.len()
                && (self.slots..=32).contains(&self.maximum_attempts),
            "replica slots/attempts"
        );
        ensure!(
            (1..=1_000_000_000).contains(&self.maximum_debit)
                && (1..=self.maximum_debit).contains(&self.attempt_debit)
                && self.maximum_debit / self.attempt_debit >= u64::from(self.slots),
            "replica debit ceilings"
        );
        ensure!(
            (30..=300).contains(&self.lease_seconds)
                && (15..=60).contains(&self.response_seconds)
                && self.lease_seconds >= self.response_seconds * 2,
            "replica lease/sample bounds"
        );
        ensure!(
            self.created > 0
                && self.expires > self.created
                && self.expires - self.created <= 604800
                && self.expires <= i64::MAX as u64,
            "replica approval expiry"
        );
        Ok(())
    }
    pub fn id(&self) -> Result<String> {
        self.validate()?;
        Ok(hex::encode(blake3::derive_key(
            "dainet/local-custody-consent/v1",
            &serde_json::to_vec(self)?,
        )))
    }
    pub fn permits(&self, spec: &Specification) -> Result<()> {
        self.validate()?;
        let job = spec.custody.as_ref().context("replica custody job")?;
        job.units()?;
        ensure!(
            spec.version == 4
                && spec.transfer.is_none()
                && spec.network == self.network
                && spec.fingerprint == self.fingerprint
                && hex::encode(&spec.genesis) == self.genesis
                && hex::encode(&spec.reservation_genesis) == self.reservation_genesis
                && hex::encode(&spec.assignment) == self.assignment
                && hex::encode(&spec.payer) == self.payer
                && self.providers.contains(&hex::encode(&spec.provider))
                && spec.maximum_debit == self.attempt_debit
                && spec.genesis == job.genesis
                && spec.reservation_genesis == job.reservation_genesis
                && spec.assignment == job.assignment
                && spec.payer == job.payer
                && spec.provider == job.provider
                && spec.job == job.commitment()?
                && spec.intent == spec.scoped_intent()?
                && format!("blake3:{}", hex::encode(&job.model)) == self.root
                && job.lease_seconds == self.lease_seconds
                && job.response_seconds == self.response_seconds
                && job
                    .chunks
                    .iter()
                    .map(|c| format!("blake3:{}", hex::encode(&c.digest)))
                    .collect::<Vec<_>>()
                    == self.chunks,
            "replica quote exceeds exact approved terms"
        );
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub id: String,
    pub policy: Policy,
    pub stopped: bool,
    pub allocated_ceiling: u64,
    pub clock_floor: u64,
    pub status: String,
    pub attempts: Vec<Attempt>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attempt {
    pub slot: u32,
    pub intent: String,
    pub provider: String,
    pub created: u64,
    pub outcome: Option<serde_json::Value>,
}
pub(crate) fn outcome_summary(bytes: &[u8]) -> Result<Vec<u8>> {
    let value: serde_json::Value = serde_json::from_slice(bytes).unwrap_or_default();
    let status = value["status"]
        .as_str()
        .filter(|s| s.len() <= 128)
        .unwrap_or("TERMINAL_EVIDENCE_UNAVAILABLE");
    Ok(serde_json::to_vec(
        &serde_json::json!({"status":status,"finality":value["finality"].as_bool(),"accepted":value["accepted"].as_bool(),"charged":value["charged"].as_u64(),"refunded":value["refunded"].as_u64()}),
    )?)
}
pub(crate) fn migrate(db: &rusqlite::Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS public_replica_policies(id TEXT PRIMARY KEY,terms BLOB NOT NULL,stopped INTEGER NOT NULL DEFAULT 0,allocated INTEGER NOT NULL DEFAULT 0,clock_floor INTEGER NOT NULL,status TEXT NOT NULL DEFAULT 'APPROVED');
    CREATE TABLE IF NOT EXISTS public_replica_attempts(id TEXT NOT NULL,slot INTEGER NOT NULL,intent BLOB PRIMARY KEY,provider TEXT NOT NULL,created INTEGER NOT NULL,outcome BLOB NOT NULL DEFAULT X'');
    CREATE TRIGGER IF NOT EXISTS replica_budget_monotonic BEFORE UPDATE ON public_replica_policies WHEN NEW.allocated<OLD.allocated OR NEW.clock_floor<OLD.clock_floor OR NEW.stopped<OLD.stopped BEGIN SELECT RAISE(ABORT,'replica approval rollback'); END;
    CREATE TRIGGER IF NOT EXISTS replica_outcome_immutable BEFORE UPDATE OF outcome ON public_replica_attempts WHEN length(OLD.outcome)>0 AND NEW.outcome!=OLD.outcome BEGIN SELECT RAISE(ABORT,'immutable replica outcome'); END;
    CREATE TRIGGER IF NOT EXISTS replica_terms_immutable BEFORE UPDATE OF id,terms ON public_replica_policies BEGIN SELECT RAISE(ABORT,'immutable replica consent'); END;
    CREATE TRIGGER IF NOT EXISTS replica_policy_preserved BEFORE DELETE ON public_replica_policies BEGIN SELECT RAISE(ABORT,'preserve replica ceiling'); END;
    CREATE TRIGGER IF NOT EXISTS replica_attempt_immutable BEFORE UPDATE OF id,slot,intent,provider,created ON public_replica_attempts BEGIN SELECT RAISE(ABORT,'immutable replica attempt'); END;
    CREATE TRIGGER IF NOT EXISTS replica_attempt_preserved BEFORE DELETE ON public_replica_attempts BEGIN SELECT RAISE(ABORT,'preserve replica attempt'); END;")?;
    Ok(())
}
impl Journal {
    pub fn approve_replica_policy(&mut self, policy: &Policy, at: u64) -> Result<String> {
        let id = policy.id()?;
        ensure!(
            at >= policy.created && at < policy.expires && at - policy.created <= 300,
            "replica review expired"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        crate::replica_history::touch(&tx, &hex::decode(&policy.payer)?, at)?;
        let old: Option<Vec<u8>> = tx
            .query_row(
                "SELECT terms FROM public_replica_policies WHERE id=?1",
                [&id],
                |r| r.get(0),
            )
            .optional()?;
        let terms = serde_json::to_vec(policy)?;
        if let Some(old) = old {
            ensure!(old == terms, "replica consent changed");
        } else {
            let count: u64 =
                tx.query_row("SELECT count(*) FROM public_replica_policies", [], |r| {
                    r.get(0)
                })?;
            ensure!(
                count < 128,
                "replica policy capacity; retained approvals cannot be reset"
            );
            tx.execute(
                "INSERT INTO public_replica_policies(id,terms,clock_floor) VALUES(?1,?2,?3)",
                params![id, terms, at],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }
    pub fn replica_policies(&self) -> Result<Vec<Record>> {
        let mut q = self.0.prepare("SELECT id,terms,stopped,allocated,clock_floor,status FROM public_replica_policies ORDER BY rowid DESC LIMIT 128")?;
        let rows = q
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Vec<u8>>(1)?,
                    r.get::<_, bool>(2)?,
                    r.get::<_, u64>(3)?,
                    r.get::<_, u64>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter().map(|(id,terms,stopped,allocated_ceiling,clock_floor,status)| {
            let policy: Policy = serde_json::from_slice(&terms)?;
            ensure!(policy.id()? == id, "replica consent integrity");
            let mut q = self.0.prepare("SELECT slot,intent,provider,created,outcome FROM public_replica_attempts WHERE id=?1 ORDER BY rowid LIMIT 32")?;
            let attempts = q.query_map([&id],|r|Ok((r.get(0)?,r.get::<_,Vec<u8>>(1)?,r.get(2)?,r.get(3)?,r.get::<_,Vec<u8>>(4)?)))?.collect::<rusqlite::Result<Vec<_>>>()?.into_iter().map(|(slot,intent,provider,created,outcome)| Ok(Attempt {slot,intent:hex::encode(intent),provider,created,outcome:if outcome.is_empty(){None}else{Some(serde_json::from_slice(&outcome)?)}})).collect::<Result<_>>()?;
            Ok(Record{id,policy,stopped,allocated_ceiling,clock_floor,status,attempts})
        }).collect()
    }
    pub fn stop_replica_policy(&mut self, id: &str) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            tx.execute(
                "UPDATE public_replica_policies SET stopped=1,status='STOPPED' WHERE id=?1",
                [id]
            )? == 1,
            "unknown replica policy"
        );
        tx.execute("UPDATE public_requests SET cancel=1 WHERE length(outcome)=0 AND intent IN (SELECT intent FROM public_replica_attempts WHERE id=?1)",[id])?;
        tx.commit()?;
        Ok(())
    }
    pub fn replica_status(&mut self, id: &str, at: u64, status: &str) -> Result<()> {
        ensure!(
            status.len() <= 256 && at <= i64::MAX as u64,
            "replica status bounds"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let terms: Vec<u8> = tx.query_row(
            "SELECT terms FROM public_replica_policies WHERE id=?1",
            [id],
            |r| r.get(0),
        )?;
        let policy: Policy = serde_json::from_slice(&terms)?;
        crate::replica_history::touch(&tx, &hex::decode(&policy.payer)?, at)?;
        ensure!(tx.execute("UPDATE public_replica_policies SET clock_floor=?2,status=?3 WHERE id=?1 AND clock_floor<=?2 AND stopped=0",params![id,at,status])? == 1, "replica stopped or clock rollback");
        tx.commit()?;
        Ok(())
    }
    pub fn reconcile_replica_outcomes(&mut self) -> Result<()> {
        // Copy terminal evidence before ordinary public-request archival can retire
        // it. Missing evidence blocks renewal, never turns into a success.
        let mut q = self.0.prepare("SELECT a.intent,r.outcome FROM public_replica_attempts a JOIN public_requests r ON a.intent=r.intent WHERE length(a.outcome)=0 AND length(r.outcome)>0 LIMIT 64")?;
        let rows = q
            .query_map([], |r| {
                Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (intent, outcome) in rows {
            self.0.execute("UPDATE public_replica_attempts SET outcome=?2 WHERE intent=?1 AND length(outcome)=0",params![intent,outcome_summary(&outcome)?])?;
        }
        Ok(())
    }
    pub fn approve_replica_attempt(
        &mut self,
        id: &str,
        slot: u32,
        plan: &Plan,
        funding: &Funding,
        at: u64,
    ) -> Result<()> {
        let spec = plan
            .specification
            .as_ref()
            .context("replica specification")?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (terms, stopped, allocated, floor): (Vec<u8>, bool, u64, u64) = tx.query_row(
            "SELECT terms,stopped,allocated,clock_floor FROM public_replica_policies WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let policy: Policy = serde_json::from_slice(&terms)?;
        ensure!(policy.id()? == id, "replica consent integrity");
        crate::replica_history::touch(&tx, &hex::decode(&policy.payer)?, at)?;
        policy.permits(spec)?;
        let existing: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM public_replica_attempts WHERE intent=?1)",
            [&spec.intent],
            |r| r.get(0),
        )?;
        ensure!(!existing, "replica attempt already committed");
        ensure!(
            !stopped
                && at >= floor
                && at >= policy.created
                && at < policy.expires
                && slot < policy.slots,
            "replica stopped, expired or clock rollback"
        );
        let (count,pending):(u32,u32) = tx.query_row("SELECT count(*),coalesce(sum(length(outcome)=0 AND (slot=?2 OR provider=?3)),0) FROM public_replica_attempts WHERE id=?1",params![id,slot,hex::encode(&spec.provider)],|r|Ok((r.get(0)?,r.get(1)?)))?;
        ensure!(
            pending == 0
                && count < policy.maximum_attempts
                && allocated
                    .checked_add(policy.attempt_debit)
                    .is_some_and(|sum| sum <= policy.maximum_debit),
            "replica pending work or finite budget exhausted"
        );
        // The caller verifies signed quotes against fresh governed authority.
        // Independently bind the exact inserted funding to the approved spec.
        ensure!(
            funding.genesis == spec.genesis
                && funding.reservation_genesis == spec.reservation_genesis
                && funding.provider_deadline == spec.provider_deadline
                && funding.review_deadline == spec.review_deadline
                && funding.final_deadline == spec.final_deadline
                && funding.intent == spec.intent
                && funding.job == spec.job
                && funding.payer == spec.payer
                && funding.provider == spec.provider
                && funding.assignment == spec.assignment
                && funding.sequence == spec.sequence
                && funding.maximum_debit == spec.maximum_debit,
            "replica funding differs from approved quote"
        );
        let job = spec.custody.as_ref().context("custody job")?;
        let bytes = plan.encode_to_vec();
        ensure!(
            bytes.len() <= 24576 && funding.encoded_len() <= 16384,
            "replica request bounds"
        );
        crate::public_requests::insert_request(
            &tx,
            &spec.intent,
            &bytes,
            &job.encode_to_vec(),
            &funding.encode_to_vec(),
        )?;
        tx.execute("INSERT INTO public_replica_attempts(id,slot,intent,provider,created) VALUES(?1,?2,?3,?4,?5)",params![id,slot,spec.intent,hex::encode(&spec.provider),at])?;
        tx.execute("UPDATE public_replica_policies SET allocated=allocated+?2,clock_floor=?3,status='RUNNING' WHERE id=?1",params![id,policy.attempt_debit,at])?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn fixture() -> (Policy, Plan, Funding) {
        use dainet_settlement::{custody_work::CustodyJob, service_work::TransferChunk};
        let payer = dainet_identity::Identity::generate().public_key().to_vec();
        let provider = dainet_identity::Identity::generate().public_key().to_vec();
        let job = CustodyJob {
            version: 1,
            genesis: vec![1; 32],
            reservation_genesis: vec![2; 32],
            assignment: vec![3; 32],
            model: vec![4; 32],
            payer: payer.clone(),
            provider: provider.clone(),
            request_nonce: vec![5; 32],
            chunks: vec![TransferChunk {
                digest: vec![6; 32],
                bytes: 7,
            }],
            lease_seconds: 30,
            response_seconds: 15,
        };
        let policy = Policy {
            version: 1,
            nonce: hex::encode([7; 32]),
            network: "test-net".into(),
            fingerprint: hex::encode([8; 32]),
            genesis: hex::encode(&job.genesis),
            reservation_genesis: hex::encode(&job.reservation_genesis),
            assignment: hex::encode(&job.assignment),
            payer: hex::encode(&payer),
            root: format!("blake3:{}", hex::encode(&job.model)),
            chunks: vec![format!("blake3:{}", hex::encode([6; 32]))],
            providers: vec![hex::encode(&provider)],
            slots: 1,
            maximum_attempts: 2,
            maximum_debit: 20,
            attempt_debit: 10,
            lease_seconds: 30,
            response_seconds: 15,
            created: 100,
            expires: 500,
        };
        let mut spec = Specification {
            version: 4,
            network: policy.network.clone(),
            fingerprint: policy.fingerprint.clone(),
            genesis: job.genesis.clone(),
            reservation_genesis: job.reservation_genesis.clone(),
            assignment: job.assignment.clone(),
            payer,
            provider,
            job: job.commitment().unwrap().to_vec(),
            custody: Some(job),
            validation: None,
            sequence: 1,
            maximum_debit: 10,
            provider_deadline: 200,
            review_deadline: 300,
            final_deadline: 400,
            ..Default::default()
        };
        spec.intent = spec.scoped_intent().unwrap();
        let funding = Funding {
            version: 3,
            genesis: spec.genesis.clone(),
            reservation_genesis: spec.reservation_genesis.clone(),
            assignment: spec.assignment.clone(),
            payer: spec.payer.clone(),
            provider: spec.provider.clone(),
            intent: spec.intent.clone(),
            job: spec.job.clone(),
            sequence: spec.sequence,
            maximum_debit: spec.maximum_debit,
            provider_deadline: spec.provider_deadline,
            review_deadline: spec.review_deadline,
            final_deadline: spec.final_deadline,
            lines: vec![],
        };
        (
            policy,
            Plan {
                specification: Some(spec),
                quotes: vec![],
            },
            funding,
        )
    }
    fn next(plan: &mut Plan, funding: &mut Funding) {
        let s = plan.specification.as_mut().unwrap();
        s.sequence += 1;
        s.intent = s.scoped_intent().unwrap();
        funding.sequence = s.sequence;
        funding.intent = s.intent.clone();
    }
    #[test]
    fn finite_budget_restart_stop_and_atomic_failure() {
        let (policy, mut plan, mut funding) = fixture();
        let path = std::env::temp_dir().join(format!("dainet-replica-{}", crate::id()));
        let id = policy.id().unwrap();
        {
            let mut j = Journal::open(&path).unwrap();
            j.approve_replica_policy(&policy, 100).unwrap();
            // An insertion failure must roll back BOTH approval and allocation.
            j.0.execute_batch("CREATE TRIGGER reject_replica_test BEFORE INSERT ON public_requests BEGIN SELECT RAISE(ABORT,'test interruption'); END;").unwrap();
            assert!(j
                .approve_replica_attempt(&id, 0, &plan, &funding, 101)
                .is_err());
            assert_eq!(j.replica_policies().unwrap()[0].allocated_ceiling, 0);
            assert!(j.public_requests(false).unwrap().is_empty());
            j.0.execute_batch("DROP TRIGGER reject_replica_test")
                .unwrap();
            j.approve_replica_attempt(&id, 0, &plan, &funding, 101)
                .unwrap();
            assert!(j
                .approve_replica_attempt(&id, 0, &plan, &funding, 101)
                .is_err());
            next(&mut plan, &mut funding);
            assert!(j
                .approve_replica_attempt(&id, 0, &plan, &funding, 102)
                .is_err());
            let old = j
                .replica_policies()
                .unwrap()
                .remove(0)
                .attempts
                .remove(0)
                .intent;
            j.finish_public_request(
                &hex::decode(old).unwrap(),
                br#"{"status":"REFUNDED","charged":0,"refunded":10}"#,
            )
            .unwrap();
        }
        {
            let mut j = Journal::open(&path).unwrap();
            assert_eq!(j.replica_policies().unwrap()[0].allocated_ceiling, 10);
            j.replica_status(&id, 150, "WAITING").unwrap();
            assert!(j
                .approve_replica_attempt(&id, 0, &plan, &funding, 149)
                .is_err());
            j.approve_replica_attempt(&id, 0, &plan, &funding, 150)
                .unwrap();
            j.finish_public_request(
                &funding.intent,
                br#"{"status":"REFUNDED","charged":0,"refunded":10}"#,
            )
            .unwrap();
            next(&mut plan, &mut funding);
            assert!(j
                .approve_replica_attempt(&id, 0, &plan, &funding, 151)
                .is_err());
            assert_eq!(j.replica_policies().unwrap()[0].allocated_ceiling, 20);
            assert!(j
                .0
                .execute("UPDATE public_replica_policies SET allocated=0", [])
                .is_err());
            j.stop_replica_policy(&id).unwrap();
            j.approve_replica_policy(&policy, 151).unwrap();
            assert!(j.replica_policies().unwrap()[0].stopped);
            assert!(j
                .approve_replica_attempt(&id, 0, &plan, &funding, 151)
                .is_err());
        }
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn exact_scope_expiry_and_stop_before_attempt() {
        let (policy, plan, funding) = fixture();
        let mut j = Journal::open(std::path::Path::new(":memory:")).unwrap();
        let id = j.approve_replica_policy(&policy, 100).unwrap();
        for mutation in 0..7 {
            let mut p = plan.clone();
            let s = p.specification.as_mut().unwrap();
            match mutation {
                0 => s.fingerprint = hex::encode([99; 32]),
                1 => s.assignment = vec![99; 32],
                2 => s.maximum_debit += 1,
                3 => s.provider = dainet_identity::Identity::generate().public_key().to_vec(),
                4 => s.custody.as_mut().unwrap().lease_seconds += 1,
                5 => s.custody.as_mut().unwrap().chunks[0].digest = vec![99; 32],
                _ => s.network = "other".into(),
            };
            assert!(j
                .approve_replica_attempt(&id, 0, &p, &funding, 101)
                .is_err());
        }
        assert!(j
            .approve_replica_attempt(&id, 0, &plan, &funding, 500)
            .is_err());
        j.stop_replica_policy(&id).unwrap();
        assert!(j
            .approve_replica_attempt(&id, 0, &plan, &funding, 101)
            .is_err());
        assert_eq!(j.replica_policies().unwrap()[0].allocated_ceiling, 0);
        assert!(j.public_requests(false).unwrap().is_empty());
    }
    #[test]
    fn concurrent_workers_allocate_once_and_stop_cancels_pending() {
        let (policy, plan, funding) = fixture();
        let path = std::env::temp_dir().join(format!("dainet-replica-race-{}", crate::id()));
        let mut j = Journal::open(&path).unwrap();
        let id = j.approve_replica_policy(&policy, 100).unwrap();
        let mut other = Journal::open(&path).unwrap();
        let gate = std::sync::Arc::new(std::sync::Barrier::new(2));
        let gate2 = gate.clone();
        let id2 = id.clone();
        let plan2 = plan.clone();
        let funding2 = funding.clone();
        let thread = std::thread::spawn(move || {
            gate2.wait();
            other
                .approve_replica_attempt(&id2, 0, &plan2, &funding2, 101)
                .is_ok()
        });
        gate.wait();
        let ours = j
            .approve_replica_attempt(&id, 0, &plan, &funding, 101)
            .is_ok();
        assert_ne!(ours, thread.join().unwrap());
        assert_eq!(j.replica_policies().unwrap()[0].allocated_ceiling, 10);
        j.stop_replica_policy(&id).unwrap();
        assert!(j.public_request(&funding.intent).unwrap().cancel);
        drop(j);
        std::fs::remove_file(path).unwrap();
    }
}
