//! Application-wide ancestry guard for terminal execution-marker retirement.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Floor {
    version: u32,
    genesis: String,
    height: u64,
    hash: String,
}
pub(super) struct History {
    namespace: PathBuf,
    genesis: [u8; 32],
    _lock: fs::File,
}
fn private_file(file: &fs::File, maximum: u64) -> Result<()> {
    let meta = file.metadata()?;
    ensure!(
        meta.is_file()
            && meta.uid() == rustix::process::getuid().as_raw()
            && meta.mode() & 0o777 == 0o600
            && meta.nlink() == 1
            && meta.len() <= maximum,
        "runtime history file permissions/size"
    );
    Ok(())
}
impl History {
    pub fn open(base: &Path, genesis: [u8; 32]) -> Result<Self> {
        let history = base.join("execution-history");
        create_private_directory(&history, base, None)?;
        let namespace = history.join(hex::encode(genesis));
        create_private_directory(&namespace, &history, Some(64))?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(
                (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
            )
            .open(namespace.join(".lock"))?;
        private_file(&lock, 0)?;
        rustix::fs::flock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive)
            .context("runtime application history busy")?;
        Ok(Self {
            namespace,
            genesis,
            _lock: lock,
        })
    }
    fn floor(&self) -> Result<Option<Floor>> {
        let file = match fs::OpenOptions::new()
            .read(true)
            .custom_flags(
                (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
            )
            .open(self.namespace.join("floor.json"))
        {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        private_file(&file, 1024)?;
        let mut bytes = Vec::new();
        file.take(1025).read_to_end(&mut bytes)?;
        let floor: Floor = serde_json::from_slice(&bytes)?;
        ensure!(
            floor.version == 1
                && floor.genesis == hex::encode(self.genesis)
                && floor.height > 0
                && floor.hash.len() == 64
                && hex::encode(hex::decode(&floor.hash)?) == floor.hash,
            "runtime history floor scope"
        );
        Ok(Some(floor))
    }
    pub fn checkpoint(&self) -> Result<Option<(u64, [u8; 32])>> {
        self.floor()?
            .map(|f| Ok((f.height, hex::decode(f.hash)?.as_slice().try_into()?)))
            .transpose()
    }
    pub fn check(&self, verifier: &mut DurableVerifier, now: Time) -> Result<()> {
        if let Some(floor) = self.floor()? {
            verifier.pin_execution_ancestor(
                floor.height,
                &hex::decode(floor.hash)?.as_slice().try_into()?,
                now,
            )?;
        }
        Ok(())
    }
    pub fn marker_count(&self) -> Result<usize> {
        let mut count = 0;
        for entry in fs::read_dir(&self.namespace)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_str().context("runtime history filename")?;
            if matches!(name, ".lock" | "floor.json" | ".floor.tmp") {
                continue;
            }
            ensure!(
                name.len() == 64
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "unexpected runtime history entry"
            );
            count += 1;
            ensure!(count <= 4096, "runtime history capacity");
        }
        Ok(count)
    }
    fn publish_floor(&self, verifier: &mut DurableVerifier, now: Time) -> Result<()> {
        self.check(verifier, now)?;
        let head = verifier.checkpoint();
        let hash: [u8; 32] = head.block_hash.as_bytes().try_into()?;
        verifier.pin_execution_ancestor(head.height, &hash, now)?;
        let floor = Floor {
            version: 1,
            genesis: hex::encode(self.genesis),
            height: head.height,
            hash: hex::encode(hash),
        };
        let path = self.namespace.join(".floor.tmp");
        let mut file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(
                (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
            )
            .open(&path)?;
        private_file(&file, 1024)?;
        file.set_len(0)?;
        file.write_all(&serde_json::to_vec(&floor)?)?;
        file.sync_all()?;
        fs::rename(&path, self.namespace.join("floor.json"))?;
        fs::File::open(&self.namespace)?.sync_all()?;
        Ok(())
    }
    pub fn cleanup(&self, verifier: &mut DurableVerifier, now: Time) -> Result<()> {
        let pending = verifier.pending_work_cleanup()?;
        if pending.is_empty() {
            return Ok(());
        }
        // A later descendant is a stronger floor than each retired proof's head.
        // Persist it before deleting any cross-profile execution marker.
        self.publish_floor(verifier, now)?;
        for item in pending.into_iter().take(64) {
            let funding = item.funding;
            ensure!(
                funding.genesis == self.genesis,
                "runtime cleanup application"
            );
            for role in &funding.lines {
                let line = role.terms.as_ref().context("runtime cleanup line")?;
                let mut key = funding.intent.clone();
                key.extend_from_slice(&line.work_id);
                let name = hex::encode(blake3::derive_key(
                    "dainet/broker-runtime-tombstone/v1",
                    &key,
                ));
                let path = self.namespace.join(name);
                let file = match fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(
                        (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
                    )
                    .open(&path)
                {
                    Ok(file) => file,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(e.into()),
                };
                private_file(&file, 96)?;
                let mut bytes = Vec::new();
                file.take(97).read_to_end(&mut bytes)?;
                key.extend_from_slice(&funding.job);
                ensure!(bytes == key, "runtime cleanup marker scope mismatch");
                fs::remove_file(path)?;
            }
            fs::File::open(&self.namespace)?.sync_all()?;
            verifier.acknowledge_work_cleanup(&funding.intent.as_slice().try_into()?)?;
        }
        Ok(())
    }
}
