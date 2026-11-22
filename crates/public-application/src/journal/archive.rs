//! Streaming local archive export/recovery. The expected genesis and terminal
//! height/root MUST be independently authenticated, never taken from the archive.
use super::*;
use prost::Message;
use std::io::{Read, Write};

const MAGIC: &[u8] = b"DAINET-LOCAL-ARCHIVE-1\n";

#[derive(Clone, PartialEq, Message)]
struct Header {
    #[prost(uint32, tag = "1")]
    version: u32,
    #[prost(bytes = "vec", tag = "2")]
    genesis: Vec<u8>,
    #[prost(uint64, tag = "3")]
    head_height: u64,
    #[prost(bytes = "vec", tag = "4")]
    head_root: Vec<u8>,
    #[prost(uint64, tag = "5")]
    head_total: u64,
    #[prost(uint64, tag = "6")]
    archived_count: u64,
    #[prost(uint64, tag = "7")]
    active_count: u64,
    #[prost(message, optional, tag = "8")]
    base: Option<Anchor>,
    #[prost(message, optional, tag = "9")]
    live: Option<Anchor>,
}
#[derive(Clone, PartialEq, Message)]
struct Anchor {
    #[prost(uint64, tag = "1")]
    height: u64,
    #[prost(uint64, tag = "2")]
    total: u64,
    #[prost(bytes = "vec", tag = "3")]
    root: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    audit: Vec<u8>,
}
impl Anchor {
    fn from_checkpoint(c: &Checkpoint) -> Self {
        Self {
            height: c.height,
            total: c.total,
            root: c.root.clone(),
            audit: c.audit.clone(),
        }
    }
}
#[derive(Clone, PartialEq, Message)]
struct Block {
    #[prost(uint64, tag = "1")]
    height: u64,
    #[prost(uint64, tag = "2")]
    total: u64,
    #[prost(bytes = "vec", tag = "3")]
    root: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    payload: Vec<u8>,
}
pub struct Summary {
    pub height: u64,
    pub root: Vec<u8>,
    pub retained_from: u64,
    pub digest: [u8; 32],
}
struct Imported<S> {
    state: S,
    header: Header,
    base_payload: Vec<u8>,
    live_payload: Vec<u8>,
    summary: Summary,
}

fn write_frame(output: &mut impl Write, hash: &mut blake3::Hasher, bytes: &[u8]) -> Result<()> {
    let len = u32::try_from(bytes.len())?.to_be_bytes();
    output.write_all(&len)?;
    output.write_all(bytes)?;
    hash.update(&len);
    hash.update(bytes);
    Ok(())
}
fn read_frame(input: &mut impl Read, hash: &mut blake3::Hasher, maximum: usize) -> Result<Vec<u8>> {
    let mut len = [0; 4];
    input.read_exact(&mut len)?;
    let size = u32::from_be_bytes(len) as usize;
    ensure!(size > 0 && size <= maximum, "archive frame size");
    let mut bytes = vec![0; size];
    input.read_exact(&mut bytes)?;
    hash.update(&len);
    hash.update(&bytes);
    Ok(bytes)
}

