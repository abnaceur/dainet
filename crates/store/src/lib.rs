mod chunk_leases;
pub mod funded_custody;
pub mod funded_transfer;
pub mod manifest;
mod range_cache;
pub mod rpc;
use anyhow::{bail, Context, Result};
use manifest::Chunk;
use rusqlite::{params, Connection, OptionalExtension};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

pub const RANGE: usize = 32768;
pub struct Store {
    root: PathBuf,
    db: Connection,
    quota: u64,
    ranges: std::cell::RefCell<range_cache::Cache>,
}
impl Store {
    pub fn open(root: &Path, quota: u64) -> Result<Self> {
        if quota == 0 || quota > i64::MAX as u64 {
            bail!("invalid store quota");
        }
        for ancestor in root.ancestors() {
            if let Ok(m) = fs::symlink_metadata(ancestor) {
                if m.file_type().is_symlink() {
                    bail!("store path contains symlink");
                }
            }
        }
        if !root.exists() {
            fs::create_dir_all(root)?;
            fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
        }
        let metadata = fs::symlink_metadata(root)?;
        if !metadata.is_dir()
            || metadata.uid() != rustix::process::getuid().as_raw()
            || metadata.mode() & 0o077 != 0
        {
            bail!("unsafe store root");
        }
        for name in ["chunks", "partial", "manifests"] {
            let p = root.join(name);
            if !p.exists() {
                fs::create_dir(&p)?;
                fs::set_permissions(&p, fs::Permissions::from_mode(0o700))?;
            }
            let m = fs::symlink_metadata(p)?;
            if !m.is_dir() || m.uid() != rustix::process::getuid().as_raw() || m.mode() & 0o077 != 0
            {
                bail!("unsafe store directory");
            }
        }
        let path = root.join("store.sqlite3");
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(
                (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
            )
            .open(&path)?;
        if !file.metadata()?.is_file() {
            bail!("store database is not a regular file");
        }
        let db = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
                | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX
                | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        let version: u32 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > 2 {
            bail!("unsupported store database schema");
        }
        db.busy_timeout(std::time::Duration::from_secs(2))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;
        CREATE TABLE IF NOT EXISTS objects(hash TEXT PRIMARY KEY,size INTEGER NOT NULL CHECK(size>0),complete INTEGER NOT NULL DEFAULT 0 CHECK(complete IN(0,1)));
        CREATE TABLE IF NOT EXISTS models(root TEXT PRIMARY KEY,pinned INTEGER NOT NULL DEFAULT 0 CHECK(pinned IN(0,1)));
        CREATE TABLE IF NOT EXISTS refs(root TEXT NOT NULL REFERENCES models(root) ON DELETE CASCADE,hash TEXT NOT NULL,size INTEGER NOT NULL,PRIMARY KEY(root,hash));
        CREATE TABLE IF NOT EXISTS leases(id TEXT PRIMARY KEY,root TEXT NOT NULL REFERENCES models(root) ON DELETE CASCADE,expires INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS events(id INTEGER PRIMARY KEY,event TEXT NOT NULL,object TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS refs_hash ON refs(hash);
        CREATE TRIGGER IF NOT EXISTS bounded_events AFTER INSERT ON events BEGIN DELETE FROM events WHERE id<=NEW.id-4096; END;
        ")?;
        if version == 0 {
            db.pragma_update(None, "user_version", 1)?;
        }
        if version == 2 {
            chunk_leases::check(&db)?;
        }
        let value = Self {
            root: root.into(),
            db,
            quota,
            ranges: Default::default(),
        };
        // An interrupted atomic publication is safely reverified on the next access.
        // Unknown files are never inventory and are charged by usage() as well.
        value.usage()?;
        Ok(value)
    }
    fn path(&self, area: &str, id: &str) -> Result<PathBuf> {
        manifest::validate_hash(id)?;
        Ok(self.root.join(area).join(&id[7..]))
    }
    fn file(path: &Path) -> Result<fs::File> {
        let f = fs::OpenOptions::new()
            .read(true)
            .custom_flags(
                (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
            )
            .open(path)?;
        if !f.metadata()?.is_file() {
            bail!("content must be regular file");
        }
        Ok(f)
    }
    pub fn usage(&self) -> Result<u64> {
        let mut q = self
            .db
            .prepare("SELECT hash,size FROM objects LIMIT 16385")?;
        let reservations: std::collections::HashMap<String, u64> = q
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        if reservations.len() > manifest::MAX_CHUNKS {
            bail!("too many reserved chunks");
        }
        let reserved = reservations.values().try_fold(0u64, |total, size| {
            total.checked_add(*size).context("store size overflow")
        })?;
        let mut disk = std::collections::HashMap::<String, u64>::new();
        let mut metadata = 0u64;
        for area in ["chunks", "partial", "manifests"] {
            for (count, entry) in fs::read_dir(self.root.join(area))?.enumerate() {
                if count >= manifest::MAX_CHUNKS * 2 {
                    bail!("store directory entry limit exceeded");
                }
                let entry = entry?;
                let m = fs::symlink_metadata(entry.path())?;
                if !m.is_file() {
                    bail!("unexpected store entry");
                }
                if area == "manifests" {
                    metadata = metadata
                        .checked_add(m.len())
                        .context("store size overflow")?;
                } else {
                    let id = format!("blake3:{}", entry.file_name().to_string_lossy());
                    let total = disk.entry(id).or_default();
                    *total = total.checked_add(m.len()).context("store size overflow")?;
                }
            }
        }
        let extra = disk.iter().try_fold(metadata, |total, (id, size)| {
            total
                .checked_add(size.saturating_sub(*reservations.get(id).unwrap_or(&0)))
                .context("store size overflow")
        })?;
        reserved.checked_add(extra).context("store size overflow")
    }
    pub fn add_manifest(&mut self, bytes: &[u8]) -> Result<String> {
        let model = manifest::verify(bytes)?;
        let id = model.id()?;
        if self
            .db
            .query_row("SELECT 1 FROM models WHERE root=?", [&id], |_| Ok(()))
            .optional()?
            .is_some()
        {
            self.manifest(&id)?;
            return Ok(id);
        }
        let count: u64 = self
            .db
            .query_row("SELECT COUNT(*) FROM models", [], |r| r.get(0))?;
        if count >= 128 || self.usage()?.saturating_add(bytes.len() as u64) > self.quota {
            bail!("manifest count or storage quota exceeded");
        }
        let chunks = model.chunks();
        let mut sizes = std::collections::HashMap::new();
        for c in &chunks {
            let known: Option<u64> = self
                .db
                .query_row(
                    "SELECT size FROM refs WHERE hash=? LIMIT 1",
                    [&c.hash],
                    |r| r.get(0),
                )
                .optional()?;
            if known.is_some_and(|size| size != c.size) {
                bail!("chunk size conflicts with stored manifest");
            }
            if sizes.insert(&c.hash, c.size).is_some_and(|n| n != c.size) {
                bail!("conflicting chunk size");
            }
        }
        atomic(&self.path("manifests", &id)?, bytes)?;
        let tx = self.db.transaction()?;
        tx.execute("INSERT INTO models(root) VALUES(?)", [&id])?;
        for c in &chunks {
            tx.execute(
                "INSERT OR IGNORE INTO refs(root,hash,size) VALUES(?,?,?)",
                params![id, c.hash, c.size],
            )?;
        }
        tx.execute(
            "INSERT INTO events(event,object) VALUES('manifest_verified',?)",
            [&id],
        )?;
        tx.commit()?;
        Ok(id)
    }
    pub fn manifest(&self, id: &str) -> Result<Vec<u8>> {
        let f = Self::file(&self.path("manifests", id)?)?;
        if f.metadata()?.len() > manifest::MAX_MANIFEST as u64 + 128 {
            bail!("oversized stored manifest");
        }
        let mut bytes = Vec::new();
        f.take(manifest::MAX_MANIFEST as u64 + 129)
            .read_to_end(&mut bytes)?;
        if manifest::verify(&bytes)?.id()? != id {
            bail!("stored manifest content ID mismatch");
        }
        Ok(bytes)
    }
    pub fn list(&self) -> Result<Vec<String>> {
        let mut q = self
            .db
            .prepare("SELECT root FROM models ORDER BY root LIMIT 128")?;
        let result = q
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(result)
    }
    fn expected(&self, hash: &str) -> Result<u64> {
        manifest::validate_hash(hash)?;
        let mut q = self
            .db
            .prepare("SELECT DISTINCT size FROM refs WHERE hash=? LIMIT 2")?;
        let sizes: Vec<u64> = q
            .query_map([hash], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        if sizes.len() != 1 {
            bail!("unknown chunk or conflicting manifests");
        }
        Ok(sizes[0])
    }
    pub fn offset(&mut self, hash: &str) -> Result<u64> {
        let size = self.expected(hash)?;
        if self.valid_chunk(hash)? {
            return Ok(size);
        }
        let existing: Option<u64> = self
            .db
            .query_row("SELECT size FROM objects WHERE hash=?", [hash], |r| {
                r.get(0)
            })
            .optional()?;
        if existing.is_none() {
            let count: u64 = self
                .db
                .query_row("SELECT COUNT(*) FROM objects", [], |r| r.get(0))?;
            if count >= manifest::MAX_CHUNKS as u64
                || self.usage()?.saturating_add(size) > self.quota
            {
                bail!("chunk count or storage quota exceeded");
            }
            self.db.execute(
                "INSERT INTO objects(hash,size) VALUES(?,?)",
                params![hash, size],
            )?;
        }
        let path = self.path("partial", hash)?;
        match Self::file(&path) {
            Ok(file) => {
                let n = file.metadata()?.len();
                match n.cmp(&size) {
                    std::cmp::Ordering::Greater => {
                        fs::remove_file(path)?;
                        Ok(0)
                    }
                    std::cmp::Ordering::Equal => {
                        // A crash may precede final synchronization. Never promote
                        // bytes merely because they are visible in the page cache.
                        file.sync_all()?;
                        if digest(&path, "dainet/chunk/v1")? != hash {
                            fs::remove_file(path)?;
                            return Ok(0);
                        }
                        fs::rename(&path, self.path("chunks", hash)?)?;
                        fs::File::open(self.root.join("chunks"))?.sync_all()?;
                        self.db
                            .execute("UPDATE objects SET complete=1 WHERE hash=?", [hash])?;
                        Ok(size)
                    }
                    std::cmp::Ordering::Less => Ok(n),
                }
            }
            Err(e)
                if e.downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
            {
                Ok(0)
            }
            Err(e) => Err(e),
        }
    }
    pub fn append(&mut self, hash: &str, offset: u64, bytes: &[u8]) -> Result<u64> {
        if bytes.is_empty() || bytes.len() > RANGE {
            bail!("invalid transfer range size");
        }
        let size = self.expected(hash)?;
        let expected = self.offset(hash)?;
        if offset != expected || offset.saturating_add(bytes.len() as u64) > size {
            bail!("invalid transfer offset");
        }
        let path = self.path("partial", hash)?;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(&path)?;
        file.write_all(bytes)?;
        file.sync_data()?;
        let end = offset + bytes.len() as u64;
        if end == size {
            drop(file);
            if digest(&path, "dainet/chunk/v1")? != hash {
                fs::remove_file(path)?;
                self.db.execute(
                    "INSERT INTO events(event,object) VALUES('chunk_corrupt',?)",
                    [hash],
                )?;
                bail!("chunk integrity failure; partial reset");
            }
            fs::rename(&path, self.path("chunks", hash)?)?;
            fs::File::open(self.root.join("chunks"))?.sync_all()?;
            self.db
                .execute("UPDATE objects SET complete=1 WHERE hash=?", [hash])?;
        }
        Ok(end)
    }
    /// Local owner-selected file ingestion. This acknowledges only a complete,
    /// synchronized, hash-verified chunk; network range acknowledgments retain
    /// their existing per-range synchronization and size limits.
    pub fn import_local_chunk(&mut self, hash: &str, source: &Path, start: u64) -> Result<u64> {
        let size = self.expected(hash)?;
        let offset = self.offset(hash)?;
        if offset == size {
            return Ok(size);
        }
        let mut input = Self::file(source)?;
        if start.checked_add(size).context("source offset overflow")? > input.metadata()?.len() {
            bail!("local chunk exceeds source file");
        }
        input.seek(SeekFrom::Start(start + offset))?;
        let mut output = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .custom_flags(
                (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
            )
            .open(self.path("partial", hash)?)?;
        if !output.metadata()?.is_file() {
            bail!("partial must be regular file");
        }
        let mut remaining = size - offset;
        let mut buffer = [0u8; RANGE];
        while remaining > 0 {
            let n = remaining.min(RANGE as u64) as usize;
            input.read_exact(&mut buffer[..n])?;
            output.write_all(&buffer[..n])?;
            remaining -= n as u64;
        }
        drop(output);
        // offset synchronizes, verifies and atomically publishes a full partial.
        // Interrupted writes remain unadvertised and can resume on the next call.
        if self.offset(hash)? != size {
            self.db.execute(
                "INSERT INTO events(event,object) VALUES('chunk_corrupt',?)",
                [hash],
            )?;
            bail!("local chunk integrity failure; partial reset");
        }
        Ok(size)
    }
    /// Bounded metadata hint for advisory offers only. Does not authenticate
    /// bytes; execution and delivery must still use verified range/content paths.
    pub fn chunk_present(&self, hash: &str) -> Result<bool> {
        let size = self.expected(hash)?;
        let path = self.path("chunks", hash)?;
        if !path.try_exists()? {
            return Ok(false);
        }
        Ok(Self::file(&path)?.metadata()?.len() == size)
    }
    pub fn valid_chunk(&self, hash: &str) -> Result<bool> {
        let size = self.expected(hash)?;
        let path = self.path("chunks", hash)?;
        if !path.try_exists()? {
            return Ok(false);
        }
        let valid = Self::file(&path)?.metadata()?.len() == size
            && digest(&path, "dainet/chunk/v1")? == hash;
        if !valid {
            fs::remove_file(path)?;
            self.db
                .execute("UPDATE objects SET complete=0 WHERE hash=?", [hash])?;
            self.db.execute(
                "INSERT INTO events(event,object) VALUES('chunk_corrupt',?)",
                [hash],
            )?;
        }
        Ok(valid)
    }
    pub fn range(&self, hash: &str, offset: u64) -> Result<Vec<u8>> {
        let size = self.expected(hash)?;
        if offset >= size {
            bail!("invalid range offset");
        }
        let file = Self::file(&self.path("chunks", hash)?)?;
        let result = self.ranges.borrow_mut().read(file, hash, size, offset);
        if result.is_err() {
            // Preserve existing corruption quarantine/accounting behavior.
            self.valid_chunk(hash)?;
        }
        result
    }
    pub fn inventory(&self, root: &str) -> Result<Vec<Chunk>> {
        let model = manifest::verify(&self.manifest(root)?)?;
        let mut chunks = Vec::new();
        for chunk in model.chunks() {
            if self.valid_chunk(&chunk.hash)? {
                chunks.push(chunk);
            }
        }
        Ok(chunks)
    }
    pub fn pin(&self, root: &str, pin: bool) -> Result<()> {
        self.manifest(root)?;
        if self.db.execute(
            "UPDATE models SET pinned=? WHERE root=?",
            params![pin, root],
        )? != 1
        {
            bail!("unknown model");
        }
        Ok(())
    }
    pub fn lease(&self, root: &str, id: &str, expires: u64, now: u64) -> Result<()> {
        self.manifest(root)?;
        manifest::validate_hash(id)?;
        self.db
            .execute("DELETE FROM leases WHERE expires<=?", [now])?;
        if expires <= now || expires.saturating_sub(now) > 86400 {
            bail!("lease must expire within 24 hours");
        }
        let count: u64 = self
            .db
            .query_row("SELECT COUNT(*) FROM leases", [], |r| r.get(0))?;
        if count >= 1024 {
            bail!("lease table full");
        }
        self.db.execute(
            "INSERT INTO leases(id,root,expires) VALUES(?,?,?)",
            params![id, root, expires],
        )?;
        Ok(())
    }
    pub fn release_lease(&self, id: &str) -> Result<()> {
        manifest::validate_hash(id)?;
        self.db.execute("DELETE FROM leases WHERE id=?", [id])?;
        Ok(())
    }
    pub fn gc(&mut self, now: u64) -> Result<Vec<String>> {
        let root = self.root.clone();
        // Serialize candidate selection/file removal with lease creation. A
        // concurrent lease cannot promise content already selected for deletion.
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM leases WHERE expires<=?", [now])?;
        let scoped = chunk_leases::enabled(&tx)?;
        if scoped {
            tx.execute("DELETE FROM chunk_leases WHERE expires<=?1", [now])?;
        }
        let predicate = if scoped {
            " AND hash NOT IN (SELECT hash FROM chunk_lease_members JOIN chunk_leases ON lease=id WHERE expires>?1)"
        } else {
            ""
        };
        let sql = format!("SELECT hash FROM objects WHERE hash NOT IN(SELECT refs.hash FROM refs JOIN models USING(root) WHERE models.pinned=1 OR EXISTS(SELECT 1 FROM leases WHERE leases.root=models.root AND expires>?1)){predicate} LIMIT 16384");
        let mut q = tx.prepare(&sql)?;
        let candidates: Vec<String> = q
            .query_map([now], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        drop(q);
        for id in &candidates {
            for area in ["chunks", "partial"] {
                manifest::validate_hash(id)?;
                let path = root.join(area).join(&id[7..]);
                match fs::remove_file(path) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
            }
            tx.execute("DELETE FROM objects WHERE hash=?", [id])?;
            tx.execute("INSERT INTO events(event,object) VALUES('gc',?)", [id])?;
        }
        tx.commit()?;
        Ok(candidates)
    }
}
pub fn digest(path: &Path, domain: &str) -> Result<String> {
    let mut file = Store::file(path)?;
    let mut hasher = blake3::Hasher::new_derive_key(domain);
    let mut buffer = [0u8; RANGE];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}
fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("missing store directory")?;
    let temp = parent.join(format!(".tmp-{}", hex::encode(rand::random::<[u8; 16]>())));
    let result = (|| -> Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&temp, path)?;
        fs::File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if temp.exists() {
        fs::remove_file(temp)?;
    }
    result
}

#[cfg(test)]
mod tests;

/// Read only operator-selected local artifacts. This does not admit or execute them.
pub fn prepare(
    mut model: manifest::Manifest,
    directory: &Path,
    identity: &dainet_identity::Identity,
) -> Result<Vec<u8>> {
    if !(4096..=manifest::MAX_CHUNK).contains(&model.chunk_size)
        || model.artifacts.is_empty()
        || model.artifacts.len() > 128
    {
        bail!("invalid import bounds");
    }
    model.artifacts.sort_by(|a, b| a.path.cmp(&b.path));
    let mut count = 0;
    for artifact in &mut model.artifacts {
        if artifact.path.split('/').any(|part| {
            part.is_empty()
                || part == "."
                || part == ".."
                || !part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        }) {
            bail!("invalid import artifact path");
        }
        let path = directory.join(&artifact.path);
        for ancestor in path.ancestors() {
            if fs::symlink_metadata(ancestor)?.file_type().is_symlink() {
                bail!("import symlink forbidden");
            }
        }
        let mut file = Store::file(&path)?;
        artifact.size = 0;
        artifact.chunks.clear();
        let mut whole = blake3::Hasher::new_derive_key("dainet/artifact/v1");
        loop {
            let mut chunk = blake3::Hasher::new_derive_key("dainet/chunk/v1");
            let mut size = 0;
            while size < model.chunk_size {
                let mut buffer = [0u8; RANGE];
                let capacity = (model.chunk_size - size).min(RANGE as u64) as usize;
                let n = file.read(&mut buffer[..capacity])?;
                if n == 0 {
                    break;
                }
                whole.update(&buffer[..n]);
                chunk.update(&buffer[..n]);
                size += n as u64;
            }
            if size == 0 {
                break;
            }
            count += 1;
            if count > manifest::MAX_CHUNKS {
                bail!("too many model chunks");
            }
            artifact.size += size;
            artifact.chunks.push(Chunk {
                hash: format!("blake3:{}", chunk.finalize().to_hex()),
                size,
            });
        }
        artifact.hash = format!("blake3:{}", whole.finalize().to_hex());
    }
    model.total_size = model.artifacts.iter().map(|a| a.size).sum();
    model.merkle_root = manifest::merkle(&model.chunks())?;
    model.sign(identity)
}

/// Client-side streaming completion check; never holds the daemon store lock.
pub fn verify_artifacts(root: &Path, model: &manifest::Manifest) -> Result<()> {
    model.validate()?;
    verify_artifact_list(root, model.artifacts.iter().collect())
}
fn verify_artifact_list(root: &Path, artifacts: Vec<&manifest::Artifact>) -> Result<()> {
    for artifact in artifacts {
        let mut whole = blake3::Hasher::new_derive_key("dainet/artifact/v1");
        for chunk in &artifact.chunks {
            let mut file = Store::file(&root.join("chunks").join(&chunk.hash[7..]))?;
            if file.metadata()?.len() != chunk.size {
                bail!("incomplete artifact chunk");
            }
            let mut part = blake3::Hasher::new_derive_key("dainet/chunk/v1");
            let mut buffer = [0u8; RANGE];
            let mut remaining = chunk.size;
            while remaining > 0 {
                let take = remaining.min(RANGE as u64) as usize;
                file.read_exact(&mut buffer[..take])?;
                part.update(&buffer[..take]);
                whole.update(&buffer[..take]);
                remaining -= take as u64;
            }
            if format!("blake3:{}", part.finalize().to_hex()) != chunk.hash {
                bail!("artifact chunk corruption");
            }
        }
        if format!("blake3:{}", whole.finalize().to_hex()) != artifact.hash {
            bail!("artifact hash mismatch");
        }
    }
    Ok(())
}

pub fn verify_execution(root: &Path, model: &manifest::Manifest, stage: u32) -> Result<()> {
    model.validate()?;
    verify_artifact_list(root, manifest::execution_artifacts(model, stage)?)
}
