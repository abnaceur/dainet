//! Scope guards for bounded public settlement history. Never selects consensus
//! trust: callers authenticate roots with the independent finality verifier.
use crate::Journal;
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use dainet_settlement::reference_funding::{scoped_intent, scoped_work_id, Funding};
use prost::Message;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};

const TABLES: &[&str] = &[
    "public_requests",
    "settlement_transfer_receipts",
    "settlement_custody_reviews",
    "settlement_closed_assignments",
    "settlement_closed",
    "settlement_inbox",
    "settlement_outbox",
    "settlement_provider_evidence",
    "settlement_provider_results",
    "settlement_dispatch",
    "settlement_deliveries",
    "settlement_votes",
    "settlement_vote_attempts",
];
const DOMAIN: &[u8] = b"dainet/local-settlement-archive/v1\0";
const MAX_ARCHIVES: u64 = 32;
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAGIC: &[u8] = b"DAINET-SETTLEMENT-ARCHIVE-1\n";
type RetentionHead = (Vec<u8>, Vec<u8>, u64, u64, Vec<u8>);

pub struct TerminalEvidence<'a> {
    pub genesis: &'a [u8; 32],
    pub height: u64,
    pub root: &'a [u8; 32],
    pub intent: &'a [u8; 32],
    pub proof: &'a [u8],
}
#[derive(serde::Serialize)]
pub struct SettlementArchiveSummary {
    pub records: u64,
    pub height: u64,
    pub checksum: String,
}

pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS settlement_retention(id INTEGER PRIMARY KEY CHECK(id=1),genesis BLOB NOT NULL CHECK(length(genesis)=32),owner BLOB NOT NULL CHECK(length(owner)=32),height INTEGER NOT NULL CHECK(height>=0),ordinal INTEGER NOT NULL CHECK(ordinal>=0),digest BLOB NOT NULL CHECK(length(digest)=32));
        CREATE TRIGGER IF NOT EXISTS settlement_retention_no_delete BEFORE DELETE ON settlement_retention BEGIN SELECT RAISE(ABORT,'retention floor'); END;
        CREATE TRIGGER IF NOT EXISTS settlement_retention_monotonic BEFORE UPDATE ON settlement_retention WHEN NEW.genesis!=OLD.genesis OR NEW.owner!=OLD.owner OR NEW.height<OLD.height OR NEW.ordinal<OLD.ordinal BEGIN SELECT RAISE(ABORT,'retention rollback/scope'); END;
        CREATE TABLE IF NOT EXISTS settlement_scopes(intent BLOB PRIMARY KEY CHECK(length(intent)=32),funding BLOB NOT NULL CHECK(length(funding)<=16384),deadline INTEGER NOT NULL CHECK(deadline>0));
        CREATE TRIGGER IF NOT EXISTS settlement_scope_no_update BEFORE UPDATE ON settlement_scopes BEGIN SELECT RAISE(ABORT,'immutable settlement scope'); END;
        CREATE TABLE IF NOT EXISTS settlement_retirement_permit(intent BLOB PRIMARY KEY CHECK(length(intent)=32));
        CREATE TABLE IF NOT EXISTS settlement_terminal_proofs(intent BLOB PRIMARY KEY CHECK(length(intent)=32),height INTEGER NOT NULL CHECK(height>0),payload BLOB NOT NULL CHECK(length(payload)<=131072),signature BLOB NOT NULL CHECK(length(signature)=64));
        CREATE TRIGGER IF NOT EXISTS settlement_terminal_no_update BEFORE UPDATE ON settlement_terminal_proofs BEGIN SELECT RAISE(ABORT,'immutable terminal proof'); END;
        CREATE TABLE IF NOT EXISTS settlement_archives(ordinal INTEGER PRIMARY KEY,payload BLOB NOT NULL CHECK(length(payload)<=8388608),signature BLOB NOT NULL CHECK(length(signature)=64),digest BLOB NOT NULL CHECK(length(digest)=32));
        CREATE TRIGGER IF NOT EXISTS settlement_archive_no_update BEFORE UPDATE ON settlement_archives BEGIN SELECT RAISE(ABORT,'immutable settlement archive'); END;
        CREATE TRIGGER IF NOT EXISTS settlement_archive_no_delete BEFORE DELETE ON settlement_archives WHEN OLD.ordinal>(SELECT ordinal-32 FROM settlement_retention WHERE id=1) BEGIN SELECT RAISE(ABORT,'retained settlement archive'); END;")?;
    for table in TABLES {
        db.execute_batch(&format!("CREATE TRIGGER IF NOT EXISTS {table}_scope_insert BEFORE INSERT ON {table} WHEN EXISTS(SELECT 1 FROM settlement_retention) AND NOT EXISTS(SELECT 1 FROM settlement_scopes WHERE intent=NEW.intent) BEGIN SELECT RAISE(ABORT,'unregistered or retired settlement scope'); END;
            CREATE TRIGGER IF NOT EXISTS {table}_scope_update BEFORE UPDATE ON {table} WHEN EXISTS(SELECT 1 FROM settlement_retention) AND NOT EXISTS(SELECT 1 FROM settlement_scopes WHERE intent=NEW.intent) BEGIN SELECT RAISE(ABORT,'unregistered or retired settlement scope'); END;"))?;
    }
    for table in [
        "settlement_closed_assignments",
        "settlement_closed",
        "settlement_provider_results",
    ] {
        db.execute_batch(&format!("DROP TRIGGER IF EXISTS {table}_no_delete;
            CREATE TRIGGER {table}_no_delete BEFORE DELETE ON {table} WHEN NOT EXISTS(SELECT 1 FROM settlement_retirement_permit WHERE intent=OLD.intent) BEGIN SELECT RAISE(ABORT,'preserve settlement history'); END;"))?;
    }
    for table in ["settlement_scopes", "settlement_terminal_proofs"] {
        db.execute_batch(&format!("CREATE TRIGGER IF NOT EXISTS {table}_no_delete BEFORE DELETE ON {table} WHEN NOT EXISTS(SELECT 1 FROM settlement_retirement_permit WHERE intent=OLD.intent) BEGIN SELECT RAISE(ABORT,'preserve settlement scope'); END;"))?;
    }
    let pending: u64 = db.query_row(
        "SELECT count(*) FROM settlement_retirement_permit",
        [],
        |r| r.get(0),
    )?;
    ensure!(pending == 0, "unfinished settlement retirement permission");
    Ok(())
}

pub(super) fn register(
    db: &Connection,
    funding: &Funding,
    observed_height: Option<u64>,
) -> Result<()> {
    let enabled: Option<(Vec<u8>, u64)> = db
        .query_row(
            "SELECT genesis,height FROM settlement_retention WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((genesis, floor)) = enabled else {
        return Ok(());
    };
    ensure!(
        funding.version == 3
            && funding.genesis == genesis
            && funding.intent == scoped_intent(funding)?
            && funding.lines.len() <= 33
            && observed_height.is_none_or(|height| height >= floor),
        "settlement scope or stale root"
    );
    for role in &funding.lines {
        let line = role.terms.as_ref().context("settlement line missing")?;
        ensure!(
            line.work_id == scoped_work_id(&funding.intent, role.role, &line.payee)?,
            "settlement work identity"
        );
    }
    let bytes = funding.encode_to_vec();
    ensure!(bytes.len() <= 16384, "settlement scope size");
    let old: Option<Vec<u8>> = db
        .query_row(
            "SELECT funding FROM settlement_scopes WHERE intent=?1",
            [&funding.intent],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(old) = old {
        ensure!(old == bytes, "settlement funding changed");
    } else {
        ensure!(
            funding.final_deadline > floor,
            "settlement scope behind retired floor"
        );
        let count: u64 =
            db.query_row("SELECT count(*) FROM settlement_scopes", [], |r| r.get(0))?;
        ensure!(count < 4096, "settlement scope capacity");
        db.execute(
            "INSERT INTO settlement_scopes VALUES(?1,?2,?3)",
            params![funding.intent, bytes, funding.final_deadline],
        )?;
    }
    Ok(())
}

fn signature(key: &[u8], domain: &[u8], payload: &[u8], bytes: &[u8]) -> Result<()> {
    ed25519_dalek::VerifyingKey::from_bytes(&key.try_into()?)?.verify_strict(
        &[domain, payload].concat(),
        &ed25519_dalek::Signature::from_slice(bytes)?,
    )?;
    Ok(())
}
fn capture(db: &Connection, table: &str, intent: &[u8]) -> Result<Vec<Value>> {
    use rusqlite::types::ValueRef;
    let mut statement = db.prepare(&format!(
        "SELECT * FROM {table} WHERE intent=?1 ORDER BY rowid LIMIT 8193"
    ))?;
    let mut rows = statement.query([intent])?;
    let mut values = Vec::new();
    let mut size = 0;
    while let Some(row) = rows.next()? {
        ensure!(values.len() < 8192, "settlement archive row bound");
        let mut cells = Vec::new();
        for column in 0..row.as_ref().column_count() {
            cells.push(match row.get_ref(column)? {
                ValueRef::Integer(n) => json!(["integer", n]),
                ValueRef::Text(b) => json!(["text", std::str::from_utf8(b)?]),
                ValueRef::Blob(b) => json!(["blob", hex::encode(b)]),
                _ => anyhow::bail!("unsupported settlement archive cell"),
            });
        }
        let value = json!({"table":table,"cells":cells});
        size += serde_json::to_vec(&value)?.len();
        ensure!(size <= MAX_BYTES, "settlement archive payload bound");
        values.push(value);
    }
    Ok(values)
}
fn verify_terminal(
    db: &Connection,
    key: &[u8],
    genesis: &[u8; 32],
    intent: &[u8],
    payload: &[u8],
    signed: &[u8],
) -> Result<()> {
    signature(key, b"dainet/local-terminal-proof/v1\0", payload, signed)?;
    let value: Value = serde_json::from_slice(payload)?;
    ensure!(
        serde_json::to_vec(&value)? == payload
            && value["version"] == 1
            && value["genesis"] == hex::encode(genesis)
            && value["intent"] == hex::encode(intent),
        "terminal archive scope"
    );
    let rules = match value.get("rules") {
        None => 7,
        Some(value) => u32::try_from(value.as_u64().context("terminal rules")?)?,
    };
    ensure!(matches!(rules, 7 | 8), "unsupported terminal rules");
    let height = value["height"].as_u64().context("terminal height")?;
    let root: [u8; 32] = hex::decode(value["root"].as_str().context("terminal root")?)?
        .as_slice()
        .try_into()?;
    let proof = hex::decode(value["proof"].as_str().context("terminal proof")?)?;
    let bytes: Vec<u8> = db.query_row(
        "SELECT funding FROM settlement_scopes WHERE intent=?1",
        [intent],
        |r| r.get(0),
    )?;
    let funding = Funding::decode(bytes.as_slice())?;
    let intent: &[u8; 32] = intent.try_into()?;
    if proof.first() == Some(&8) {
        ensure!(
            height >= funding.final_deadline,
            "terminal absence before deadline"
        );
        dainet_public_application::reference::proof::verify_absence_for_rules(
            &proof, genesis, height, &root, 2, intent, rules,
        )?;
    } else {
        let hold = dainet_public_application::reference::proof::verify_reservation_for_rules(
            &proof, genesis, height, &root, intent, rules,
        )?;
        ensure!(
            hold.remaining == 0 && hold.funding.as_ref() == Some(&funding),
            "terminal archive funding mismatch"
        );
    }
    Ok(())
}

impl Journal {
    /// Stop polling expired holds only when a terminal record is retained or
    /// no requester is still waiting for its accounting outcome.
    pub fn terminal_watch_complete(&self, intent: &[u8; 32], height: u64) -> Result<bool> {
        let value:Option<(u64,bool,bool)>=self.0.query_row("SELECT deadline,EXISTS(SELECT 1 FROM settlement_closed WHERE intent=?1),EXISTS(SELECT 1 FROM public_requests WHERE intent=?1 AND length(outcome)=0) FROM settlement_scopes WHERE intent=?1",[intent],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        Ok(value.is_some_and(|(deadline, closed, pending)| {
            height > deadline.saturating_add(64) && (closed || !pending)
        }))
    }
    /// Enable only from owner-pinned rules 7. Existing legacy mode is unchanged
    /// until this explicit call; another network/key cannot replace the scope.
    pub fn enable_scoped_retention(&mut self, genesis: &[u8; 32], owner: &Identity) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT OR IGNORE INTO settlement_retention VALUES(1,?1,?2,0,0,zeroblob(32))",
            params![genesis, owner.public_key()],
        )?;
        let (g, k): (Vec<u8>, Vec<u8>) = tx.query_row(
            "SELECT genesis,owner FROM settlement_retention WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure!(
            g == genesis && k == owner.public_key(),
            "settlement retention owner/network changed"
        );
        tx.commit()?;
        Ok(())
    }
    /// Call with the funding authenticated at the current finality root.
    pub fn register_scoped_settlement(&mut self, funding: &Funding, height: u64) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        register(&tx, funding, Some(height))?;
        tx.commit()?;
        Ok(())
    }
    /// The root must come from the fresh durable verifier. Inclusion is checked
    /// again here before retaining the proof under the configured local key.
    pub fn retain_terminal_proof(
        &mut self,
        owner: &Identity,
        evidence: TerminalEvidence<'_>,
    ) -> Result<()> {
        self.retain_terminal_proof_for_rules(7, owner, evidence)
    }
    pub fn retain_terminal_proof_for_rules(
        &mut self,
        rules: u32,
        owner: &Identity,
        evidence: TerminalEvidence<'_>,
    ) -> Result<()> {
        ensure!(matches!(rules, 7 | 8), "unsupported terminal rules");
        let TerminalEvidence {
            genesis,
            height,
            root,
            intent,
            proof,
        } = evidence;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if proof.first() == Some(&8) {
            dainet_public_application::reference::proof::verify_absence_for_rules(
                proof, genesis, height, root, 2, intent, rules,
            )?;
            let bytes: Option<Vec<u8>> = tx
                .query_row(
                    "SELECT funding FROM settlement_scopes WHERE intent=?1",
                    [intent],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(bytes) = bytes else {
                tx.commit()?;
                return Ok(());
            };
            let funding = Funding::decode(bytes.as_slice())?;
            if height < funding.final_deadline {
                tx.commit()?;
                return Ok(());
            }
            register(&tx, &funding, Some(height))?;
        } else {
            let reservation =
                dainet_public_application::reference::proof::verify_reservation_for_rules(
                    proof, genesis, height, root, intent, rules,
                )?;
            ensure!(reservation.remaining == 0, "nonterminal scheduler proof");
            let funding = reservation.funding.as_ref().context("terminal funding")?;
            register(&tx, funding, Some(height))?;
            let closed: Option<Vec<u8>> = tx
                .query_row(
                    "SELECT reservation FROM settlement_closed WHERE intent=?1",
                    [intent],
                    |r| r.get(0),
                )
                .optional()?;
            ensure!(
                closed
                    .as_ref()
                    .is_none_or(|bytes| *bytes == reservation.encode_to_vec()),
                "terminal proof differs from recorded settlement"
            );
        }
        let (g, k): (Vec<u8>, Vec<u8>) = tx.query_row(
            "SELECT genesis,owner FROM settlement_retention WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure!(
            g == genesis && k == owner.public_key(),
            "terminal proof owner/network"
        );
        let mut record = json!({"version":1,"genesis":hex::encode(genesis),"height":height,"root":hex::encode(root),"intent":hex::encode(intent),"proof":hex::encode(proof)});
        if rules == 8 {
            record["rules"] = json!(rules);
        }
        let payload = serde_json::to_vec(&record)?;
        let signed =
            owner.sign(&[b"dainet/local-terminal-proof/v1\0".as_slice(), &payload].concat());
        tx.execute(
            "INSERT OR IGNORE INTO settlement_terminal_proofs VALUES(?1,?2,?3,?4)",
            params![intent, height, payload, signed.as_slice()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Keep the 256 newest terminal scopes. Unfinished requester outcomes and
    /// queued/running execution are retained regardless of age or pressure.
    pub fn archive_terminal_settlements(
        &mut self,
        owner: &Identity,
        genesis: &[u8; 32],
        height: u64,
    ) -> Result<u64> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (g, k, floor, mut ordinal, mut previous): RetentionHead = tx.query_row(
            "SELECT genesis,owner,height,ordinal,digest FROM settlement_retention WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;
        ensure!(
            g == genesis && k == owner.public_key() && height >= floor,
            "archive owner/network or stale height"
        );
        verify_rows(&tx, genesis, &owner.public_key())?;
        let intents: Vec<Vec<u8>> = {
            let mut query=tx.prepare("SELECT p.intent FROM settlement_terminal_proofs p JOIN settlement_scopes s USING(intent) WHERE s.deadline+64<?1 AND NOT EXISTS(SELECT 1 FROM public_requests r WHERE r.intent=p.intent AND length(r.outcome)=0) AND NOT EXISTS(SELECT 1 FROM settlement_dispatch d WHERE d.intent=p.intent AND d.state IN ('QUEUED','RUNNING')) AND p.intent NOT IN (SELECT intent FROM settlement_terminal_proofs ORDER BY height DESC,intent DESC LIMIT 256) ORDER BY p.height,p.intent LIMIT 32")?;
            let rows = query.query_map([height], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        for intent in &intents {
            let (terminal, signed): (Vec<u8>, Vec<u8>) = tx.query_row(
                "SELECT payload,signature FROM settlement_terminal_proofs WHERE intent=?1",
                [intent],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            verify_terminal(&tx, &k, genesis, intent, &terminal, &signed)?;
            let mut records = Vec::new();
            for table in TABLES
                .iter()
                .copied()
                .chain(["settlement_scopes", "settlement_terminal_proofs"])
            {
                records.extend(capture(&tx, table, intent)?);
            }
            ordinal = ordinal
                .checked_add(1)
                .filter(|n| *n <= i64::MAX as u64)
                .context("settlement archive ordinal exhausted")?;
            let payload = serde_json::to_vec(
                &json!({"version":1,"genesis":hex::encode(genesis),"ordinal":ordinal,"height":height,"intent":hex::encode(intent),"previous":hex::encode(&previous),"records":records}),
            )?;
            ensure!(payload.len() <= MAX_BYTES, "settlement archive size");
            let signed = owner.sign(&[DOMAIN, &payload].concat());
            previous = blake3::hash(&payload).as_bytes().to_vec();
            tx.execute(
                "INSERT INTO settlement_archives VALUES(?1,?2,?3,?4)",
                params![ordinal, payload, signed.as_slice(), previous],
            )?;
            tx.execute(
                "UPDATE settlement_retention SET height=?1,ordinal=?2,digest=?3 WHERE id=1",
                params![height, ordinal, previous],
            )?;
            tx.execute(
                "INSERT INTO settlement_retirement_permit VALUES(?1)",
                [intent],
            )?;
            for table in TABLES
                .iter()
                .copied()
                .chain(["settlement_terminal_proofs", "settlement_scopes"])
            {
                tx.execute(&format!("DELETE FROM {table} WHERE intent=?1"), [intent])?;
            }
            tx.execute(
                "DELETE FROM settlement_retirement_permit WHERE intent=?1",
                [intent],
            )?;
            tx.execute(
                "DELETE FROM settlement_archives WHERE ordinal<=?1",
                [ordinal.saturating_sub(MAX_ARCHIVES)],
            )?;
        }
        tx.commit()?;
        Ok(intents.len() as u64)
    }
    pub fn export_settlement_archives(
        &mut self,
        genesis: &[u8; 32],
        key: &[u8; 32],
        output: &mut impl std::io::Write,
    ) -> Result<SettlementArchiveSummary> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        let (head, height, digest) = verify_rows(&tx, genesis, key)?;
        let mut hash = blake3::Hasher::new_derive_key("dainet/local-settlement-archive-file/v1");
        write_bytes(output, &mut hash, MAGIC)?;
        let header = serde_json::to_vec(
            &json!({"version":1,"genesis":hex::encode(genesis),"key":hex::encode(key),"ordinal":head,"height":height,"digest":hex::encode(digest)}),
        )?;
        write_frame(output, &mut hash, &header)?;
        let mut query = tx
            .prepare("SELECT payload,signature,digest FROM settlement_archives ORDER BY ordinal")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            write_frame(output, &mut hash, &row.get::<_, Vec<u8>>(0)?)?;
            write_bytes(output, &mut hash, &row.get::<_, Vec<u8>>(1)?)?;
            write_bytes(output, &mut hash, &row.get::<_, Vec<u8>>(2)?)?;
        }
        let checksum = hash.finalize();
        output.write_all(checksum.as_bytes())?;
        drop(rows);
        drop(query);
        tx.commit()?;
        Ok(SettlementArchiveSummary {
            records: head.min(MAX_ARCHIVES),
            height,
            checksum: checksum.to_hex().to_string(),
        })
    }
}

fn validate_record(
    payload: &[u8],
    signed: &[u8],
    digest: &[u8],
    key: &[u8],
    genesis: &[u8],
    ordinal: u64,
    previous: Option<&[u8]>,
) -> Result<u64> {
    ensure!(
        payload.len() <= MAX_BYTES && digest == blake3::hash(payload).as_bytes(),
        "settlement archive digest/size"
    );
    signature(key, DOMAIN, payload, signed)?;
    let value: Value = serde_json::from_slice(payload)?;
    ensure!(
        serde_json::to_vec(&value)? == payload
            && value["version"] == 1
            && value["ordinal"] == ordinal
            && value["genesis"] == hex::encode(genesis),
        "settlement archive record scope"
    );
    if let Some(previous) = previous {
        ensure!(
            value["previous"] == hex::encode(previous),
            "settlement archive chain"
        );
    } else if ordinal == 1 {
        ensure!(
            value["previous"] == hex::encode([0; 32]),
            "settlement archive origin"
        );
    }
    value["height"]
        .as_u64()
        .context("settlement archive height")
}
fn verify_rows(db: &Connection, genesis: &[u8; 32], key: &[u8; 32]) -> Result<(u64, u64, Vec<u8>)> {
    let (g, k, height, head, digest): RetentionHead = db.query_row(
        "SELECT genesis,owner,height,ordinal,digest FROM settlement_retention WHERE id=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    ensure!(
        g == genesis && k == key,
        "settlement archive expected identity/network"
    );
    let count: u64 = db.query_row("SELECT count(*) FROM settlement_archives", [], |r| r.get(0))?;
    ensure!(
        count == head.min(MAX_ARCHIVES),
        "settlement archive interval"
    );
    let mut query = db.prepare(
        "SELECT ordinal,payload,signature,digest FROM settlement_archives ORDER BY ordinal",
    )?;
    let mut rows = query.query([])?;
    let mut ordinal = head - count;
    let mut previous: Option<Vec<u8>> = None;
    let mut last = 0;
    while let Some(row) = rows.next()? {
        ordinal += 1;
        ensure!(
            row.get::<_, u64>(0)? == ordinal,
            "settlement archive ordinal"
        );
        let digest: Vec<u8> = row.get(3)?;
        let at = validate_record(
            &row.get::<_, Vec<u8>>(1)?,
            &row.get::<_, Vec<u8>>(2)?,
            &digest,
            key,
            genesis,
            ordinal,
            previous.as_deref(),
        )?;
        ensure!(
            at >= last && at <= height,
            "settlement archive height sequence"
        );
        previous = Some(digest);
        last = at;
    }
    ensure!(
        last == height && previous.unwrap_or_else(|| vec![0; 32]) == digest,
        "settlement archive head"
    );
    Ok((head, height, digest))
}
fn write_bytes(
    out: &mut impl std::io::Write,
    hash: &mut blake3::Hasher,
    bytes: &[u8],
) -> Result<()> {
    out.write_all(bytes)?;
    hash.update(bytes);
    Ok(())
}
fn write_frame(
    out: &mut impl std::io::Write,
    hash: &mut blake3::Hasher,
    bytes: &[u8],
) -> Result<()> {
    write_bytes(out, hash, &u32::try_from(bytes.len())?.to_be_bytes())?;
    write_bytes(out, hash, bytes)
}
fn read_bytes(
    input: &mut impl std::io::Read,
    hash: &mut blake3::Hasher,
    bytes: &mut [u8],
) -> Result<()> {
    input.read_exact(bytes)?;
    hash.update(bytes);
    Ok(())
}
fn read_frame(
    input: &mut impl std::io::Read,
    hash: &mut blake3::Hasher,
    maximum: usize,
) -> Result<Vec<u8>> {
    let mut size = [0; 4];
    read_bytes(input, hash, &mut size)?;
    let size = u32::from_be_bytes(size) as usize;
    ensure!(
        size > 0 && size <= maximum,
        "settlement archive frame bound"
    );
    let mut bytes = vec![0; size];
    read_bytes(input, hash, &mut bytes)?;
    Ok(bytes)
}
pub fn verify_settlement_archive(
    input: &mut impl std::io::Read,
    genesis: &[u8; 32],
    key: &[u8; 32],
) -> Result<SettlementArchiveSummary> {
    let mut hash = blake3::Hasher::new_derive_key("dainet/local-settlement-archive-file/v1");
    let mut magic = vec![0; MAGIC.len()];
    read_bytes(input, &mut hash, &mut magic)?;
    ensure!(magic == MAGIC, "settlement archive format");
    let bytes = read_frame(input, &mut hash, 4096)?;
    let header: Value = serde_json::from_slice(&bytes)?;
    ensure!(
        serde_json::to_vec(&header)? == bytes
            && header["version"] == 1
            && header["genesis"] == hex::encode(genesis)
            && header["key"] == hex::encode(key),
        "settlement archive expected scope"
    );
    let head = header["ordinal"]
        .as_u64()
        .filter(|n| *n <= i64::MAX as u64)
        .context("settlement archive head")?;
    let height = header["height"]
        .as_u64()
        .context("settlement archive height")?;
    let mut previous: Option<Vec<u8>> = None;
    let mut last = 0;
    for ordinal in head - head.min(MAX_ARCHIVES) + 1..=head {
        let payload = read_frame(input, &mut hash, MAX_BYTES)?;
        let mut signed = [0; 64];
        let mut digest = [0; 32];
        read_bytes(input, &mut hash, &mut signed)?;
        read_bytes(input, &mut hash, &mut digest)?;
        let at = validate_record(
            &payload,
            &signed,
            &digest,
            key,
            genesis,
            ordinal,
            previous.as_deref(),
        )?;
        ensure!(
            at >= last && at <= height,
            "settlement archive height sequence"
        );
        previous = Some(digest.to_vec());
        last = at;
    }
    ensure!(
        last == height && header["digest"] == hex::encode(previous.unwrap_or_else(|| vec![0; 32])),
        "settlement archive terminal digest"
    );
    let checksum = hash.finalize();
    let mut expected = [0; 32];
    input.read_exact(&mut expected)?;
    let mut trailing = [0; 1];
    ensure!(
        &expected == checksum.as_bytes() && input.read(&mut trailing)? == 0,
        "settlement archive checksum/trailing bytes"
    );
    Ok(SettlementArchiveSummary {
        records: head.min(MAX_ARCHIVES),
        height,
        checksum: checksum.to_hex().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schema_one_migrates_without_enabling_retirement_or_changing_legacy_requests() {
        let path = std::env::temp_dir().join(format!("dainet-scheduler-migration-{}", crate::id()));
        let mut journal = Journal::open(&path).unwrap();
        journal
            .approve_public_request(
                &[7; 32],
                b"legacy plan",
                b"legacy execution",
                b"legacy funding",
            )
            .unwrap();
        // Remove only the additive schema to reconstruct a legacy database.
        journal.0.execute_batch("DROP TABLE settlement_archives; DROP TABLE settlement_terminal_proofs; DROP TABLE settlement_retirement_permit; DROP TABLE settlement_scopes; DROP TABLE settlement_retention; DROP TABLE local_history_archives; DROP TABLE local_history_head; DROP TABLE local_history_permit; DROP TRIGGER jobs_no_delete; DROP TRIGGER local_history_admission; DROP INDEX jobs_local_retention; DELETE FROM work_metadata WHERE version>=2;").unwrap();
        drop(journal);
        let mut journal = Journal::open(&path).unwrap();
        assert_eq!(
            journal.public_request(&[7; 32]).unwrap().funding,
            b"legacy funding"
        );
        let enabled: u64 = journal
            .0
            .query_row("SELECT count(*) FROM settlement_retention", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(enabled, 0);
        journal
            .approve_public_request(&[8; 32], b"another plan", b"execution", b"funding")
            .unwrap();
        drop(journal);
        std::fs::remove_file(path).unwrap();
    }
}
