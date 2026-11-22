//! Durable security and provisional evidence journals. No global consensus.
pub mod capability;
pub mod custody;
use anyhow::{bail, Result};
use dainet_protocol::VerifiedEnvelope;
use rusqlite::{params, Connection, OpenFlags, TransactionBehavior};
use serde::Serialize;
use std::{os::unix::fs::PermissionsExt, path::Path};

pub struct Journal(Connection);
#[derive(Serialize)]
pub struct JournalSummary {
    pub schema_version: u32,
    pub event_count: u64,
    pub recent_event_types: Vec<String>,
}
impl Journal {
    pub fn open(path: &Path) -> Result<Self> {
        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        if path != Path::new(":memory:") {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        connection.busy_timeout(std::time::Duration::from_secs(3))?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "FULL")?;
        let version: u32 = connection.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > 2 {
            bail!("database schema newer than this daemon");
        }
        if version == 0 {
            connection.execute_batch("BEGIN IMMEDIATE;
                CREATE TABLE audit(id INTEGER PRIMARY KEY, at INTEGER NOT NULL, event TEXT NOT NULL, commitment BLOB NOT NULL);
                CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit BEGIN SELECT RAISE(ABORT,'append only'); END;
                CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit BEGIN SELECT RAISE(ABORT,'append only'); END;
                CREATE TABLE nonces(issuer BLOB NOT NULL, nonce BLOB NOT NULL, expires INTEGER NOT NULL, PRIMARY KEY(issuer,nonce));
                CREATE INDEX nonce_expiry ON nonces(expires);
                CREATE TABLE sequences(issuer BLOB NOT NULL, kind INTEGER NOT NULL, last INTEGER NOT NULL, PRIMARY KEY(issuer,kind));
                PRAGMA user_version=1; COMMIT;")?;
        }
        if version < 2 {
            connection.execute_batch(
                "BEGIN IMMEDIATE;
                CREATE TABLE outgoing(kind INTEGER PRIMARY KEY, sequence INTEGER NOT NULL);
                CREATE TABLE bans(peer TEXT PRIMARY KEY);
                CREATE TABLE peer_addresses(peer TEXT NOT NULL,address TEXT NOT NULL,seen INTEGER NOT NULL,PRIMARY KEY(peer,address));
                PRAGMA user_version=2; COMMIT;",
            )?;
        }
        Ok(Self(connection))
    }
    pub fn next_sequence(&mut self, kind: u32) -> Result<u64> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous: u64 = tx.query_row(
            "SELECT COALESCE((SELECT sequence FROM outgoing WHERE kind=?1),0)",
            params![kind],
            |r| r.get(0),
        )?;
        let next = previous
            .checked_add(1)
            .filter(|n| *n <= i64::MAX as u64)
            .ok_or_else(|| anyhow::anyhow!("sequence exhausted"))?;
        tx.execute("INSERT INTO outgoing(kind,sequence) VALUES(?1,?2) ON CONFLICT(kind) DO UPDATE SET sequence=excluded.sequence",params![kind,next])?;
        tx.commit()?;
        Ok(next)
    }
    pub fn remember_address(&mut self, peer: &str, address: &str, at: u64) -> Result<()> {
        if peer.len() > 128 || address.len() > 256 {
            bail!("peer address exceeds limits");
        }
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM peer_addresses WHERE seen<?1",
            params![at.saturating_sub(604800)],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO peer_addresses(peer,address,seen) VALUES(?1,?2,?3)",
            params![peer, address, at],
        )?;
        tx.execute("DELETE FROM peer_addresses WHERE rowid NOT IN (SELECT rowid FROM peer_addresses ORDER BY seen DESC,rowid DESC LIMIT 256)",[])?;
        tx.execute("DELETE FROM peer_addresses WHERE peer=?1 AND rowid NOT IN (SELECT rowid FROM peer_addresses WHERE peer=?1 ORDER BY seen DESC,rowid DESC LIMIT 4)",params![peer])?;
        tx.commit()?;
        Ok(())
    }
    pub fn known_addresses(&self) -> Result<Vec<(String, String)>> {
        let mut statement = self
            .0
            .prepare("SELECT peer,address FROM peer_addresses ORDER BY seen DESC LIMIT 256")?;
        let rows = statement
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
    pub fn bans(&self) -> Result<Vec<String>> {
        let mut statement = self.0.prepare("SELECT peer FROM bans LIMIT 64")?;
        let rows = statement
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(rows)
    }
    pub fn set_ban(&self, peer: &str, banned: bool) -> Result<()> {
        if peer.len() > 128 {
            bail!("peer identifier too long");
        }
        if banned {
            let count: u64 = self
                .0
                .query_row("SELECT COUNT(*) FROM bans", [], |r| r.get(0))?;
            let exists: bool = self.0.query_row(
                "SELECT EXISTS(SELECT 1 FROM bans WHERE peer=?1)",
                params![peer],
                |r| r.get(0),
            )?;
            if count >= 64 && !exists {
                bail!("persistent ban capacity reached");
            }
            self.0
                .execute("INSERT OR IGNORE INTO bans(peer) VALUES(?1)", params![peer])?;
        } else {
            self.0
                .execute("DELETE FROM bans WHERE peer=?1", params![peer])?;
        }
        Ok(())
    }
    pub fn audit(&self, at: u64, event: &str, commitment: &[u8]) -> Result<()> {
        if at > i64::MAX as u64 || event.len() > 64 || commitment.len() > 32 {
            bail!("audit event exceeds limits");
        }
        self.0.execute(
            "INSERT INTO audit(at,event,commitment) VALUES(?1,?2,?3)",
            params![at, event, commitment],
        )?;
        Ok(())
    }
    pub fn accept(&mut self, envelope: &VerifiedEnvelope, now: u64) -> Result<()> {
        let body = envelope.body();
        if body.version != 1 || body.expires_at <= now {
            bail!("envelope expired before acceptance");
        }
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM nonces WHERE expires<=?1", params![now])?;
        let count: u64 = tx.query_row("SELECT COUNT(*) FROM nonces", [], |r| r.get(0))?;
        if count >= 4096 {
            bail!("replay cache capacity reached");
        }
        let last: Option<u64> = tx
            .query_row(
                "SELECT last FROM sequences WHERE issuer=?1 AND kind=?2",
                params![body.issuer, body.kind],
                |r| r.get(0),
            )
            .optional()?;
        if last.is_some_and(|n| body.sequence <= n) {
            bail!("replayed or out-of-order sequence");
        }
        // Bound persistent issuers. Trust/authorization must be checked before this interface.
        let issuers: u64 = tx.query_row("SELECT COUNT(*) FROM sequences", [], |r| r.get(0))?;
        if last.is_none() && issuers >= 4096 {
            bail!("sequence table capacity reached");
        }
        tx.execute(
            "INSERT INTO nonces(issuer,nonce,expires) VALUES(?1,?2,?3)",
            params![body.issuer, body.nonce, body.expires_at],
        )?;
        tx.execute("INSERT INTO sequences(issuer,kind,last) VALUES(?1,?2,?3) ON CONFLICT(issuer,kind) DO UPDATE SET last=excluded.last",params![body.issuer,body.kind,body.sequence])?;
        tx.execute(
            "INSERT INTO audit(at,event,commitment) VALUES(?1,'envelope_accepted',?2)",
            params![now, envelope.id().as_slice()],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn summary(path: &Path) -> Result<JournalSummary> {
        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        let schema_version = connection.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let event_count =
            connection.query_row("SELECT COALESCE(MAX(id),0) FROM audit", [], |r| r.get(0))?;
        let mut statement =
            connection.prepare("SELECT event FROM audit ORDER BY id DESC LIMIT 10")?;
        let recent_event_types = statement
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(JournalSummary {
            schema_version,
            event_count,
            recent_event_types,
        })
    }
}
use rusqlite::OptionalExtension;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn journal_is_append_only() {
        let journal = Journal::open(Path::new(":memory:")).unwrap();
        journal.audit(100, "startup", &[]).unwrap();
        assert!(journal.0.execute("DELETE FROM audit", []).is_err());
        assert!(journal
            .0
            .execute("UPDATE audit SET event='changed'", [])
            .is_err());
    }
}

#[cfg(test)]
mod replay_tests {
    use super::*;
    use dainet_identity::Identity;
    use dainet_protocol::{sign, verify, SignedEnvelope};
    use prost::Message;
    #[test]
    fn replay_nonce_sequence_and_restart_are_transactional() {
        let key = Identity::generate();
        let path = std::env::temp_dir().join(format!("dainet-replay-{}.sqlite", key.node_id()));
        let first = sign(&key, 1, 1, 1000, 1100, vec![1]).unwrap();
        let mut journal = Journal::open(&path).unwrap();
        journal
            .accept(&verify(&first, 1, 1000).unwrap(), 1000)
            .unwrap();
        assert!(journal
            .accept(&verify(&first, 1, 1000).unwrap(), 1000)
            .is_err());
        drop(journal);
        let mut journal = Journal::open(&path).unwrap();
        assert!(journal
            .accept(&verify(&first, 1, 1000).unwrap(), 1000)
            .is_err());
        let mut reused = SignedEnvelope::decode(first.as_slice()).unwrap();
        let body = reused.body.as_mut().unwrap();
        body.sequence = 2;
        let mut signing = b"dainet/signed-envelope/v1\0".to_vec();
        signing.extend(body.encode_to_vec());
        reused.signature = key.sign(&signing).to_vec();
        assert!(journal
            .accept(&verify(&reused.encode_to_vec(), 1, 1000).unwrap(), 1000)
            .is_err());
        let second = sign(&key, 1, 2, 1000, 1100, vec![2]).unwrap();
        journal
            .accept(&verify(&second, 1, 1000).unwrap(), 1000)
            .unwrap();
        assert!(journal
            .accept(&verify(&second, 1, 1000).unwrap(), 1100)
            .is_err());
        drop(journal);
        std::fs::remove_file(path).unwrap();
    }
}

pub mod credits;