/// Check the complete archive against an independently known terminal state.
/// This verifies storage/replay consistency; it does not authenticate that root.
pub fn verify<S: ReplayState>(
    input: &mut impl Read,
    genesis: &[u8],
    height: u64,
    root: &[u8],
    budget: u64,
) -> Result<Summary> {
    Ok(read_archive::<S>(input, genesis, height, root, budget, |_, _| Ok(()))?.summary)
}
fn read_archive<S: ReplayState>(
    input: &mut impl Read,
    genesis: &[u8],
    height: u64,
    root: &[u8],
    budget: u64,
    mut block_sink: impl FnMut(bool, &Block) -> Result<()>,
) -> Result<Imported<S>> {
    ensure!(
        S::CHECKPOINTS && root.len() == 32 && (1_048_576..=1_073_741_824).contains(&budget),
        "archive recovery parameters"
    );
    let mut magic = vec![0; MAGIC.len()];
    input.read_exact(&mut magic)?;
    ensure!(magic == MAGIC, "archive format");
    let mut hash = blake3::Hasher::new_derive_key("dainet/local-replay-archive/v1");
    hash.update(MAGIC);
    let h: Header = crate::decode(
        &read_frame(input, &mut hash, S::MAX_GENESIS_BYTES + 4096)?,
        S::MAX_GENESIS_BYTES + 4096,
    )?;
    ensure!(
        h.version == 1
            && h.genesis == genesis
            && h.head_height == height
            && h.head_root == root
            && h.archived_count <= MAX_BLOCKS
            && h.active_count <= MAX_BLOCKS,
        "archive genesis/head/count mismatch"
    );
    let base = h.base.as_ref().context("archive base missing")?;
    let live = h.live.as_ref().context("archive live checkpoint missing")?;
    ensure!(
        base.height <= live.height
            && live.height <= height
            && base.total <= live.total
            && live.total <= h.head_total
            && base.root.len() == 32
            && live.root.len() == 32
            && base.audit.len() == 32
            && live.audit.len() == 32,
        "archive anchor bounds"
    );
    let base_payload = read_frame(input, &mut hash, MAX_CHECKPOINT_BYTES)?;
    let mut state = S::restore_local_checkpoint(genesis, &base_payload, &base.root)?;
    ensure!(state.height() == base.height, "archive base height");
    let mut total = base.total;
    let mut live_payload = Vec::new();
    let mut audit = blake3::Hasher::new_derive_key("dainet/local-replay-audit/v1");
    audit.update(&base.audit);
    for (archived, count, initial_total) in [
        (true, h.archived_count, base.total),
        (false, h.active_count, live.total),
    ] {
        if !archived {
            let calculated_audit = audit.finalize();
            let expected_audit = if h.archived_count == 0 {
                base.audit.as_slice()
            } else {
                calculated_audit.as_bytes().as_slice()
            };
            ensure!(live.audit == expected_audit, "archive audit chain mismatch");
            ensure!(
                state.height() == live.height
                    && state.state_root() == live.root
                    && total == live.total,
                "archive checkpoint continuity"
            );
            live_payload = read_frame(input, &mut hash, MAX_CHECKPOINT_BYTES)?;
            ensure!(
                state.local_checkpoint()? == live_payload,
                "archive live checkpoint differs from replay"
            );
        }
        for _ in 0..count {
            let b: Block = crate::decode(
                &read_frame(input, &mut hash, S::MAX_BLOCK_BYTES + 128)?,
                S::MAX_BLOCK_BYTES + 128,
            )?;
            total = total
                .checked_add(b.payload.len() as u64)
                .context("archive byte overflow")?;
            ensure!(
                b.payload.len() <= S::MAX_BLOCK_BYTES
                    && b.root.len() == 32
                    && b.total == total
                    && total - initial_total <= budget,
                "archive block bounds/accounting"
            );
            state.apply_ordered_block(&b.payload)?;
            ensure!(
                state.height() == b.height && state.state_root() == b.root,
                "archive replay root mismatch"
            );
            block_sink(archived, &b)?;
            if archived {
                audit.update(&b.height.to_be_bytes());
                audit.update(&(b.payload.len() as u64).to_be_bytes());
                audit.update(&b.payload);
                audit.update(&b.root);
            }
        }
    }
    ensure!(
        state.height() == height && state.state_root() == root && total == h.head_total,
        "archive terminal state mismatch"
    );
    let digest = *hash.finalize().as_bytes();
    let mut recorded = [0; 32];
    input.read_exact(&mut recorded)?;
    let mut trailing = [0; 1];
    ensure!(
        recorded == digest && input.read(&mut trailing)? == 0,
        "archive checksum/trailing data"
    );
    let summary = Summary {
        height,
        root: root.to_vec(),
        retained_from: base.height,
        digest,
    };
    Ok(Imported {
        state,
        header: h,
        base_payload,
        live_payload,
        summary,
    })
}

