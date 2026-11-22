//! Signed local audit of expired pipeline consent. Never financial or execution
//! authority. This additive module is wired only with its journal migration.
use crate::{
    public_pipeline::{Record, Stage},
    Journal,
};
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use dainet_protocol::pipeline::StageResult;
use dainet_settlement::pipeline_work::{Parent, StageJob};
use ed25519_dalek::{Signature, VerifyingKey};
use prost::Message;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

const DOMAIN: &[u8] = b"dainet/local-pipeline-consent-history/v1\0";
const MAX_BATCH: usize = 2 * 1024 * 1024;
pub const MAX_EXPORT: usize = 130 * 1024 * 1024;
type Head = (Vec<u8>, u64, Vec<u8>, u64);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ArchivedStage {
    job: String,
    intent: String,
    events: String,
    outcome: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ArchivedParent {
    id: String,
    terms: String,
    created: u64,
    stopped: bool,
    allocated: u64,
    stages: Vec<ArchivedStage>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    version: u32,
    owner: String,
    ordinal: u64,
    previous: String,
    clock: u64,
    retired: u64,
    parents: Vec<ArchivedParent>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SignedBatch {
    payload: String,
    signature: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    version: u32,
    owner: String,
    ordinal: u64,
    digest: String,
    records: Vec<SignedBatch>,
}
#[derive(Serialize)]
pub struct Summary {
    pub retained_batches: usize,
    pub latest_ordinal: u64,
    pub retired_parents: u64,
    pub checksum: String,
}

pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS pipeline_history_head(id INTEGER PRIMARY KEY CHECK(id=1),owner BLOB NOT NULL CHECK(length(owner)=32),ordinal INTEGER NOT NULL,digest BLOB NOT NULL CHECK(length(digest)=32),retired INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS pipeline_history_archives(ordinal INTEGER PRIMARY KEY,payload BLOB NOT NULL CHECK(length(payload)<=2097152),signature BLOB NOT NULL CHECK(length(signature)=64));
    CREATE TABLE IF NOT EXISTS pipeline_history_permit(id BLOB PRIMARY KEY CHECK(length(id)=32));
    CREATE TRIGGER IF NOT EXISTS pipeline_history_head_no_delete BEFORE DELETE ON pipeline_history_head BEGIN SELECT RAISE(ABORT,'preserve pipeline history head'); END;
    CREATE TRIGGER IF NOT EXISTS pipeline_history_head_monotonic BEFORE UPDATE ON pipeline_history_head WHEN NEW.owner!=OLD.owner OR NEW.ordinal<OLD.ordinal OR NEW.retired<OLD.retired BEGIN SELECT RAISE(ABORT,'pipeline history rollback'); END;
    CREATE TRIGGER IF NOT EXISTS pipeline_history_archive_no_update BEFORE UPDATE ON pipeline_history_archives BEGIN SELECT RAISE(ABORT,'immutable pipeline archive'); END;
    CREATE TRIGGER IF NOT EXISTS pipeline_history_archive_no_delete BEFORE DELETE ON pipeline_history_archives WHEN OLD.ordinal>(SELECT ordinal-32 FROM pipeline_history_head WHERE id=1) BEGIN SELECT RAISE(ABORT,'retained pipeline archive'); END;
    DROP TRIGGER IF EXISTS pipeline_parent_preserved;
    DROP TRIGGER IF EXISTS pipeline_stage_preserved;
    CREATE TRIGGER pipeline_parent_preserved BEFORE DELETE ON public_pipeline_parents WHEN NOT EXISTS(SELECT 1 FROM pipeline_history_permit WHERE id=OLD.id) BEGIN SELECT RAISE(ABORT,'preserve pipeline consent'); END;
    CREATE TRIGGER pipeline_stage_preserved BEFORE DELETE ON public_pipeline_stages WHEN NOT EXISTS(SELECT 1 FROM pipeline_history_permit WHERE id=OLD.parent) BEGIN SELECT RAISE(ABORT,'preserve pipeline stage'); END;")?;
    Ok(())
}
fn head(db: &Connection) -> Result<Option<Head>> {
    Ok(db
        .query_row(
            "SELECT owner,ordinal,digest,retired FROM pipeline_history_head WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?)
}
fn eligible(r: &Record, at: u64) -> bool {
    at >= r.parent.expires_at
        && at >= r.created
        && r.stages.iter().all(|s| {
            if s.intent.is_empty() {
                r.stopped || !s.events.is_empty()
            } else {
                !s.outcome.is_empty()
                    && serde_json::from_slice::<serde_json::Value>(&s.outcome)
                        .is_ok_and(|v| v["accepted"] != true || !s.events.is_empty())
            }
        })
}
impl ArchivedParent {
    fn from_record(id: &[u8], r: &Record) -> Self {
        Self {
            id: hex::encode(id),
            terms: hex::encode(r.parent.encode_to_vec()),
            created: r.created,
            stopped: r.stopped,
            allocated: r.allocated,
            stages: r
                .stages
                .iter()
                .map(|s| ArchivedStage {
                    job: hex::encode(s.job.encode_to_vec()),
                    intent: hex::encode(&s.intent),
                    events: hex::encode(&s.events),
                    outcome: hex::encode(&s.outcome),
                })
                .collect(),
        }
    }
    fn validate(&self, owner: &[u8; 32], at: u64) -> Result<()> {
        ensure!(
            self.terms.len() <= 12288 && self.stages.len() <= 8,
            "pipeline archive record bounds"
        );
        let parent = Parent::decode_canonical(&hex::decode(&self.terms)?)?;
        ensure!(
            parent.payer == owner
                && self.id == hex::encode(parent.commitment()?)
                && self.created > 0
                && self.created < parent.expires_at,
            "pipeline archive owner/identity/time"
        );
        let mut next = Some(StageJob {
            version: 1,
            parent: Some(parent.clone()),
            stage: 1,
            ..Default::default()
        });
        let mut allocated = 0u64;
        let mut stages = Vec::new();
        let mut prompt_tokens = None;
        for s in &self.stages {
            ensure!(
                s.job.len() <= 32768
                    && s.intent.len() <= 64
                    && s.events.len() <= 24576
                    && s.outcome.len() <= 2048,
                "pipeline archived stage bounds"
            );
            let job = StageJob::decode_canonical(&hex::decode(&s.job)?)?;
            ensure!(
                next.as_ref() == Some(&job),
                "pipeline archived dependency chain"
            );
            let intent = hex::decode(&s.intent)?;
            let events = hex::decode(&s.events)?;
            let outcome = hex::decode(&s.outcome)?;
            ensure!(
                if parent.hybrid && job.stage == 1 {
                    intent.is_empty() && outcome.is_empty()
                } else {
                    intent.len() == 32
                },
                "pipeline archived funding scope"
            );
            allocated = allocated
                .checked_add(parent.stage_ceilings[job.stage as usize - 1])
                .context("pipeline archive ceiling overflow")?;
            next = if events.is_empty() {
                None
            } else {
                let result = StageResult::from_events(&job, &events)?;
                ensure!(
                    prompt_tokens.is_none_or(|n| n == result.input_tokens()),
                    "pipeline archive prompt context"
                );
                prompt_tokens = Some(result.input_tokens());
                result.next_job(&job)?
            };
            if !outcome.is_empty() {
                ensure!(
                    crate::public_replicas::outcome_summary(&outcome)? == outcome,
                    "pipeline archive outcome summary"
                );
            }
            stages.push(Stage {
                job,
                intent,
                events,
                outcome,
            });
        }
        let record = Record {
            parent,
            created: self.created,
            stopped: self.stopped,
            allocated: self.allocated,
            stages,
        };
        ensure!(
            allocated == record.allocated
                && allocated <= record.parent.maximum_debit
                && eligible(&record, at),
            "pipeline archive incomplete or unexpired consent"
        );
        Ok(())
    }
}
fn verify_batch(payload: &[u8], signature: &[u8], owner: &[u8; 32]) -> Result<Batch> {
    ensure!(payload.len() <= MAX_BATCH, "pipeline archive batch bound");
    VerifyingKey::from_bytes(owner)?.verify_strict(
        &[DOMAIN, payload].concat(),
        &Signature::from_slice(signature)?,
    )?;
    let batch: Batch = serde_json::from_slice(payload)?;
    ensure!(
        serde_json::to_vec(&batch)? == payload
            && batch.version == 1
            && batch.owner == hex::encode(owner)
            && batch.ordinal > 0
            && batch.clock <= i64::MAX as u64
            && (1..=2).contains(&batch.parents.len())
            && batch.retired >= batch.parents.len() as u64,
        "pipeline archive batch scope"
    );
    let mut ids = std::collections::BTreeSet::new();
    for parent in &batch.parents {
        parent.validate(owner, batch.clock)?;
        ensure!(ids.insert(&parent.id), "duplicate archived parent");
    }
    Ok(batch)
}
pub fn verify_export(bytes: &[u8], owner: &[u8; 32]) -> Result<Summary> {
    ensure!(bytes.len() <= MAX_EXPORT, "pipeline export bound");
    let value: Export = serde_json::from_slice(bytes)?;
    ensure!(
        value.version == 1
            && value.owner == hex::encode(owner)
            && value.records.len() == value.ordinal.min(32) as usize,
        "pipeline export scope/count"
    );
    let mut previous = None;
    let mut clock = 0;
    let mut retired = 0;
    for (index, r) in value.records.iter().enumerate() {
        ensure!(
            r.payload.len() <= MAX_BATCH * 2 && r.signature.len() == 128,
            "pipeline export record bound"
        );
        let payload = hex::decode(&r.payload)?;
        let batch = verify_batch(&payload, &hex::decode(&r.signature)?, owner)?;
        ensure!(
            batch.ordinal == value.ordinal.saturating_sub(32) + index as u64 + 1
                && batch.clock >= clock,
            "pipeline archive order/clock"
        );
        if let Some(previous) = &previous {
            ensure!(
                &batch.previous == previous
                    && batch.retired == retired + batch.parents.len() as u64,
                "pipeline archive chain/count"
            );
        } else if batch.ordinal == 1 {
            ensure!(
                batch.previous == hex::encode([0; 32])
                    && batch.retired == batch.parents.len() as u64,
                "pipeline archive origin"
            );
        } else {
            ensure!(
                batch.previous.len() == 64 && hex::decode(&batch.previous)?.len() == 32,
                "pipeline archive predecessor"
            );
        }
        previous = Some(hex::encode(blake3::hash(&payload).as_bytes()));
        clock = batch.clock;
        retired = batch.retired;
    }
    ensure!(
        previous.unwrap_or_else(|| hex::encode([0; 32])) == value.digest,
        "pipeline archive head mismatch"
    );
    Ok(Summary {
        retained_batches: value.records.len(),
        latest_ordinal: value.ordinal,
        retired_parents: retired,
        checksum: value.digest,
    })
}
impl Journal {
    pub fn export_pipeline_history(&self, owner: &[u8; 32]) -> Result<Vec<u8>> {
        let (key, ordinal, digest, retired) =
            head(&self.0)?.unwrap_or((owner.to_vec(), 0, vec![0; 32], 0));
        ensure!(key == owner, "pipeline history owner mismatch");
        let mut q = self.0.prepare(
            "SELECT payload,signature FROM pipeline_history_archives ORDER BY ordinal LIMIT 33",
        )?;
        let rows = q
            .query_map([], |r| {
                Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let bytes = serde_json::to_vec(&Export {
            version: 1,
            owner: hex::encode(owner),
            ordinal,
            digest: hex::encode(digest),
            records: rows
                .into_iter()
                .map(|(payload, signature)| SignedBatch {
                    payload: hex::encode(payload),
                    signature: hex::encode(signature),
                })
                .collect(),
        })?;
        ensure!(
            verify_export(&bytes, owner)?.retired_parents == retired,
            "pipeline history cumulative count"
        );
        Ok(bytes)
    }
    pub fn retire_pipeline_history(&mut self, owner: &Identity, at: u64) -> Result<usize> {
        let ids = self.pipeline_ids()?;
        if ids.len() < 64 {
            return Ok(0);
        }
        let mut selected = Vec::new();
        for id in ids.into_iter().skip(32).rev() {
            if eligible(&self.pipeline(&id)?, at) {
                selected.push(id);
                if selected.len() == 2 {
                    break;
                }
            }
        }
        if selected.is_empty() {
            return Ok(0);
        }
        let old = self.export_pipeline_history(&owner.public_key())?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        crate::replica_history::touch(&tx, &owner.public_key(), at)?;
        let (key, ordinal, previous, retired) =
            head(&tx)?.unwrap_or((owner.public_key().to_vec(), 0, vec![0; 32], 0));
        let verified = verify_export(&old, &owner.public_key())?;
        ensure!(
            key == owner.public_key()
                && verified.latest_ordinal == ordinal
                && verified.checksum == hex::encode(&previous)
                && verified.retired_parents == retired,
            "pipeline stale retirement writer"
        );
        let mut parents = Vec::new();
        for id in &selected {
            let record = crate::public_pipeline::read(&tx, id)?;
            ensure!(
                record.parent.payer == key && eligible(&record, at),
                "pipeline retirement scope changed"
            );
            parents.push(ArchivedParent::from_record(id, &record));
        }
        let count = parents.len();
        let batch = Batch {
            version: 1,
            owner: hex::encode(&key),
            ordinal: ordinal
                .checked_add(1)
                .context("pipeline ordinal exhausted")?,
            previous: hex::encode(previous),
            clock: at,
            retired: retired
                .checked_add(count as u64)
                .context("pipeline history count exhausted")?,
            parents,
        };
        let payload = serde_json::to_vec(&batch)?;
        ensure!(
            payload.len() <= MAX_BATCH,
            "pipeline retirement batch bound"
        );
        let signature = owner.sign(&[DOMAIN, payload.as_slice()].concat());
        verify_batch(&payload, &signature, &owner.public_key())?;
        let digest = blake3::hash(&payload);
        tx.execute(
            "INSERT INTO pipeline_history_archives VALUES(?1,?2,?3)",
            params![batch.ordinal, payload, signature.as_slice()],
        )?;
        tx.execute("INSERT INTO pipeline_history_head VALUES(1,?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET ordinal=excluded.ordinal,digest=excluded.digest,retired=excluded.retired",params![key,batch.ordinal,digest.as_bytes().as_slice(),batch.retired])?;
        for id in selected {
            tx.execute("INSERT INTO pipeline_history_permit VALUES(?1)", [&id])?;
            tx.execute("DELETE FROM public_pipeline_stages WHERE parent=?1", [&id])?;
            tx.execute("DELETE FROM public_pipeline_parents WHERE id=?1", [&id])?;
            tx.execute("DELETE FROM pipeline_history_permit WHERE id=?1", [&id])?;
        }
        tx.execute(
            "DELETE FROM pipeline_history_archives WHERE ordinal<=?1",
            [batch.ordinal.saturating_sub(32)],
        )?;
        tx.commit()?;
        Ok(count)
    }
}
