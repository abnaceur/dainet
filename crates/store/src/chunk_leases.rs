//! Expiring local cache protection, never payment or execution authority.
use crate::{manifest, Store};
use anyhow::{ensure, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

pub(crate) fn enabled(db: &Connection) -> Result<bool> {
    Ok(db.pragma_query_value::<u32, _>(None, "user_version", |r| r.get(0))? == 2)
}

pub(crate) fn check(db: &Connection) -> Result<()> {
    let count: u64 = db.query_row("SELECT count(*) FROM chunk_leases", [], |r| r.get(0))?;
    let members: u64 =
        db.query_row("SELECT count(*) FROM chunk_lease_members", [], |r| r.get(0))?;
    ensure!(count <= 64 && members <= 4096, "chunk lease capacity");
    Ok(())
}
fn initialize(db: &Connection) -> Result<()> {
    if enabled(db)? {
        return check(db);
    }
    db.execute_batch("CREATE TABLE chunk_leases(id TEXT PRIMARY KEY,root TEXT NOT NULL REFERENCES models(root),expires INTEGER NOT NULL CHECK(expires>0));
        CREATE TABLE chunk_lease_members(lease TEXT NOT NULL REFERENCES chunk_leases(id) ON DELETE CASCADE,hash TEXT NOT NULL REFERENCES objects(hash),size INTEGER NOT NULL CHECK(size>0),PRIMARY KEY(lease,hash));
        CREATE INDEX chunk_lease_hash ON chunk_lease_members(hash);
        CREATE TRIGGER chunk_lease_immutable BEFORE UPDATE ON chunk_leases BEGIN SELECT RAISE(ABORT,'immutable chunk lease'); END;
        CREATE TRIGGER chunk_lease_members_immutable BEFORE UPDATE ON chunk_lease_members BEGIN SELECT RAISE(ABORT,'immutable chunk lease members'); END;
        PRAGMA user_version=2;")?;
    Ok(())
}
impl Store {
    /// Pin only present complete chunks of this manifest. Caller must enforce
    /// quota/owner/funding admission before selecting a lease. No bytes download.
    pub fn lease_chunks(
        &mut self,
        root: &str,
        id: &str,
        chunks: &[(String, u64)],
        expires: u64,
        now: u64,
    ) -> Result<()> {
        manifest::validate_hash(id)?;
        self.manifest(root)?;
        ensure!(
            expires > now
                && expires <= i64::MAX as u64
                && expires - now <= 600
                && (1..=64).contains(&chunks.len())
                && chunks.windows(2).all(|p| p[0].0 < p[1].0),
            "chunk lease lifetime/count/order"
        );
        for (hash, size) in chunks {
            manifest::validate_hash(hash)?;
            ensure!(
                *size > 0 && *size <= manifest::MAX_CHUNK && self.chunk_present(hash)?,
                "chunk lease content absent"
            );
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (hash, size) in chunks {
            let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM refs JOIN objects USING(hash) WHERE refs.root=?1 AND refs.hash=?2 AND refs.size=?3 AND objects.size=?3 AND objects.complete=1)",params![root,hash,size],|r|r.get(0))?;
            ensure!(valid, "chunk lease manifest/content mismatch");
        }
        initialize(&tx)?;
        tx.execute("DELETE FROM chunk_leases WHERE expires<=?1", [now])?;
        let old: Option<(String, u64)> = tx
            .query_row(
                "SELECT root,expires FROM chunk_leases WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((old_root, old_expiry)) = old {
            let mut query = tx.prepare(
                "SELECT hash,size FROM chunk_lease_members WHERE lease=?1 ORDER BY hash",
            )?;
            let retained = query
                .query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u64>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            ensure!(
                old_root == root && old_expiry == expires && retained == chunks,
                "chunk lease retry changed"
            );
        } else {
            let count: u64 = tx.query_row("SELECT count(*) FROM chunk_leases", [], |r| r.get(0))?;
            ensure!(count < 64, "chunk lease capacity");
            tx.execute(
                "INSERT INTO chunk_leases VALUES(?1,?2,?3)",
                params![id, root, expires],
            )?;
            for (hash, size) in chunks {
                tx.execute(
                    "INSERT INTO chunk_lease_members VALUES(?1,?2,?3)",
                    params![id, hash, size],
                )?;
            }
        }
        check(&tx)?;
        tx.commit()?;
        Ok(())
    }
    pub fn release_chunk_lease(&self, id: &str) -> Result<()> {
        manifest::validate_hash(id)?;
        if enabled(&self.db)? {
            self.db
                .execute("DELETE FROM chunk_leases WHERE id=?1", [id])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::funded_transfer::tests::Fixture;
    fn seeded() -> (std::path::PathBuf, Store, Fixture, Vec<(String, u64)>) {
        let f = Fixture::new();
        let path = std::env::temp_dir().join(format!(
            "dainet-chunk-lease-{}",
            hex::encode(rand::random::<[u8; 16]>())
        ));
        let mut store = Store::open(&path, 1024 * 1024).unwrap();
        store
            .add_manifest(&f.manifest.clone().sign(&f.provider).unwrap())
            .unwrap();
        let chunks = f
            .job
            .chunks
            .iter()
            .zip(&f.bytes)
            .map(|(chunk, bytes)| {
                let hash = format!("blake3:{}", hex::encode(&chunk.digest));
                store.append(&hash, 0, bytes).unwrap();
                (hash, chunk.bytes)
            })
            .collect();
        (path, store, f, chunks)
    }
    #[test]
    fn chunk_leases_migrate_only_on_use_preserve_exact_subset_and_expire_after_restart() {
        let (path, mut store, f, chunks) = seeded();
        let root = f.manifest.id().unwrap();
        let id = manifest::hash("chunk-lease-test", b"scoped");
        let legacy = manifest::hash("chunk-lease-test", b"legacy");
        assert!(!enabled(&store.db).unwrap());
        let mut wrong = chunks[..1].to_vec();
        wrong[0].1 += 1;
        assert!(store.lease_chunks(&root, &id, &wrong, 130, 100).is_err());
        assert!(!enabled(&store.db).unwrap());
        store.lease(&root, &legacy, 110, 100).unwrap();
        store
            .lease_chunks(&root, &id, &chunks[..1], 130, 100)
            .unwrap();
        assert!(enabled(&store.db).unwrap());
        assert!(store
            .db
            .execute("UPDATE chunk_leases SET expires=131", [])
            .is_err());
        assert!(store
            .db
            .execute("UPDATE chunk_lease_members SET size=size+1", [])
            .is_err());
        assert!(store
            .lease_chunks(&root, &id, &chunks[..1], 131, 100)
            .is_err());
        assert!(store.gc(101).unwrap().is_empty());
        drop(store);
        let mut store = Store::open(&path, 1024 * 1024).unwrap();
        store
            .lease_chunks(&root, &id, &chunks[..1], 130, 101)
            .unwrap();
        let removed = store.gc(111).unwrap();
        assert_eq!(removed.len(), 2);
        assert!(!removed.contains(&chunks[0].0));
        assert!(!store.range(&chunks[0].0, 0).unwrap().is_empty());
        assert!(store.gc(129).unwrap().is_empty());
        assert_eq!(store.gc(130).unwrap(), vec![chunks[0].0.clone()]);
        check(&store.db).unwrap();
        assert_eq!(
            store
                .db
                .query_row::<u64, _, _>("SELECT count(*) FROM chunk_lease_members", [], |r| r
                    .get(0))
                .unwrap(),
            0
        );
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }
    #[test]
    fn concurrent_collection_cannot_delete_a_successfully_leased_chunk() {
        let (path, mut lease_store, f, chunks) = seeded();
        let root = f.manifest.id().unwrap();
        let mut gc_store = Store::open(&path, 1024 * 1024).unwrap();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let other = barrier.clone();
        let chosen = chunks[..1].to_vec();
        let expected = chosen[0].0.clone();
        let lease = std::thread::spawn(move || {
            other.wait();
            lease_store.lease_chunks(
                &root,
                &manifest::hash("chunk-lease-test", b"race"),
                &chosen,
                130,
                100,
            )
        });
        barrier.wait();
        let removed = gc_store.gc(100).unwrap();
        let created = lease.join().unwrap();
        if created.is_ok() {
            assert!(!removed.contains(&expected));
            assert!(!gc_store.range(&expected, 0).unwrap().is_empty());
        } else {
            assert!(removed.contains(&expected));
        }
        drop(gc_store);
        std::fs::remove_dir_all(path).unwrap();
    }
}
