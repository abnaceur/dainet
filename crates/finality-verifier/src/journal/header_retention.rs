//! Prune only behind a locally authenticated restart seal. Keep immutable hashes
//! needed by existing work tickets; neither conflicts nor authorizations expire.
use super::*;

pub(super) fn migrate(db: &Connection, pin: u64) -> Result<()> {
    db.execute_batch("CREATE TABLE header_retention(id INTEGER PRIMARY KEY CHECK(id=1), height INTEGER NOT NULL CHECK(height>=0), pin_height INTEGER NOT NULL);
        CREATE TABLE retained_header_hashes(height INTEGER PRIMARY KEY, hash BLOB NOT NULL CHECK(length(hash)=32));
        CREATE TRIGGER retained_hash_no_update BEFORE UPDATE ON retained_header_hashes BEGIN SELECT RAISE(ABORT,'immutable header hash'); END;
        CREATE TRIGGER retained_hash_no_delete BEFORE DELETE ON retained_header_hashes BEGIN SELECT RAISE(ABORT,'work history'); END;
        CREATE TRIGGER retention_no_delete BEFORE DELETE ON header_retention BEGIN SELECT RAISE(ABORT,'retention floor'); END;
        CREATE TRIGGER retention_no_rollback BEFORE UPDATE ON header_retention WHEN NEW.height<OLD.height OR NEW.pin_height!=OLD.pin_height BEGIN SELECT RAISE(ABORT,'retention rollback'); END;
        DROP TRIGGER headers_no_delete;
        CREATE TRIGGER headers_no_delete BEFORE DELETE ON headers WHEN OLD.height >= (SELECT height FROM header_retention WHERE id=1) OR OLD.height = (SELECT pin_height FROM header_retention WHERE id=1) BEGIN SELECT RAISE(ABORT,'active header'); END;
        DROP TRIGGER seals_no_delete;
        CREATE TRIGGER seals_no_delete BEFORE DELETE ON restart_seals WHEN OLD.height >= COALESCE((SELECT height FROM restart_seals ORDER BY height DESC LIMIT 1 OFFSET 1),0) BEGIN SELECT RAISE(ABORT,'active restart seal'); END;")?;
    db.execute("INSERT INTO header_retention VALUES(1,0,?1)", [pin])?;
    Ok(())
}

pub(super) fn compact(db: &Connection, head: u64, bytes: u64) -> Result<()> {
    let seal: Option<u64> =
        db.query_row("SELECT max(height) FROM restart_seals", [], |r| r.get(0))?;
    let Some(seal) = seal else {
        return Ok(());
    };
    let by_bytes: u64 = db.query_row(
        "SELECT height FROM headers WHERE total_bytes-length(payload)>=?1 ORDER BY height LIMIT 1",
        [bytes.saturating_sub(MAX_BYTES)],
        |r| r.get(0),
    )?;
    let floor = by_bytes.max(head.saturating_sub(MAX_HEADERS - 1));
    ensure!(
        floor <= seal,
        "retention cannot cross latest authenticated seal"
    );
    let previous: u64 =
        db.query_row("SELECT height FROM header_retention WHERE id=1", [], |r| {
            r.get(0)
        })?;
    if floor > previous {
        // Some records use application state height and some use header height.
        // Match their authenticated hashes, not an assumed height offset.
        db.execute("INSERT OR IGNORE INTO retained_header_hashes SELECT height,hash FROM headers WHERE height<?1 AND hash IN (SELECT header_hash FROM start_preparations UNION SELECT header_hash FROM work_starts UNION SELECT header_hash FROM runtime_admissions)", [floor])?;
        let conflicts: u64 = db.query_row("SELECT count(*) FROM retained_header_hashes r JOIN headers h ON r.height=h.height WHERE r.hash!=h.hash", [], |r| r.get(0))?;
        ensure!(conflicts == 0, "retained work header conflict");
        let count: u64 = db.query_row("SELECT count(*) FROM retained_header_hashes", [], |r| {
            r.get(0)
        })?;
        ensure!(count <= 3 * 4096, "retained work header capacity");
        db.execute("UPDATE header_retention SET height=?1 WHERE id=1", [floor])?;
        db.execute("DELETE FROM headers WHERE height<?1 AND height!=(SELECT pin_height FROM header_retention WHERE id=1)", [floor])?;
    }
    db.execute("DELETE FROM restart_seals WHERE height < COALESCE((SELECT height FROM restart_seals ORDER BY height DESC LIMIT 1 OFFSET 1),0)", [])?;
    Ok(())
}

pub(crate) fn hash(db: &Connection, height: u64) -> Result<Vec<u8>> {
    known_hash(db, height)?.context("work checkpoint missing")
}
pub(super) fn known_hash(db: &Connection, height: u64) -> Result<Option<Vec<u8>>> {
    let mut hashes = db.prepare("SELECT hash FROM headers WHERE height=?1 UNION SELECT hash FROM retained_header_hashes WHERE height=?1")?;
    let values = hashes
        .query_map([height], |r| r.get::<_, Vec<u8>>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(values.len() <= 1, "work checkpoint conflicting");
    Ok(values.into_iter().next())
}
