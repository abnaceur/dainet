//! Bounded local replay journal for the draft application. Stored roots detect
//! inconsistency; they are not consensus proofs or protection from a hostile owner.
use crate::{Application, Outcome, MAX_BLOCK_BYTES, MAX_GENESIS_BYTES};
use anyhow::{ensure, Context, Result};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    time::Duration,
};

const MAX_BLOCKS: u64 = 100_000;
const MAX_CHECKPOINT_BYTES: usize = 64 * 1024 * 1024;
pub mod archive;

mod sealed {
    pub trait Sealed {}
    impl Sealed for crate::Application {}
    impl Sealed for crate::reference::Application {}
    impl Sealed for dainet_settlement::reference_funding::ReservationBook {}
}

/// Only the explicit experimental state machines can select journal domains.
/// Durable storage does not confer consensus authority on either implementation.
pub trait ReplayState: sealed::Sealed + Clone {
    type Outcome;
    const APPLICATION_ID: u32;
    const MAX_GENESIS_BYTES: usize;
    const MAX_BLOCK_BYTES: usize;
    const CHECKPOINTS: bool = false;
    fn from_genesis(bytes: &[u8]) -> Result<Self>;
    fn height(&self) -> u64;
    fn state_root(&self) -> Vec<u8>;
    fn apply_ordered_block(&mut self, bytes: &[u8]) -> Result<Vec<Self::Outcome>>;
    fn local_checkpoint(&self) -> Result<Vec<u8>> {
        anyhow::bail!("local checkpoints unsupported for this journal")
    }
    fn restore_local_checkpoint(_genesis: &[u8], _bytes: &[u8], _root: &[u8]) -> Result<Self> {
        anyhow::bail!("local checkpoints unsupported for this journal")
    }
}
impl ReplayState for Application {
    type Outcome = Outcome;
    const APPLICATION_ID: u32 = 0x44415041;
    const MAX_GENESIS_BYTES: usize = MAX_GENESIS_BYTES;
    const MAX_BLOCK_BYTES: usize = MAX_BLOCK_BYTES;
    fn from_genesis(bytes: &[u8]) -> Result<Self> {
        Application::from_genesis(bytes)
    }
    fn height(&self) -> u64 {
        self.height()
    }
    fn state_root(&self) -> Vec<u8> {
        self.state_root()
    }
    fn apply_ordered_block(&mut self, bytes: &[u8]) -> Result<Vec<Self::Outcome>> {
        self.apply_ordered_block(bytes)
    }
}
impl ReplayState for dainet_settlement::reference_funding::ReservationBook {
    type Outcome = Result<()>;
    const APPLICATION_ID: u32 = 0x44415246;
    const MAX_GENESIS_BYTES: usize = 262_144;
    const MAX_BLOCK_BYTES: usize = dainet_settlement::MAX_BLOCK_BYTES;
    fn from_genesis(bytes: &[u8]) -> Result<Self> {
        Self::from_genesis(bytes)
    }
    fn height(&self) -> u64 {
        self.height()
    }
    fn state_root(&self) -> Vec<u8> {
        self.state_root()
    }
    fn apply_ordered_block(&mut self, bytes: &[u8]) -> Result<Vec<Self::Outcome>> {
        self.apply_ordered_block(bytes)
    }
}

impl ReplayState for crate::reference::Application {
    type Outcome = Outcome;
    const APPLICATION_ID: u32 = 0x44414752;
    const MAX_GENESIS_BYTES: usize = MAX_GENESIS_BYTES;
    const MAX_BLOCK_BYTES: usize = MAX_BLOCK_BYTES;
    const CHECKPOINTS: bool = true;
    fn local_checkpoint(&self) -> Result<Vec<u8>> {
        Ok(self.local_checkpoint())
    }
    fn restore_local_checkpoint(genesis: &[u8], bytes: &[u8], root: &[u8]) -> Result<Self> {
        Self::restore_local_checkpoint(genesis, bytes, root)
    }
    fn from_genesis(bytes: &[u8]) -> Result<Self> {
        Self::from_genesis(bytes)
    }
    fn height(&self) -> u64 {
        self.height()
    }
    fn state_root(&self) -> Vec<u8> {
        self.state_root()
    }
    fn apply_ordered_block(&mut self, bytes: &[u8]) -> Result<Vec<Self::Outcome>> {
        self.apply_ordered_block(bytes)
    }
}
pub type GovernedReferenceJournal = ReplayJournal<crate::reference::Application>;