impl<S: ReplayState> ReplayJournal<S> {
    /// Flush a recovered private journal before publishing its main file. A busy
    /// reader/writer or incomplete WAL checkpoint must prevent publication.
    pub fn flush_archive_recovery(&self) -> Result<()> {
        let (busy, log, copied): (u64, u64, u64) =
            self.db
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?;
        ensure!(
            busy == 0 && log == 0 && copied == 0,
            "recovered archive WAL is not fully checkpointed"
        );
        Ok(())
    }
    /// Stream a transactionally consistent bounded archive; no private signing
    /// keys or client trust journal are included.
    pub fn export_archive(&mut self, output: &mut impl Write) -> Result<Summary> {
        ensure!(S::CHECKPOINTS, "archive unsupported for legacy journal");
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        let stored: Option<(u64,Vec<u8>,u64)>=tx.query_row(
            "SELECT height,root,total_bytes FROM blocks UNION ALL SELECT height,root,total_bytes FROM checkpoint ORDER BY height DESC LIMIT 1",[],
            |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        let root = self.state.state_root();
        let height = self.state.height();
        match stored {
            Some((h, r, t)) => ensure!(
                h == height && r == root && t == self.payload_bytes,
                "journal changed; reopen before export"
            ),
            None => ensure!(
                height == 0 && self.payload_bytes == 0,
                "archive journal missing"
            ),
        }
        let genesis: Vec<u8> =
            tx.query_row("SELECT payload FROM genesis WHERE id=1", [], |r| r.get(0))?;
        let initial = S::from_genesis(&genesis)?;
        let empty = || -> Result<Checkpoint> {
            Ok(Checkpoint {
                height: 0,
                total: 0,
                root: initial.state_root(),
                payload: initial.local_checkpoint()?,
                audit: vec![0; 32],
            })
        };
        let base = read_checkpoint(&tx, true)?.unwrap_or(empty()?);
        let live = checkpoint(&tx)?.unwrap_or(empty()?);
        let archived_count: u64 =
            tx.query_row("SELECT count(*) FROM archived_blocks", [], |r| r.get(0))?;
        let active_count: u64 = tx.query_row("SELECT count(*) FROM blocks", [], |r| r.get(0))?;
        ensure!(
            archived_count <= MAX_BLOCKS && active_count <= MAX_BLOCKS,
            "archive record capacity"
        );
        let header = Header {
            version: 1,
            genesis,
            head_height: height,
            head_root: root.clone(),
            head_total: self.payload_bytes,
            archived_count,
            active_count,
            base: Some(Anchor::from_checkpoint(&base)),
            live: Some(Anchor::from_checkpoint(&live)),
        };
        let mut hash = blake3::Hasher::new_derive_key("dainet/local-replay-archive/v1");
        hash.update(MAGIC);
        output.write_all(MAGIC)?;
        write_frame(output, &mut hash, &header.encode_to_vec())?;
        write_frame(output, &mut hash, &base.payload)?;
        for (table, payload) in [("archived_blocks", None), ("blocks", Some(&live.payload))] {
            if let Some(payload) = payload {
                write_frame(output, &mut hash, payload)?;
            }
            let mut q = tx.prepare(&format!(
                "SELECT height,total_bytes,root,payload FROM {table} ORDER BY height"
            ))?;
            let mut rows = q.query([])?;
            let mut used = 0_u64;
            while let Some(row) = rows.next()? {
                let b = Block {
                    height: row.get(0)?,
                    total: row.get(1)?,
                    root: row.get(2)?,
                    payload: row.get(3)?,
                };
                used = used
                    .checked_add(b.payload.len() as u64)
                    .context("archive size overflow")?;
                ensure!(
                    b.payload.len() <= S::MAX_BLOCK_BYTES
                        && b.root.len() == 32
                        && used <= self.max_payload_bytes,
                    "archive export bounds"
                );
                write_frame(output, &mut hash, &b.encode_to_vec())?;
            }
        }
        let digest = *hash.finalize().as_bytes();
        output.write_all(&digest)?;
        output.flush()?;
        tx.commit()?;
        Ok(Summary {
            height,
            root,
            retained_from: base.height,
            digest,
        })
    }

    /// Restore into a fresh, empty local application journal only. The expected
    /// head must come from separate authenticated consensus evidence. Existing
    /// node identity, client pins and nonempty journals are never replaced.
    pub fn restore_archive(
        &mut self,
        input: &mut impl Read,
        expected_height: u64,
        expected_root: &[u8],
    ) -> Result<Summary> {
        ensure!(
            S::CHECKPOINTS && self.state.height() == 0,
            "archive recovery requires empty journal"
        );
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let count:u64=tx.query_row("SELECT (SELECT count(*) FROM blocks)+(SELECT count(*) FROM archived_blocks)+(SELECT count(*) FROM checkpoint)+(SELECT count(*) FROM archive_base)",[],|r|r.get(0))?;
        ensure!(
            count == 0,
            "refuse to overwrite existing application history"
        );
        let genesis: Vec<u8> =
            tx.query_row("SELECT payload FROM genesis WHERE id=1", [], |r| r.get(0))?;
        let imported = read_archive::<S>(
            input,
            &genesis,
            expected_height,
            expected_root,
            self.max_payload_bytes,
            |archived, b| {
                let table = if archived {
                    "archived_blocks"
                } else {
                    "blocks"
                };
                tx.execute(
                    &format!(
                        "INSERT INTO {table}(height,payload,root,total_bytes) VALUES(?1,?2,?3,?4)"
                    ),
                    params![b.height, b.payload, b.root, b.total],
                )?;
                Ok(())
            },
        )?;
        let base = imported.header.base.as_ref().context("archive base")?;
        let live = imported.header.live.as_ref().context("archive live")?;
        for (table, anchor, payload) in [
            ("archive_base", base, &imported.base_payload),
            ("checkpoint", live, &imported.live_payload),
        ] {
            tx.execute(&format!("INSERT INTO {table}(id,height,total_bytes,root,payload,audit) VALUES(1,?1,?2,?3,?4,?5)"),params![anchor.height,anchor.total,anchor.root,payload,anchor.audit])?;
        }
        tx.commit()?;
        self.state = imported.state;
        self.recent_states.clear();
        self.recent_states
            .insert(self.state.height(), self.state.clone());
        self.payload_bytes = imported.header.head_total;
        self.checkpoint_height = live.height;
        self.checkpoint_bytes = live.total;
        self.archive_floor = base.height;
        Ok(imported.summary)
    }
}
