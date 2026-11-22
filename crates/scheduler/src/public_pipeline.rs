//! Immutable finite owner consent and ordered stage dependencies. This journal
//! grants no model, peer execution, consensus or payment authority.
use crate::Journal;
use anyhow::{ensure, Context, Result};
use dainet_protocol::{
    pipeline::{Evidence, StageResult},
    public_work::Plan,
};
use dainet_settlement::{
    pipeline_work::{Parent, StageJob},
    reference_funding::{finalized_outcome, Assignment, Funding, Reservation},
};
use prost::Message;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

pub(super) fn migrate(db: &Connection) -> Result<()> {
    // Copy every existing row in the caller's migration transaction. Versioned
    // protocol admission still applies the smaller legacy service bounds.
    db.execute_batch("ALTER TABLE public_quotes RENAME TO public_quotes_before_pipeline;
    CREATE TABLE public_quotes(intent BLOB NOT NULL CHECK(length(intent)=32),role INTEGER NOT NULL,payer BLOB NOT NULL CHECK(length(payer)=32),specification BLOB NOT NULL CHECK(length(specification)<=20480),envelope BLOB NOT NULL CHECK(length(envelope)<=2048),deadline INTEGER NOT NULL,PRIMARY KEY(intent,role));
    INSERT INTO public_quotes SELECT * FROM public_quotes_before_pipeline;
    DROP TABLE public_quotes_before_pipeline;
    ALTER TABLE settlement_dispatch RENAME TO settlement_dispatch_before_pipeline;
    CREATE TABLE settlement_dispatch(intent BLOB PRIMARY KEY CHECK(length(intent)=32),payer BLOB NOT NULL CHECK(length(payer)=32),request BLOB NOT NULL CHECK(length(request)>0 AND length(request)<=24576),state TEXT NOT NULL CHECK(state IN ('QUEUED','RUNNING','SUBMITTED','FAILED','INTERRUPTED')),created INTEGER NOT NULL);
    INSERT INTO settlement_dispatch SELECT * FROM settlement_dispatch_before_pipeline;
    DROP TABLE settlement_dispatch_before_pipeline;
    CREATE TABLE IF NOT EXISTS public_pipeline_parents(id BLOB PRIMARY KEY CHECK(length(id)=32),terms BLOB NOT NULL CHECK(length(terms)<=6144),created INTEGER NOT NULL,stopped INTEGER NOT NULL DEFAULT 0,allocated INTEGER NOT NULL DEFAULT 0);
    CREATE TABLE IF NOT EXISTS public_pipeline_stages(parent BLOB NOT NULL CHECK(length(parent)=32),ordinal INTEGER NOT NULL CHECK(ordinal>=0 AND ordinal<8),job BLOB NOT NULL CHECK(length(job)<=16384),intent BLOB NOT NULL CHECK(length(intent) IN (0,32)),events BLOB NOT NULL DEFAULT X'' CHECK(length(events)<=12288),outcome BLOB NOT NULL DEFAULT X'' CHECK(length(outcome)<=1024),PRIMARY KEY(parent,ordinal));
    CREATE UNIQUE INDEX IF NOT EXISTS public_pipeline_paid_intent ON public_pipeline_stages(intent) WHERE length(intent)>0;
    CREATE TRIGGER IF NOT EXISTS pipeline_parent_immutable BEFORE UPDATE OF id,terms,created ON public_pipeline_parents BEGIN SELECT RAISE(ABORT,'immutable pipeline consent'); END;
    CREATE TRIGGER IF NOT EXISTS pipeline_parent_monotonic BEFORE UPDATE ON public_pipeline_parents WHEN NEW.allocated<OLD.allocated OR NEW.stopped<OLD.stopped BEGIN SELECT RAISE(ABORT,'pipeline consent rollback'); END;
    CREATE TRIGGER IF NOT EXISTS pipeline_parent_preserved BEFORE DELETE ON public_pipeline_parents BEGIN SELECT RAISE(ABORT,'preserve pipeline consent'); END;
    CREATE TRIGGER IF NOT EXISTS pipeline_stage_immutable BEFORE UPDATE OF parent,ordinal,job,intent ON public_pipeline_stages BEGIN SELECT RAISE(ABORT,'immutable pipeline stage'); END;
    CREATE TRIGGER IF NOT EXISTS pipeline_result_immutable BEFORE UPDATE OF events ON public_pipeline_stages WHEN length(OLD.events)>0 AND NEW.events!=OLD.events BEGIN SELECT RAISE(ABORT,'immutable pipeline result'); END;
    CREATE TRIGGER IF NOT EXISTS pipeline_outcome_immutable BEFORE UPDATE OF outcome ON public_pipeline_stages WHEN length(OLD.outcome)>0 AND NEW.outcome!=OLD.outcome BEGIN SELECT RAISE(ABORT,'immutable pipeline outcome'); END;
    CREATE TRIGGER IF NOT EXISTS pipeline_stage_preserved BEFORE DELETE ON public_pipeline_stages BEGIN SELECT RAISE(ABORT,'preserve pipeline stage'); END;")?;
    Ok(())
}

pub struct Stage {
    pub job: StageJob,
    pub intent: Vec<u8>,
    pub events: Vec<u8>,
    pub outcome: Vec<u8>,
}
pub struct Record {
    pub parent: Parent,
    pub created: u64,
    pub stopped: bool,
    pub allocated: u64,
    pub stages: Vec<Stage>,
}
pub(super) fn read(db: &Connection, id: &[u8]) -> Result<Record> {
    let (terms, created, stopped, allocated): (Vec<u8>, u64, bool, u64) = db.query_row(
        "SELECT terms,created,stopped,allocated FROM public_pipeline_parents WHERE id=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let parent = Parent::decode_canonical(&terms)?;
    ensure!(parent.commitment()? == id, "pipeline consent integrity");
    let mut q = db.prepare("SELECT ordinal,job,intent,events,outcome FROM public_pipeline_stages WHERE parent=?1 ORDER BY ordinal LIMIT 9")?;
    let rows = q
        .query_map([id], |r| {
            Ok((
                r.get::<_, u32>(0)?,
                r.get::<_, Vec<u8>>(1)?,
                r.get::<_, Vec<u8>>(2)?,
                r.get::<_, Vec<u8>>(3)?,
                r.get::<_, Vec<u8>>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut stages = Vec::new();
    let mut next = Some(first(&parent));
    let mut total = 0u64;
    let mut prompt_tokens = None;
    for (index, (ordinal, bytes, intent, events, outcome)) in rows.into_iter().enumerate() {
        let job = StageJob::decode_canonical(&bytes)?;
        ensure!(
            ordinal as usize == index && next.as_ref() == Some(&job),
            "pipeline dependency history"
        );
        let local = parent.hybrid && job.stage == 1;
        ensure!(
            if local {
                intent.is_empty()
            } else {
                intent.len() == 32
            },
            "pipeline stage funding history"
        );
        total = total
            .checked_add(parent.stage_ceilings[job.stage as usize - 1])
            .context("pipeline allocation overflow")?;
        next = if events.is_empty() {
            None
        } else {
            let result = StageResult::from_events(&job, &events)?;
            ensure!(
                prompt_tokens.is_none_or(|n| n == result.input_tokens()),
                "pipeline prompt token count changed"
            );
            prompt_tokens = Some(result.input_tokens());
            result.next_job(&job)?
        };
        stages.push(Stage {
            job,
            intent,
            events,
            outcome,
        });
    }
    ensure!(
        total == allocated && allocated <= parent.maximum_debit,
        "pipeline allocated ceiling integrity"
    );
    Ok(Record {
        parent,
        created,
        stopped,
        allocated,
        stages,
    })
}
fn first(parent: &Parent) -> StageJob {
    StageJob {
        version: 1,
        parent: Some(parent.clone()),
        stage: 1,
        ..Default::default()
    }
}
impl Record {
    pub fn next_job(&self, at: u64) -> Result<Option<StageJob>> {
        ensure!(
            !self.stopped && at >= self.created && at < self.parent.expires_at,
            "pipeline stopped or expired"
        );
        match self.stages.last() {
            None => Ok(Some(first(&self.parent))),
            Some(stage)
                if stage.events.is_empty()
                    || (!stage.intent.is_empty() && stage.outcome.is_empty()) =>
            {
                Ok(None)
            }
            Some(stage) => {
                StageResult::from_events(&stage.job, &stage.events)?.next_job(&stage.job)
            }
        }
    }
}
impl Journal {
    pub fn approve_pipeline(&mut self, parent: &Parent, at: u64) -> Result<Vec<u8>> {
        let id = parent.commitment()?.to_vec();
        ensure!(
            at > 0 && at < parent.expires_at && parent.expires_at - at <= 3600,
            "pipeline approval expiry"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        crate::replica_history::touch(&tx, &parent.payer, at)?;
        let old: Option<Vec<u8>> = tx
            .query_row(
                "SELECT terms FROM public_pipeline_parents WHERE id=?1",
                [&id],
                |r| r.get(0),
            )
            .optional()?;
        let terms = parent.encode_to_vec();
        if let Some(old) = old {
            ensure!(old == terms, "pipeline consent changed");
        } else {
            let count: u64 =
                tx.query_row("SELECT count(*) FROM public_pipeline_parents", [], |r| {
                    r.get(0)
                })?;
            ensure!(count < 128, "pipeline history capacity; preserve consent");
            tx.execute(
                "INSERT INTO public_pipeline_parents(id,terms,created) VALUES(?1,?2,?3)",
                params![id, terms, at],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }
    pub fn pipeline(&self, id: &[u8]) -> Result<Record> {
        read(&self.0, id)
    }
    pub fn pipeline_ids(&self) -> Result<Vec<Vec<u8>>> {
        let mut q = self
            .0
            .prepare("SELECT id FROM public_pipeline_parents ORDER BY rowid DESC LIMIT 128")?;
        let values = q
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(values)
    }
    pub fn stop_pipeline(&mut self, id: &[u8]) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            tx.execute(
                "UPDATE public_pipeline_parents SET stopped=1 WHERE id=?1",
                [id]
            )? == 1,
            "unknown pipeline"
        );
        tx.execute("UPDATE public_requests SET cancel=1 WHERE length(outcome)=0 AND intent IN (SELECT intent FROM public_pipeline_stages WHERE parent=?1)", [id])?;
        tx.commit()?;
        Ok(())
    }
    /// Signed prices/fresh authority are independently verified by the caller.
    /// The full stage ceiling and requester insertion commit together.
    pub fn approve_pipeline_stage(
        &mut self,
        id: &[u8],
        plan: &Plan,
        funding: &Funding,
        at: u64,
    ) -> Result<()> {
        let spec = plan
            .specification
            .as_ref()
            .context("pipeline specification")?;
        let job = spec.pipeline.as_ref().context("pipeline stage")?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let record = read(&tx, id)?;
        crate::replica_history::touch(&tx, &record.parent.payer, at)?;
        ensure!(
            record.next_job(at)?.as_ref() == Some(job),
            "pipeline stage is not next"
        );
        ensure!(
            !(record.parent.hybrid && job.stage == 1),
            "hybrid local work cannot be paid"
        );
        ensure!(
            spec.version == 6
                && spec.transfer.is_none()
                && spec.custody.is_none()
                && spec.validation.is_none()
                && spec.genesis == record.parent.genesis
                && spec.reservation_genesis == record.parent.reservation_genesis
                && spec.assignment == record.parent.assignment
                && spec.payer == record.parent.payer
                && spec.provider == job.provider()?
                && spec.fingerprint == hex::encode(&record.parent.profile)
                && spec.job == job.commitment()?
                && spec.maximum_output_tokens == 0
                && spec.maximum_debit == record.parent.stage_ceilings[job.stage as usize - 1]
                && spec.intent == spec.scoped_intent()?,
            "pipeline quote exceeds approved scope"
        );
        ensure!(
            funding.version == 3
                && funding.genesis == spec.genesis
                && funding.reservation_genesis == spec.reservation_genesis
                && funding.assignment == spec.assignment
                && funding.payer == spec.payer
                && funding.provider == spec.provider
                && funding.intent == spec.intent
                && funding.job == spec.job
                && funding.sequence == spec.sequence
                && funding.maximum_debit == spec.maximum_debit
                && funding.provider_deadline == spec.provider_deadline
                && funding.review_deadline == spec.review_deadline
                && funding.final_deadline == spec.final_deadline,
            "pipeline funding differs from approval"
        );
        let bytes = plan.encode_to_vec();
        ensure!(
            bytes.len() <= 24576 && funding.encoded_len() <= 16384,
            "pipeline request bounds"
        );
        crate::public_requests::insert_request(
            &tx,
            &spec.intent,
            &bytes,
            &job.encode_to_vec(),
            &funding.encode_to_vec(),
        )?;
        insert_stage(&tx, id, &record, job, &spec.intent)?;
        tx.commit()?;
        Ok(())
    }
    /// Reserve local hybrid execution once before starting a worker. A crash
    /// before its saved completion leaves a pending stage, never a fresh attempt.
    pub fn begin_pipeline_local(&mut self, id: &[u8], job: &StageJob, at: u64) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let record = read(&tx, id)?;
        crate::replica_history::touch(&tx, &record.parent.payer, at)?;
        ensure!(
            record.parent.hybrid && job.stage == 1 && record.next_job(at)?.as_ref() == Some(job),
            "pipeline local stage scope"
        );
        insert_stage(&tx, id, &record, job, &[])?;
        tx.commit()?;
        Ok(())
    }
    /// Only the caller's actual local hybrid worker supplies these bytes.
    /// They cannot authorize payment or remote-stage acceptance.
    pub fn finish_pipeline_local(
        &mut self,
        id: &[u8],
        job: &StageJob,
        events: &[u8],
    ) -> Result<()> {
        ensure!(
            job.validate()?.hybrid && job.stage == 1,
            "pipeline local result scope"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        save_result(&tx, id, job, &[], events)?;
        tx.commit()?;
        Ok(())
    }
    /// Use only the journal's already authenticated closed reservation and original
    /// assignment. A caller's result, signature or outcome JSON is insufficient.
    pub fn finish_pipeline_paid(&mut self, id: &[u8], evidence: &Evidence) -> Result<()> {
        let job = evidence.job.as_ref().context("pipeline evidence job")?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (height, bytes, assignment): (u64, Vec<u8>, Vec<u8>) = tx.query_row(
            "SELECT c.height,c.reservation,a.assignment FROM settlement_closed c JOIN settlement_closed_assignments a USING(intent) WHERE c.intent=?1", [&evidence.intent],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let reservation = Reservation::decode(bytes.as_slice())?;
        let assignment = Assignment::decode(assignment.as_slice())?;
        evidence.verify_funding(&assignment, &reservation)?;
        ensure!(
            finalized_outcome(&reservation, height)?.0,
            "pipeline stage not finally accepted"
        );
        let decision = reservation
            .adjudication
            .as_ref()
            .or(reservation.review.as_ref())
            .and_then(|c| c.decision.as_ref())
            .context("pipeline decision")?;
        let commitment = evidence.commitment()?;
        ensure!(
            decision.accepted
                && decision.provider_units == 1
                && decision.provider_result == commitment
                && decision.expected_result == commitment
                && reservation.result == commitment
                && reservation.adjudication_conflict.is_empty(),
            "pipeline accepted result mismatch"
        );
        save_result(&tx, id, job, &evidence.intent, &evidence.events)?;
        tx.commit()?;
        Ok(())
    }
}
fn insert_stage(
    tx: &rusqlite::Transaction<'_>,
    id: &[u8],
    record: &Record,
    job: &StageJob,
    intent: &[u8],
) -> Result<()> {
    let ceiling = record.parent.stage_ceilings[job.stage as usize - 1];
    ensure!(
        record
            .allocated
            .checked_add(ceiling)
            .is_some_and(|n| n <= record.parent.maximum_debit),
        "pipeline budget exhausted"
    );
    tx.execute(
        "INSERT INTO public_pipeline_stages(parent,ordinal,job,intent) VALUES(?1,?2,?3,?4)",
        params![id, record.stages.len() as u32, job.encode_to_vec(), intent],
    )?;
    tx.execute(
        "UPDATE public_pipeline_parents SET allocated=allocated+?2 WHERE id=?1",
        params![id, ceiling],
    )?;
    Ok(())
}
fn save_result(
    tx: &rusqlite::Transaction<'_>,
    id: &[u8],
    job: &StageJob,
    intent: &[u8],
    events: &[u8],
) -> Result<()> {
    StageResult::from_events(job, events)?;
    let record = read(tx, id)?;
    let ordinal = job.generated.len() / 4 * 2 + job.stage as usize - 1;
    let stage = record
        .stages
        .get(ordinal)
        .context("pipeline result has no admitted stage")?;
    ensure!(
        stage.job == *job
            && stage.intent == intent
            && (stage.events.is_empty() || stage.events == events),
        "pipeline result scope or conflict"
    );
    if let Some(first) = record.stages.first().filter(|s| !s.events.is_empty()) {
        ensure!(
            StageResult::from_events(&first.job, &first.events)?.input_tokens()
                == StageResult::from_events(job, events)?.input_tokens(),
            "pipeline prompt token count changed"
        );
    }
    tx.execute(
        "UPDATE public_pipeline_stages SET events=?3 WHERE parent=?1 AND ordinal=?2",
        params![id, ordinal as u32, events],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dainet_identity::Identity;
    use dainet_protocol::{public_work::Specification, runtime::Event};
    fn parent(hybrid: bool) -> Parent {
        let payer = Identity::generate().public_key().to_vec();
        Parent {
            version: 1,
            genesis: vec![1; 32],
            reservation_genesis: vec![2; 32],
            assignment: vec![3; 32],
            model: vec![4; 32],
            adapter: vec![5; 32],
            providers: vec![
                if hybrid {
                    payer.clone()
                } else {
                    Identity::generate().public_key().to_vec()
                },
                Identity::generate().public_key().to_vec(),
            ],
            payer,
            nonce: vec![6; 32],
            prompt: "hello".into(),
            max_tokens: 2,
            hybrid,
            stage_ceilings: vec![if hybrid { 0 } else { 10 }, 10],
            maximum_debit: if hybrid { 20 } else { 40 },
            expires_at: 1000,
            profile: vec![7; 32],
        }
    }
    fn plan(job: &StageJob) -> (Plan, Funding) {
        let p = job.validate().unwrap();
        let mut spec = Specification {
            version: 6,
            network: "test".into(),
            fingerprint: hex::encode(&p.profile),
            genesis: p.genesis.clone(),
            reservation_genesis: p.reservation_genesis.clone(),
            assignment: p.assignment.clone(),
            payer: p.payer.clone(),
            provider: job.provider().unwrap().to_vec(),
            job: job.commitment().unwrap().to_vec(),
            maximum_debit: p.stage_ceilings[job.stage as usize - 1],
            sequence: 1,
            provider_deadline: 200,
            review_deadline: 300,
            final_deadline: 400,
            pipeline: Some(job.clone()),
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
            maximum_debit: spec.maximum_debit,
            sequence: spec.sequence,
            provider_deadline: spec.provider_deadline,
            review_deadline: spec.review_deadline,
            final_deadline: spec.final_deadline,
            lines: vec![],
        };
        (
            Plan {
                specification: Some(spec),
                quotes: vec![],
            },
            funding,
        )
    }
    fn transcript(stage: u32) -> Vec<u8> {
        let mut bytes = vec![];
        for kind in [1, 2] {
            Event {
                version: 1,
                job_id: "ab".repeat(16),
                kind,
                input_tokens: 2,
                generated_tokens: 1,
                activation: if kind == 1 && stage == 1 {
                    vec![0; 256]
                } else {
                    vec![]
                },
                token_id: if kind == 1 && stage == 2 { 3 } else { 0 },
                ..Default::default()
            }
            .encode_length_delimited(&mut bytes)
            .unwrap();
        }
        bytes
    }
    #[test]
    fn finite_stage_allocation_is_atomic_and_never_reset_by_restart_stop_or_refund() {
        let path = std::env::temp_dir().join(format!("pipeline-budget-{}", crate::id()));
        let parent = parent(false);
        let mut j = Journal::open(&path).unwrap();
        let id = j.approve_pipeline(&parent, 100).unwrap();
        let job = j.pipeline(&id).unwrap().next_job(101).unwrap().unwrap();
        let (plan, funding) = plan(&job);
        j.0.execute_batch("CREATE TRIGGER fail_pipeline_test BEFORE INSERT ON public_requests BEGIN SELECT RAISE(ABORT,'simulated interruption'); END;").unwrap();
        assert!(j.approve_pipeline_stage(&id, &plan, &funding, 101).is_err());
        assert_eq!(j.pipeline(&id).unwrap().allocated, 0);
        assert!(j.pipeline(&id).unwrap().stages.is_empty());
        j.0.execute_batch("DROP TRIGGER fail_pipeline_test;")
            .unwrap();
        j.approve_pipeline_stage(&id, &plan, &funding, 101).unwrap();
        assert!(j.approve_pipeline_stage(&id, &plan, &funding, 101).is_err());
        assert!(j.pipeline(&id).unwrap().next_job(101).unwrap().is_none());
        assert!(j.finish_pipeline_local(&id, &job, &transcript(1)).is_err());
        j.finish_public_request(
            &funding.intent,
            br#"{"accepted":true,"charged":0,"refunded":10}"#,
        )
        .unwrap();
        // Neither outcome JSON nor a transcript substitutes for authenticated
        // closed state and the exact independently accepted evidence.
        let evidence = Evidence::from_events(Evidence {
            version: 6,
            job: Some(job.clone()),
            intent: funding.intent.clone(),
            work_id: dainet_settlement::reference_funding::scoped_work_id(
                &funding.intent,
                1,
                job.provider().unwrap(),
            )
            .unwrap(),
            start_nonce: vec![8; 32],
            events: transcript(1),
            result: vec![],
        })
        .unwrap();
        assert!(j.finish_pipeline_paid(&id, &evidence).is_err());
        drop(j);
        let mut j = Journal::open(&path).unwrap();
        assert_eq!(j.pipeline(&id).unwrap().allocated, 10);
        assert!(j.pipeline(&id).unwrap().next_job(102).unwrap().is_none());
        j.stop_pipeline(&id).unwrap();
        j.approve_pipeline(&parent, 102).unwrap();
        assert!(j.pipeline(&id).unwrap().stopped);
        assert!(j.approve_pipeline_stage(&id, &plan, &funding, 102).is_err());
        for sql in [
            "UPDATE public_pipeline_parents SET allocated=0",
            "UPDATE public_pipeline_parents SET stopped=0",
            "DELETE FROM public_pipeline_stages",
            "DELETE FROM public_pipeline_parents",
        ] {
            assert!(j.0.execute(sql, []).is_err());
        }
        drop(j);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn expired_pipeline_consent_is_signed_archived_and_replay_floored() {
        let path = std::env::temp_dir().join(format!("pipeline-history-{}", crate::id()));
        let owner = Identity::generate();
        let mut j = Journal::open(&path).unwrap();
        let mut first = None;
        for nonce in 0..128u8 {
            let mut value = parent(false);
            value.payer = owner.public_key().to_vec();
            value.providers[0] = Identity::generate().public_key().to_vec();
            value.nonce = vec![nonce.saturating_add(1); 32];
            let id = j.approve_pipeline(&value, 100).unwrap();
            first.get_or_insert((id, value));
        }
        assert_eq!(j.retire_pipeline_history(&owner, 1001).unwrap(), 2);
        let bytes = j.export_pipeline_history(&owner.public_key()).unwrap();
        let summary = crate::pipeline_history::verify_export(&bytes, &owner.public_key()).unwrap();
        assert_eq!(summary.retired_parents, 2);
        assert_eq!(j.pipeline_ids().unwrap().len(), 126);
        let mut next = parent(false);
        next.payer = owner.public_key().to_vec();
        next.providers[0] = Identity::generate().public_key().to_vec();
        next.nonce = vec![200; 32];
        next.expires_at = 2000;
        j.approve_pipeline(&next, 1002).unwrap();
        assert_eq!(j.pipeline_ids().unwrap().len(), 127);
        let (id, original) = first.unwrap();
        assert!(j.approve_pipeline(&original, 1001).is_err());
        assert!(j.pipeline(&id).is_err());
        let mut tampered = bytes;
        let last = tampered.len() - 2;
        tampered[last] = if tampered[last] == b'0' { b'1' } else { b'0' };
        assert!(crate::pipeline_history::verify_export(&tampered, &owner.public_key()).is_err());
        drop(j);
        let j = Journal::open(&path).unwrap();
        assert_eq!(
            crate::pipeline_history::verify_export(
                &j.export_pipeline_history(&owner.public_key()).unwrap(),
                &owner.public_key()
            )
            .unwrap()
            .retired_parents,
            2
        );
        drop(j);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn hybrid_exact_dependencies_clock_expiry_and_concurrent_allocation() {
        let path = std::env::temp_dir().join(format!("pipeline-hybrid-{}", crate::id()));
        let parent = parent(true);
        let mut j = Journal::open(&path).unwrap();
        let id = j.approve_pipeline(&parent, 100).unwrap();
        let first = j.pipeline(&id).unwrap().next_job(100).unwrap().unwrap();
        assert!(j
            .finish_pipeline_local(&id, &first, &transcript(1))
            .is_err());
        j.begin_pipeline_local(&id, &first, 101).unwrap();
        assert!(j.begin_pipeline_local(&id, &first, 101).is_err());
        j.finish_pipeline_local(&id, &first, &transcript(1))
            .unwrap();
        j.finish_pipeline_local(&id, &first, &transcript(1))
            .unwrap();
        let second = j.pipeline(&id).unwrap().next_job(102).unwrap().unwrap();
        assert_eq!(second.stage, 2);
        assert_eq!(second.activation, vec![0; 256]);
        assert_eq!(
            second.previous_result,
            StageResult::from_events(&first, &transcript(1))
                .unwrap()
                .commitment()
        );
        let (plan, funding) = plan(&second);
        for change in 0..6 {
            let mut bad = plan.clone();
            let spec = bad.specification.as_mut().unwrap();
            match change {
                0 => spec.maximum_debit += 1,
                1 => spec.fingerprint = "00".repeat(32),
                2 => spec.pipeline.as_mut().unwrap().previous_result[0] ^= 1,
                3 => spec.pipeline.as_mut().unwrap().activation[0] ^= 1,
                4 => {
                    spec.pipeline
                        .as_mut()
                        .unwrap()
                        .parent
                        .as_mut()
                        .unwrap()
                        .nonce[0] ^= 1
                }
                _ => spec.sequence += 1,
            };
            assert!(j.approve_pipeline_stage(&id, &bad, &funding, 102).is_err());
        }
        assert!(j.approve_pipeline_stage(&id, &plan, &funding, 100).is_err());
        assert!(j
            .approve_pipeline_stage(&id, &plan, &funding, 1000)
            .is_err());
        let mut other = Journal::open(&path).unwrap();
        let gate = std::sync::Arc::new(std::sync::Barrier::new(2));
        let gate2 = gate.clone();
        let id2 = id.clone();
        let plan2 = plan.clone();
        let funding2 = funding.clone();
        let t = std::thread::spawn(move || {
            gate2.wait();
            other
                .approve_pipeline_stage(&id2, &plan2, &funding2, 102)
                .is_ok()
        });
        gate.wait();
        assert_ne!(
            j.approve_pipeline_stage(&id, &plan, &funding, 102).is_ok(),
            t.join().unwrap()
        );
        assert_eq!(j.pipeline(&id).unwrap().allocated, 10);
        j.stop_pipeline(&id).unwrap();
        assert!(j.public_request(&funding.intent).unwrap().cancel);
        drop(j);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn quote_migration_preserves_legacy_rows_and_dispatch_scope_guards() {
        let path = std::env::temp_dir().join(format!("pipeline-migration-{}", crate::id()));
        let j = Journal::open(&path).unwrap();
        // Recreate only the prior schema in this disposable fixture. Real
        // migration performs no truncation and retains every old row.
        j.0.execute_batch("DELETE FROM work_metadata WHERE version=8;
        DROP TABLE public_pipeline_parents; DROP TABLE public_pipeline_stages;
        DROP TABLE public_quotes;
        CREATE TABLE public_quotes(intent BLOB NOT NULL CHECK(length(intent)=32),role INTEGER NOT NULL,payer BLOB NOT NULL CHECK(length(payer)=32),specification BLOB NOT NULL CHECK(length(specification)<=2048),envelope BLOB NOT NULL CHECK(length(envelope)<=2048),deadline INTEGER NOT NULL,PRIMARY KEY(intent,role));").unwrap();
        j.0.execute(
            "INSERT INTO public_quotes VALUES(?1,1,?2,?3,?4,100)",
            params![
                vec![1u8; 32],
                vec![2u8; 32],
                b"old specification",
                b"old quote"
            ],
        )
        .unwrap();
        j.0.execute(
            "INSERT INTO settlement_dispatch VALUES(?1,?2,?3,'QUEUED',100)",
            params![vec![1u8; 32], vec![2u8; 32], b"old dispatch"],
        )
        .unwrap();
        drop(j);
        let j = Journal::open(&path).unwrap();
        assert_eq!(
            j.issued_quote(&[1; 32], 1).unwrap().unwrap(),
            (b"old specification".to_vec(), b"old quote".to_vec())
        );
        assert_eq!(
            j.transfer_dispatch(&[1; 32]).unwrap().unwrap(),
            b"old dispatch"
        );
        let count: u32 = j.0.query_row("SELECT count(*) FROM sqlite_master WHERE type='trigger' AND name IN ('settlement_dispatch_scope_insert','settlement_dispatch_scope_update')",[],|r|r.get(0)).unwrap();
        assert_eq!(count, 2);
        drop(j);
        std::fs::remove_file(path).unwrap();
    }
}