/// Retains the original combined journal API, database ID and replay semantics.
pub type Journal = ReplayJournal<Application>;
/// Separate reservation-only database; never open an installed node database.
pub type ReferenceReservationJournal =
    ReplayJournal<dainet_settlement::reference_funding::ReservationBook>;

pub struct ReplayJournal<S: ReplayState> {
    db: Connection,
    state: S,
    recent_states: BTreeMap<u64, S>,
    max_payload_bytes: u64,
    payload_bytes: u64,
    checkpoint_height: u64,
    checkpoint_bytes: u64,
    max_retained_blocks: u64,
    archive_floor: u64,
}
struct Checkpoint {
    height: u64,
    total: u64,
    root: Vec<u8>,
    payload: Vec<u8>,
    audit: Vec<u8>,
}
fn checkpoint(db: &Connection) -> Result<Option<Checkpoint>> {
    read_checkpoint(db, false)
}
fn read_checkpoint(db: &Connection, archive: bool) -> Result<Option<Checkpoint>> {
    let table = if archive {
        "archive_base"
    } else {
        "checkpoint"
    };
    let saved = db.query_row(&format!("SELECT height,total_bytes,root,payload,audit FROM {table} WHERE id=1 AND length(payload)<=?1 AND length(root)=32 AND length(audit)=32"),
        [MAX_CHECKPOINT_BYTES as u64], |r| Ok(Checkpoint { height:r.get(0)?,total:r.get(1)?,root:r.get(2)?,payload:r.get(3)?,audit:r.get(4)? })).optional()?;
    let count: u64 = db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?;
    ensure!(
        count == u64::from(saved.is_some()),
        "invalid local checkpoint record"
    );
    Ok(saved)
}
impl<S: ReplayState> ReplayJournal<S> {
    /// Uses a dedicated database, never the private POC accounting database.
    /// The caller supplies genesis explicitly; a database cannot choose its trust.
    pub fn open(path: &Path, genesis: &[u8], max_payload_bytes: u64) -> Result<Self> {
        Self::open_with_limits(path, genesis, max_payload_bytes, MAX_BLOCKS)
    }
    /// Select a bounded local replay window without changing consensus rules.
    /// Existing verified prefixes migrate/replay before any automatic compaction.
    pub fn open_retained(
        path: &Path,
        genesis: &[u8],
        max_payload_bytes: u64,
        max_blocks: u64,
    ) -> Result<Self> {
        ensure!(
            S::CHECKPOINTS && (64..=MAX_BLOCKS).contains(&max_blocks),
            "invalid checkpoint retention policy"
        );
        Self::open_with_limits(path, genesis, max_payload_bytes, max_blocks)
    }
    fn open_with_limits(
        path: &Path,
        genesis: &[u8],
        max_payload_bytes: u64,
        max_retained_blocks: u64,
    ) -> Result<Self> {
        ensure!(
            (1_048_576..=1_073_741_824).contains(&max_payload_bytes),
            "invalid replay budget"
        );
        ensure!(
            genesis.len() <= S::MAX_GENESIS_BYTES,
            "combined genesis size"
        );
        let mut state = S::from_genesis(genesis)?;
        if path != Path::new(":memory:") {
            let parent = fs::symlink_metadata(path.parent().context("journal parent missing")?)?;
            ensure!(
                parent.is_dir()
                    && parent.uid() == rustix::process::getuid().as_raw()
                    && parent.mode() & 0o077 == 0,
                "journal parent must be a private owner directory"
            );
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)
            {
                Ok(file) => file.sync_all()?,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
            let metadata = fs::symlink_metadata(path)?;
            ensure!(
                metadata.is_file()
                    && metadata.uid() == parent.uid()
                    && metadata.mode() & 0o777 == 0o600,
                "journal must be an owner-only regular file"
            );
        }
        let mut db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(Duration::from_secs(3))?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: u32 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let app: u32 = tx.pragma_query_value(None, "application_id", |r| r.get(0))?;
        if version == 0 && app == 0 {
            let tables: u64 = tx.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'",
                [],
                |r| r.get(0),
            )?;
            ensure!(tables == 0, "refuse nonempty foreign database");
            tx.execute_batch(&format!("CREATE TABLE genesis(id INTEGER PRIMARY KEY CHECK(id=1), payload BLOB NOT NULL);
                CREATE TABLE blocks(height INTEGER PRIMARY KEY CHECK(height>0), payload BLOB NOT NULL CHECK(length(payload)<={}), root BLOB NOT NULL CHECK(length(root)=32), total_bytes INTEGER NOT NULL CHECK(total_bytes>0));
                CREATE TRIGGER blocks_no_update BEFORE UPDATE ON blocks BEGIN SELECT RAISE(ABORT,'append only'); END;
                CREATE TRIGGER blocks_no_delete BEFORE DELETE ON blocks BEGIN SELECT RAISE(ABORT,'append only'); END;
                CREATE TRIGGER genesis_no_update BEFORE UPDATE ON genesis BEGIN SELECT RAISE(ABORT,'immutable genesis'); END;
                CREATE TRIGGER genesis_no_delete BEFORE DELETE ON genesis BEGIN SELECT RAISE(ABORT,'immutable genesis'); END;", S::MAX_BLOCK_BYTES))?;
            tx.execute("INSERT INTO genesis(id,payload) VALUES(1,?1)", [genesis])?;
            tx.pragma_update(None, "application_id", S::APPLICATION_ID)?;
            tx.pragma_update(None, "user_version", 1)?;
        } else {
            ensure!(
                (version == 1 || (version == 2 && S::CHECKPOINTS)) && app == S::APPLICATION_ID,
                "foreign or unsupported database"
            );
        }
        let stored: Vec<u8> = tx.query_row(
            "SELECT payload FROM genesis WHERE id=1 AND length(payload)<=?1",
            [S::MAX_GENESIS_BYTES as u64],
            |r| r.get(0),
        )?;
        ensure!(stored == genesis, "journal genesis mismatch");
        let mut payload_bytes = 0_u64;
        let mut checkpoint_height = 0;
        let mut checkpoint_bytes = 0;
        let mut archive_floor = 0;
        if version == 2 {
            let (count, archived_bytes): (u64, u64) = tx.query_row(
                "SELECT count(*),coalesce(sum(length(payload)),0) FROM archived_blocks",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            ensure!(
                count <= MAX_BLOCKS && archived_bytes <= max_payload_bytes,
                "local archive capacity"
            );
            if let Some(saved) = checkpoint(&tx)? {
                state = S::restore_local_checkpoint(genesis, &saved.payload, &saved.root)?;
                ensure!(state.height() == saved.height, "checkpoint height mismatch");
                checkpoint_height = saved.height;
                checkpoint_bytes = saved.total;
                payload_bytes = saved.total;
            }
            if let Some(base) = read_checkpoint(&tx, true)? {
                ensure!(
                    base.height <= checkpoint_height && base.total <= checkpoint_bytes,
                    "archive checkpoint ordering"
                );
                archive_floor = base.height;
            }
        }
        let mut recent_states = BTreeMap::new();
        recent_states.insert(state.height(), state.clone());
        {
            let mut query = tx.prepare("SELECT height,payload,root,total_bytes,length(payload),length(root) FROM blocks ORDER BY height LIMIT ?1")?;
            let mut rows = query.query([MAX_BLOCKS + 1])?;
            while let Some(row) = rows.next()? {
                let height: u64 = row.get(0)?;
                let size: u64 = row.get(4)?;
                let root_size: u64 = row.get(5)?;
                ensure!(
                    height > checkpoint_height
                        && height - checkpoint_height <= MAX_BLOCKS
                        && size <= S::MAX_BLOCK_BYTES as u64
                        && root_size == 32,
                    "invalid journal record size or count"
                );
                payload_bytes = payload_bytes
                    .checked_add(size)
                    .context("journal size overflow")?;
                let total: u64 = row.get(3)?;
                ensure!(
                    payload_bytes == total && total - checkpoint_bytes <= max_payload_bytes,
                    "journal exceeds replay budget or has inconsistent totals"
                );
                let payload: Vec<u8> = row.get(1)?;
                let root: Vec<u8> = row.get(2)?;
                state
                    .apply_ordered_block(&payload)
                    .context("combined application replay failed")?;
                ensure!(
                    state.height() == height && state.state_root() == root,
                    "combined application replay commitment mismatch"
                );
                recent_states.insert(state.height(), state.clone());
                while recent_states.len() > 64 {
                    let oldest = *recent_states
                        .first_key_value()
                        .context("recent application history")?
                        .0;
                    recent_states.remove(&oldest);
                }
            }
        }
        if S::CHECKPOINTS && version != 2 {
            // Replay/verify the old database before changing its schema. This
            // migration changes only storage, never genesis or state roots.
            tx.execute_batch(&format!("CREATE TABLE checkpoint(id INTEGER PRIMARY KEY CHECK(id=1), height INTEGER NOT NULL CHECK(height>=0), total_bytes INTEGER NOT NULL CHECK(total_bytes>=0), root BLOB NOT NULL CHECK(length(root)=32), payload BLOB NOT NULL CHECK(length(payload)<={MAX_CHECKPOINT_BYTES}), audit BLOB NOT NULL CHECK(length(audit)=32));
                CREATE TABLE archive_base(id INTEGER PRIMARY KEY CHECK(id=1), height INTEGER NOT NULL CHECK(height>=0), total_bytes INTEGER NOT NULL CHECK(total_bytes>=0), root BLOB NOT NULL CHECK(length(root)=32), payload BLOB NOT NULL CHECK(length(payload)<={MAX_CHECKPOINT_BYTES}), audit BLOB NOT NULL CHECK(length(audit)=32));
                CREATE TABLE archived_blocks(height INTEGER PRIMARY KEY CHECK(height>0), payload BLOB NOT NULL CHECK(length(payload)<={}), root BLOB NOT NULL CHECK(length(root)=32), total_bytes INTEGER NOT NULL CHECK(total_bytes>0));
                DROP TRIGGER blocks_no_delete;", S::MAX_BLOCK_BYTES))?;
            tx.pragma_update(None, "user_version", 2)?;
        }
        tx.commit()?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        Ok(Self {
            db,
            state,
            recent_states,
            max_payload_bytes,
            payload_bytes,
            checkpoint_height,
            checkpoint_bytes,
            max_retained_blocks,
            archive_floor,
        })
    }
    pub fn state(&self) -> &S {
        &self.state
    }

    pub fn recent_states(&self) -> impl Iterator<Item = (&u64, &S)> {
        self.recent_states.iter()
    }
    /// Heights below this floor are unavailable locally, not uncommitted.
    pub fn oldest_retained_height(&self) -> u64 {
        self.archive_floor
    }
    pub fn replay_checkpoint_height(&self) -> u64 {
        self.checkpoint_height
    }
    pub fn retained_payload_bytes(&self) -> u64 {
        self.payload_bytes - self.checkpoint_bytes
    }

    /// Reconstruct a committed historical state from the append-only journal.
    /// This is intentionally read-only and verifies every retained root. Public
    /// proof serving still applies its own transport/rate/deadline bounds.
    pub fn state_at(&self, requested: u64) -> Result<S> {
        ensure!(
            requested <= self.state.height(),
            "future application height"
        );
        if let Some(state) = self.recent_states.get(&requested) {
            return Ok(state.clone());
        }
        let genesis: Vec<u8> = self.db.query_row(
            "SELECT payload FROM genesis WHERE id=1 AND length(payload)<=?1",
            [S::MAX_GENESIS_BYTES as u64],
            |row| row.get(0),
        )?;
        let mut state = S::from_genesis(&genesis)?;
        let mut archived = false;
        if S::CHECKPOINTS {
            if let Some(mut saved) = checkpoint(&self.db)? {
                if requested < saved.height {
                    saved =
                        read_checkpoint(&self.db, true)?.context("application archive missing")?;
                    archived = true;
                }
                ensure!(
                    requested >= saved.height,
                    "application history archived; requested height not retained"
                );
                state = S::restore_local_checkpoint(&genesis, &saved.payload, &saved.root)?;
                ensure!(
                    state.height() == saved.height,
                    "historical checkpoint height mismatch"
                );
            }
        }
        let table = if archived {
            "archived_blocks"
        } else {
            "blocks"
        };
        let mut query = self.db.prepare(&format!(
            "SELECT height,payload,root FROM {table} WHERE height<=?1 ORDER BY height LIMIT ?2",
        ))?;
        let mut rows = query.query(params![requested, MAX_BLOCKS + 1])?;
        while let Some(row) = rows.next()? {
            let height: u64 = row.get(0)?;
            let payload: Vec<u8> = row.get(1)?;
            let root: Vec<u8> = row.get(2)?;
            ensure!(
                payload.len() <= S::MAX_BLOCK_BYTES && root.len() == 32,
                "historical journal record bounds"
            );
            state.apply_ordered_block(&payload)?;
            ensure!(
                state.height() == height && state.state_root() == root,
                "historical application replay mismatch"
            );
        }
        ensure!(
            state.height() == requested,
            "historical application state missing"
        );
        Ok(state)
    }

    /// Atomically persist an ordered input and its resulting root. Rejected
    /// transactions are retained within that block for subsequent replay/audit.
    pub fn append_ordered_block(&mut self, bytes: &[u8]) -> Result<Vec<S::Outcome>> {
        let mut next = self.state.clone();
        let events = next.apply_ordered_block(bytes)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut head: Option<(u64, Vec<u8>, u64)> = tx
            .query_row(
                "SELECT height,root,total_bytes FROM blocks ORDER BY height DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if head.is_none() && S::CHECKPOINTS {
            head = checkpoint(&tx)?.map(|saved| (saved.height, saved.root, saved.total));
        }
        match head {
            Some((height, root, used)) => ensure!(
                height == self.state.height()
                    && root == self.state.state_root()
                    && used == self.payload_bytes,
                "journal changed; reopen before appending"
            ),
            None => ensure!(self.state.height() == 0, "journal history missing"),
        }
        let total_bytes = self
            .payload_bytes
            .checked_add(bytes.len() as u64)
            .context("journal size overflow")?;
        let mut checkpoint_height = self.checkpoint_height;
        let mut checkpoint_bytes = self.checkpoint_bytes;
        let mut archive_floor = self.archive_floor;
        if S::CHECKPOINTS
            && (next.height() - checkpoint_height > self.max_retained_blocks
                || total_bytes - checkpoint_bytes > self.max_payload_bytes)
        {
            let recent_floor = *self
                .recent_states
                .first_key_value()
                .context("checkpoint recent state missing")?
                .0;
            let recent_floor = recent_floor.max(
                self.state
                    .height()
                    .saturating_sub(self.max_retained_blocks / 2),
            );
            // Keep as much recent history as fits in half the byte budget.
            // The remainder leaves room for subsequent bounded blocks.
            let (height, used): (u64, u64) = tx.query_row(
                "SELECT height,total_bytes FROM blocks WHERE height>=?1 AND total_bytes>=?2 ORDER BY height LIMIT 1",
                params![recent_floor, self.payload_bytes.saturating_sub(self.max_payload_bytes / 2)],
                |r| Ok((r.get(0)?, r.get(1)?)))?;
            let retained = self
                .recent_states
                .get(&height)
                .context("checkpoint state missing")?;
            let payload = retained.local_checkpoint()?;
            ensure!(
                payload.len() <= MAX_CHECKPOINT_BYTES,
                "application checkpoint capacity exhausted"
            );
            let genesis: Vec<u8> =
                tx.query_row("SELECT payload FROM genesis WHERE id=1", [], |r| r.get(0))?;
            let root = retained.state_root();
            let restored = S::restore_local_checkpoint(&genesis, &payload, &root)?;
            ensure!(
                restored.height() == height,
                "checkpoint restoration mismatch"
            );
            let mut audit = blake3::Hasher::new_derive_key("dainet/local-replay-audit/v1");
            let previous = match checkpoint(&tx)? {
                Some(saved) => saved,
                None => {
                    let initial = S::from_genesis(&genesis)?;
                    Checkpoint {
                        height: 0,
                        total: 0,
                        root: initial.state_root(),
                        payload: initial.local_checkpoint()?,
                        audit: vec![0; 32],
                    }
                }
            };
            audit.update(&previous.audit);
            {
                let mut query = tx.prepare(
                    "SELECT height,payload,root FROM blocks WHERE height<=?1 ORDER BY height",
                )?;
                let mut rows = query.query([height])?;
                while let Some(row) = rows.next()? {
                    let h: u64 = row.get(0)?;
                    let block: Vec<u8> = row.get(1)?;
                    let hash: Vec<u8> = row.get(2)?;
                    ensure!(
                        block.len() <= S::MAX_BLOCK_BYTES && hash.len() == 32,
                        "archived record bounds"
                    );
                    audit.update(&h.to_be_bytes());
                    audit.update(&(block.len() as u64).to_be_bytes());
                    audit.update(&block);
                    audit.update(&hash);
                }
            }
            // Keep the immediately preceding complete replay segment and its
            // starting checkpoint. Older payloads age out under this explicit
            // bounded policy; their cumulative audit commitment remains.
            tx.execute("DELETE FROM archived_blocks", [])?;
            tx.execute(
                "INSERT INTO archived_blocks SELECT * FROM blocks WHERE height<=?1",
                [height],
            )?;
            tx.execute("INSERT OR REPLACE INTO archive_base(id,height,total_bytes,root,payload,audit) VALUES(1,?1,?2,?3,?4,?5)",
                params![previous.height, previous.total, previous.root, previous.payload, previous.audit])?;
            tx.execute("INSERT OR REPLACE INTO checkpoint(id,height,total_bytes,root,payload,audit) VALUES(1,?1,?2,?3,?4,?5)",
                params![height, used, root, payload, audit.finalize().as_bytes().as_slice()])?;
            tx.execute("DELETE FROM blocks WHERE height<=?1", [height])?;
            checkpoint_height = height;
            checkpoint_bytes = used;
            archive_floor = previous.height;
        }
        ensure!(
            next.height() - checkpoint_height <= self.max_retained_blocks
                && total_bytes - checkpoint_bytes <= self.max_payload_bytes,
            "journal budget exhausted; preserve history"
        );
        tx.execute(
            "INSERT INTO blocks(height,payload,root,total_bytes) VALUES(?1,?2,?3,?4)",
            params![next.height(), bytes, next.state_root(), total_bytes],
        )?;
        tx.commit()?;
        self.state = next;
        self.recent_states
            .insert(self.state.height(), self.state.clone());
        while self.recent_states.len() > 64 {
            let oldest = *self
                .recent_states
                .first_key_value()
                .context("recent application history")?
                .0;
            self.recent_states.remove(&oldest);
        }
        self.payload_bytes = total_bytes;
        self.checkpoint_height = checkpoint_height;
        self.checkpoint_bytes = checkpoint_bytes;
        self.archive_floor = archive_floor;
        Ok(events)
    }
}
