//! Rules-7 local authorization retirement. Finality and terminal scope are
//! mandatory; archive signatures do not establish network or accounting truth.
use super::*;
use dainet_public_application::reference::proof;
use dainet_settlement::reference_funding::{scoped_intent, scoped_work_id, Funding};
use rusqlite::types::ValueRef;
use serde_json::{json, Value};

const DOMAIN: &[u8] = b"dainet/local-work-retirement/v1\0";
const MAX_ARCHIVES: u64 = 32;
const MAX_ARCHIVE_BYTES: usize = 2 * 1024 * 1024;
const MAGIC: &[u8] = b"DAINET-WORK-ARCHIVE-1\n";

pub struct WorkArchiveSummary {
    pub records: u64,
    pub latest_height: u64,
    pub digest: [u8; 32],
}

fn write_hashed(
    output: &mut impl std::io::Write,
    hash: &mut blake3::Hasher,
    bytes: &[u8],
) -> Result<()> {
    output.write_all(bytes)?;
    hash.update(bytes);
    Ok(())
}
fn write_frame(
    output: &mut impl std::io::Write,
    hash: &mut blake3::Hasher,
    bytes: &[u8],
) -> Result<()> {
    write_hashed(output, hash, &u32::try_from(bytes.len())?.to_be_bytes())?;
    write_hashed(output, hash, bytes)
}
fn read_hashed(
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
    let mut length = [0; 4];
    read_hashed(input, hash, &mut length)?;
    let length = u32::from_be_bytes(length) as usize;
    ensure!(length > 0 && length <= maximum, "work archive frame bounds");
    let mut bytes = vec![0; length];
    read_hashed(input, hash, &mut bytes)?;
    Ok(bytes)
}

/// Verify local archival signatures and stream integrity against an independently
/// supplied local key and original pin metadata. This is not consensus finality,
/// a trust import, or a determination of a missing scope's accounting outcome.
pub fn verify_work_archive(
    input: &mut impl std::io::Read,
    expected_key: &[u8; 32],
    expected_pin: &[u8],
) -> Result<WorkArchiveSummary> {
    let key = ed25519_dalek::VerifyingKey::from_bytes(expected_key)?;
    let mut hash = blake3::Hasher::new_derive_key("dainet/local-work-archive-file/v1");
    let mut magic = vec![0; MAGIC.len()];
    read_hashed(input, &mut hash, &mut magic)?;
    ensure!(magic == MAGIC, "work archive format");
    let bytes = read_frame(input, &mut hash, 8192)?;
    let header: Value = serde_json::from_slice(&bytes)?;
    ensure!(
        serde_json::to_vec(&header)? == bytes
            && header["version"] == 1
            && header["key"] == hex::encode(expected_key)
            && header["pin"] == hex::encode(expected_pin),
        "work archive expected key/pin"
    );
    let head = header["ordinal"].as_u64().context("work archive ordinal")?;
    let count = header["count"].as_u64().context("work archive count")?;
    let height = header["height"].as_u64().context("work archive height")?;
    ensure!(
        head <= i64::MAX as u64 && count == head.min(MAX_ARCHIVES),
        "work archive interval"
    );
    let mut previous = None;
    let mut last_height = 0;
    for ordinal in head - count + 1..=head {
        let payload = read_frame(input, &mut hash, MAX_ARCHIVE_BYTES)?;
        let mut signature = [0; 64];
        let mut digest = [0; 32];
        read_hashed(input, &mut hash, &mut signature)?;
        read_hashed(input, &mut hash, &mut digest)?;
        ensure!(
            blake3::hash(&payload).as_bytes() == &digest,
            "work archive digest"
        );
        key.verify_strict(
            &[DOMAIN, &payload].concat(),
            &ed25519_dalek::Signature::from_bytes(&signature),
        )?;
        let value: Value = serde_json::from_slice(&payload)?;
        let at = value["height"]
            .as_u64()
            .context("work archive record height")?;
        ensure!(
            serde_json::to_vec(&value)? == payload
                && value["version"] == 1
                && value["ordinal"] == ordinal
                && value["pin"] == hex::encode(expected_pin)
                && at >= last_height,
            "work archive record scope"
        );
        if let Some(previous) = previous {
            ensure!(
                value["previous"] == hex::encode(previous),
                "work archive chain"
            );
        } else if ordinal == 1 {
            ensure!(
                value["previous"] == hex::encode([0; 32]),
                "work archive origin"
            );
        }
        previous = Some(digest);
        last_height = at;
    }
    ensure!(
        last_height == height && header["digest"] == hex::encode(previous.unwrap_or([0; 32])),
        "work archive terminal state"
    );
    let digest = *hash.finalize().as_bytes();
    let mut stored = [0; 32];
    input.read_exact(&mut stored)?;
    let mut trailing = [0; 1];
    ensure!(
        stored == digest && input.read(&mut trailing)? == 0,
        "work archive checksum/trailing bytes"
    );
    Ok(WorkArchiveSummary {
        records: count,
        latest_height: height,
        digest,
    })
}

pub struct WorkRetirement<'a> {
    pub genesis: [u8; 32],
    pub intent: [u8; 32],
    pub reservation_proof: &'a [u8],
    pub maximum_header_age_seconds: u64,
}

/// Durable post-commit cleanup. It cannot authorize work or assert a payout.
pub struct WorkCleanup {
    pub funding: Funding,
    pub header_height: u64,
    pub header_hash: [u8; 32],
}
const CLEANUP_DOMAIN: &[u8] = b"dainet/local-work-cleanup/v1\0";

fn cleanup_payload(pin: &[u8], funding: &[u8], height: u64, hash: &[u8]) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(
        &json!({"pin":hex::encode(pin),"funding":hex::encode(funding),"height":height,"hash":hex::encode(hash)}),
    )?)
}

pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE work_scopes(intent BLOB PRIMARY KEY CHECK(length(intent)=32), funding BLOB NOT NULL CHECK(length(funding)<=16384), deadline INTEGER NOT NULL CHECK(deadline>0));
        CREATE TABLE work_cleanup(intent BLOB PRIMARY KEY CHECK(length(intent)=32), funding BLOB NOT NULL CHECK(length(funding)<=16384), height INTEGER NOT NULL CHECK(height>0), hash BLOB NOT NULL CHECK(length(hash)=32), signature BLOB NOT NULL CHECK(length(signature)=64));
        CREATE TRIGGER work_cleanup_no_update BEFORE UPDATE ON work_cleanup BEGIN SELECT RAISE(ABORT,'immutable work cleanup'); END;
        CREATE TABLE work_retirement_permit(intent BLOB PRIMARY KEY CHECK(length(intent)=32));
        CREATE TABLE work_retirement_ids(work_id BLOB PRIMARY KEY CHECK(length(work_id)=32));
        CREATE TABLE work_archive_head(id INTEGER PRIMARY KEY CHECK(id=1), ordinal INTEGER NOT NULL CHECK(ordinal>=0), height INTEGER NOT NULL CHECK(height>=0), digest BLOB NOT NULL CHECK(length(digest)=32));
        INSERT INTO work_archive_head VALUES(1,0,0,zeroblob(32));
        CREATE TABLE work_archives(ordinal INTEGER PRIMARY KEY, height INTEGER NOT NULL, payload BLOB NOT NULL CHECK(length(payload)<=2097152), digest BLOB NOT NULL CHECK(length(digest)=32), signature BLOB NOT NULL CHECK(length(signature)=64));
        CREATE TRIGGER work_scopes_no_update BEFORE UPDATE ON work_scopes BEGIN SELECT RAISE(ABORT,'immutable work scope'); END;
        CREATE TRIGGER work_scopes_no_delete BEFORE DELETE ON work_scopes WHEN NOT EXISTS(SELECT 1 FROM work_retirement_permit WHERE intent=OLD.intent) BEGIN SELECT RAISE(ABORT,'work scope'); END;
        CREATE TRIGGER work_archive_no_update BEFORE UPDATE ON work_archives BEGIN SELECT RAISE(ABORT,'immutable work archive'); END;
        CREATE TRIGGER work_archive_no_delete BEFORE DELETE ON work_archives WHEN OLD.ordinal>(SELECT ordinal-32 FROM work_archive_head WHERE id=1) BEGIN SELECT RAISE(ABORT,'recent work archive'); END;
        CREATE TRIGGER work_archive_head_no_delete BEFORE DELETE ON work_archive_head BEGIN SELECT RAISE(ABORT,'work audit head'); END;
        CREATE TRIGGER work_archive_head_monotonic BEFORE UPDATE ON work_archive_head WHEN NEW.ordinal!=OLD.ordinal+1 OR NEW.height<OLD.height BEGIN SELECT RAISE(ABORT,'work audit rollback'); END;")?;
    for (table, trigger) in [
        ("start_preparations", "preparations_no_delete"),
        ("work_starts", "work_starts_no_delete"),
        ("runtime_admissions", "runtime_admissions_no_delete"),
        ("signed_funding", "signed_funding_no_delete"),
        ("funding_replacements", "replacements_no_delete"),
        ("retired_funding", "retired_funding_no_delete"),
        ("signed_cancellations", "cancellations_no_delete"),
    ] {
        db.execute_batch(&format!("DROP TRIGGER {trigger}; CREATE TRIGGER {trigger} BEFORE DELETE ON {table} WHEN NOT EXISTS(SELECT 1 FROM work_retirement_permit WHERE intent=OLD.intent) BEGIN SELECT RAISE(ABORT,'work retirement proof required'); END;"))?;
    }
    for table in ["signed_starts", "signed_results"] {
        db.execute_batch(&format!("DROP TRIGGER {table}_no_delete; CREATE TRIGGER {table}_no_delete BEFORE DELETE ON {table} WHEN NOT EXISTS(SELECT 1 FROM work_retirement_ids WHERE work_id=OLD.work_id) BEGIN SELECT RAISE(ABORT,'work retirement proof required'); END;"))?;
    }
    db.execute_batch("DROP TRIGGER retained_hash_no_delete;
        CREATE TRIGGER retained_hash_no_delete BEFORE DELETE ON retained_header_hashes WHEN NOT EXISTS(SELECT 1 FROM work_retirement_permit) OR OLD.hash IN (SELECT header_hash FROM start_preparations UNION SELECT header_hash FROM work_starts UNION SELECT header_hash FROM runtime_admissions) BEGIN SELECT RAISE(ABORT,'referenced work header'); END;")?;
    Ok(())
}

pub(crate) fn remember_scope(db: &Connection, rules: u32, funding: &Funding) -> Result<()> {
    if rules < 7 {
        return Ok(());
    }
    ensure!(matches!(rules, 7 | 8), "unsupported retirement rules");
    ensure!(
        funding.version == 3
            && funding.intent == scoped_intent(funding)?
            && funding.lines.len() <= 33,
        "retirement funding scope"
    );
    for role in &funding.lines {
        let line = role.terms.as_ref().context("retirement role missing")?;
        ensure!(
            line.work_id == scoped_work_id(&funding.intent, role.role, &line.payee)?,
            "retirement work identity"
        );
    }
    let bytes = funding.encode_to_vec();
    ensure!(bytes.len() <= 16384, "work scope bounds");
    let old: Option<Vec<u8>> = db
        .query_row(
            "SELECT funding FROM work_scopes WHERE intent=?1",
            [&funding.intent],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(old) = old {
        ensure!(old == bytes, "work scope changed");
    } else {
        let count: u64 = db.query_row("SELECT count(*) FROM work_scopes", [], |r| r.get(0))?;
        ensure!(count < 4096, "work scope capacity; preserve history");
        db.execute(
            "INSERT INTO work_scopes VALUES(?1,?2,?3)",
            params![&funding.intent, bytes, funding.final_deadline],
        )?;
    }
    Ok(())
}

pub(super) fn verify_archives(
    db: &Connection,
    signer: Option<&Identity>,
    pin: &[u8],
    maximum_height: u64,
) -> Result<()> {
    let permits: u64 = db.query_row("SELECT (SELECT count(*) FROM work_retirement_permit)+(SELECT count(*) FROM work_retirement_ids)", [], |r| r.get(0))?;
    ensure!(permits == 0, "unfinished work retirement permission");
    let (head, height, digest): (u64, u64, Vec<u8>) = db.query_row(
        "SELECT ordinal,height,digest FROM work_archive_head WHERE id=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let count: u64 = db.query_row("SELECT count(*) FROM work_archives", [], |r| r.get(0))?;
    ensure!(
        height <= maximum_height,
        "work archive is ahead of verified history"
    );
    ensure!(
        count == head.min(MAX_ARCHIVES),
        "work archive count mismatch"
    );
    if head == 0 {
        ensure!(
            height == 0 && digest == vec![0; 32],
            "initial work audit head"
        );
        return Ok(());
    }
    let signer = signer.context("work archives require configured local identity")?;
    let key = ed25519_dalek::VerifyingKey::from_bytes(&signer.public_key())?;
    let mut ordinal = head - count;
    let mut previous: Option<Vec<u8>> = None;
    let mut last_height = 0;
    let mut statement = db.prepare(
        "SELECT ordinal,height,payload,digest,signature FROM work_archives ORDER BY ordinal",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        ordinal += 1;
        let n: u64 = row.get(0)?;
        let h: u64 = row.get(1)?;
        let payload: Vec<u8> = row.get(2)?;
        let hash: Vec<u8> = row.get(3)?;
        let signature: Vec<u8> = row.get(4)?;
        ensure!(
            n == ordinal
                && h >= last_height
                && payload.len() <= MAX_ARCHIVE_BYTES
                && blake3::hash(&payload).as_bytes() == hash.as_slice(),
            "work archive record mismatch"
        );
        key.verify_strict(
            &[DOMAIN, &payload].concat(),
            &ed25519_dalek::Signature::from_slice(&signature)?,
        )?;
        let value: Value = serde_json::from_slice(&payload)?;
        ensure!(
            serde_json::to_vec(&value)? == payload
                && value["version"] == 1
                && value["ordinal"] == n
                && value["height"] == h
                && value["pin"] == hex::encode(pin),
            "work archive scope"
        );
        if let Some(previous) = previous {
            ensure!(
                value["previous"] == hex::encode(previous),
                "work archive audit chain"
            );
        } else if ordinal == 1 {
            ensure!(
                value["previous"] == hex::encode([0; 32]),
                "work archive origin"
            );
        }
        previous = Some(hash);
        last_height = h;
    }
    ensure!(
        ordinal == head && last_height == height && previous.as_ref() == Some(&digest),
        "work archive terminal head"
    );
    Ok(())
}

fn capture(db: &Connection, table: &str, column: &str, key: &[u8]) -> Result<Vec<Value>> {
    let mut statement = db.prepare(&format!(
        "SELECT * FROM {table} WHERE {column}=?1 ORDER BY rowid"
    ))?;
    let mut rows = statement.query([key])?;
    let mut output = Vec::new();
    while let Some(row) = rows.next()? {
        ensure!(output.len() < 4096, "work archive row bounds");
        let mut cells = Vec::new();
        for index in 0..row.as_ref().column_count() {
            cells.push(match row.get_ref(index)? {
                ValueRef::Integer(n) => json!(["integer", n]),
                ValueRef::Text(bytes) => json!(["text", std::str::from_utf8(bytes)?]),
                ValueRef::Blob(bytes) => json!(["blob", hex::encode(bytes)]),
                _ => anyhow::bail!("unexpected work archive cell"),
            });
        }
        output.push(json!({"table":table,"cells":cells}));
    }
    Ok(output)
}

impl DurableVerifier {
    pub fn pending_work_cleanup(&self) -> Result<Vec<WorkCleanup>> {
        guard(&self.db, &self.verifier, self.bytes)?;
        let signer = self
            .signer
            .as_ref()
            .context("work cleanup requires configured local identity")?;
        let key = ed25519_dalek::VerifyingKey::from_bytes(&signer.public_key())?;
        let mut statement=self.db.prepare("SELECT intent,funding,height,hash,signature FROM work_cleanup ORDER BY height,intent LIMIT 4097")?;
        let mut rows = statement.query([])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            let intent: Vec<u8> = row.get(0)?;
            let bytes: Vec<u8> = row.get(1)?;
            let height: u64 = row.get(2)?;
            let hash: Vec<u8> = row.get(3)?;
            let signature: Vec<u8> = row.get(4)?;
            ensure!(
                result.len() < 4096 && bytes.len() <= 16384 && height <= self.checkpoint().height,
                "work cleanup bounds"
            );
            key.verify_strict(
                &[
                    CLEANUP_DOMAIN,
                    &cleanup_payload(&self.pin_metadata, &bytes, height, &hash)?,
                ]
                .concat(),
                &ed25519_dalek::Signature::from_slice(&signature)?,
            )?;
            let funding = Funding::decode(bytes.as_slice())?;
            ensure!(
                funding.encode_to_vec() == bytes
                    && funding.intent == intent
                    && funding.version == 3
                    && funding.intent == scoped_intent(&funding)?,
                "work cleanup scope"
            );
            result.push(WorkCleanup {
                funding,
                header_height: height,
                header_hash: hash.as_slice().try_into()?,
            });
        }
        Ok(result)
    }

    /// Call only after all application-wide marker cleanup is durably complete.
    /// Clients with no external markers may acknowledge immediately.
    pub fn acknowledge_work_cleanup(&mut self, intent: &[u8; 32]) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        tx.execute(
            "DELETE FROM work_cleanup WHERE intent=?1",
            [intent.as_slice()],
        )?;
        tx.commit()?;
        Ok(())
    }
    /// Export retained local audit records without changing any client trust.
    /// Callers publish the output only after this method and durable flushing
    /// succeed; a writer error must never be treated as a complete archive.
    pub fn export_work_archives(
        &mut self,
        output: &mut impl std::io::Write,
    ) -> Result<WorkArchiveSummary> {
        let signer = self
            .signer
            .as_ref()
            .context("work archive requires configured local identity")?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        guard(&tx, &self.verifier, self.bytes)?;
        verify_archives(
            &tx,
            Some(signer),
            &self.pin_metadata,
            self.verifier.checkpoint().height.saturating_sub(1),
        )?;
        let (head, height, digest): (u64, u64, Vec<u8>) = tx.query_row(
            "SELECT ordinal,height,digest FROM work_archive_head WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let mut hash = blake3::Hasher::new_derive_key("dainet/local-work-archive-file/v1");
        write_hashed(output, &mut hash, MAGIC)?;
        write_frame(
            output,
            &mut hash,
            &serde_json::to_vec(
                &json!({"version":1,"ordinal":head,"height":height,"count":head.min(MAX_ARCHIVES),"digest":hex::encode(digest),"key":hex::encode(signer.public_key()),"pin":hex::encode(&self.pin_metadata)}),
            )?,
        )?;
        {
            let mut statement =
                tx.prepare("SELECT payload,signature,digest FROM work_archives ORDER BY ordinal")?;
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                write_frame(output, &mut hash, &row.get::<_, Vec<u8>>(0)?)?;
                write_hashed(output, &mut hash, &row.get::<_, Vec<u8>>(1)?)?;
                write_hashed(output, &mut hash, &row.get::<_, Vec<u8>>(2)?)?;
            }
        }
        let digest = *hash.finalize().as_bytes();
        output.write_all(&digest)?;
        output.flush()?;
        tx.commit()?;
        Ok(WorkArchiveSummary {
            records: head.min(MAX_ARCHIVES),
            latest_height: height,
            digest,
        })
    }
    /// Local fetch hints only. They grant no authorization and must receive
    /// independently verified terminal proofs before anything is removed.
    pub fn pending_work_retirements(&self) -> Result<Vec<Funding>> {
        guard(&self.db, &self.verifier, self.bytes)?;
        let mut statement = self
            .db
            .prepare("SELECT funding FROM work_scopes ORDER BY deadline,intent LIMIT 4097")?;
        let rows = statement.query_map([], |r| r.get::<_, Vec<u8>>(0))?;
        let mut scopes = Vec::new();
        for bytes in rows {
            let bytes = bytes?;
            ensure!(
                scopes.len() < 4096 && bytes.len() <= 16384,
                "work scope bounds"
            );
            let funding = Funding::decode(bytes.as_slice())?;
            ensure!(funding.encode_to_vec() == bytes, "noncanonical work scope");
            scopes.push(funding);
        }
        Ok(scopes)
    }

    /// A true return means local authorization history was retired. It says
    /// nothing about a missing scope's past charge, refund or model result.
    /// Verify courier observations, preserving still-active scopes unchanged.
    pub fn retire_observed_work(&mut self, request: WorkRetirement<'_>, now: Time) -> Result<bool> {
        self.retire_observed_work_for_rules(7, request, now)
    }
    pub fn retire_observed_work_for_rules(
        &mut self,
        rules: u32,
        request: WorkRetirement<'_>,
        now: Time,
    ) -> Result<bool> {
        ensure!(matches!(rules, 7 | 8), "unsupported retirement rules");
        let root = self.verified_head(now)?;
        if request.reservation_proof.first() == Some(&8) {
            proof::verify_absence_for_rules(
                request.reservation_proof,
                &request.genesis,
                root.state_height,
                &root.root,
                2,
                &request.intent,
                rules,
            )?;
            if !self
                .pending_work_retirements()?
                .iter()
                .any(|f| f.intent == request.intent && root.state_height >= f.final_deadline)
            {
                return Ok(false);
            }
        } else {
            let hold = proof::verify_reservation_for_rules(
                request.reservation_proof,
                &request.genesis,
                root.state_height,
                &root.root,
                &request.intent,
                rules,
            )?;
            if hold.remaining != 0 {
                return Ok(false);
            }
        }
        self.retire_scoped_work_for_rules(rules, request, now)
    }

    pub fn retire_scoped_work(&mut self, request: WorkRetirement<'_>, now: Time) -> Result<bool> {
        self.retire_scoped_work_for_rules(7, request, now)
    }
    pub fn retire_scoped_work_for_rules(
        &mut self,
        rules: u32,
        request: WorkRetirement<'_>,
        now: Time,
    ) -> Result<bool> {
        ensure!(matches!(rules, 7 | 8), "unsupported retirement rules");
        let identity = self
            .signer
            .as_ref()
            .context("work retirement requires configured local identity")?
            .clone();
        fresh(&self.verifier, now)?;
        ensure!(
            (1..=30).contains(&request.maximum_header_age_seconds)
                && self.verifier.head.time() <= now
                && now
                    < (self.verifier.head.time()
                        + std::time::Duration::from_secs(request.maximum_header_age_seconds))?
                && self.checkpoint().chain_id.as_str()
                    == format!("dainet-{}", hex::encode(&request.genesis[..20])),
            "work retirement freshness or chain"
        );
        let root = crate::state_root(&self.verifier.head)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        let bytes: Option<Vec<u8>> = tx
            .query_row(
                "SELECT funding FROM work_scopes WHERE intent=?1",
                [request.intent.as_slice()],
                |r| r.get(0),
            )
            .optional()?;
        let Some(bytes) = bytes else {
            tx.commit()?;
            return Ok(false);
        };
        ensure!(bytes.len() <= 16384, "work scope bounds");
        let funding = Funding::decode(bytes.as_slice())?;
        ensure!(
            funding.encode_to_vec() == bytes
                && funding.genesis == request.genesis
                && funding.intent == request.intent
                && funding.version == 3
                && funding.intent == scoped_intent(&funding)?,
            "work retirement scope"
        );
        if request.reservation_proof.first() == Some(&8) {
            ensure!(
                root.state_height >= funding.final_deadline,
                "work scope has not expired"
            );
            proof::verify_absence_for_rules(
                request.reservation_proof,
                &request.genesis,
                root.state_height,
                &root.root,
                2,
                &request.intent,
                rules,
            )?;
        } else {
            let hold = proof::verify_reservation_for_rules(
                request.reservation_proof,
                &request.genesis,
                root.state_height,
                &root.root,
                &request.intent,
                rules,
            )?;
            ensure!(
                hold.funding.as_ref() == Some(&funding) && hold.remaining == 0,
                "work scope is still active or differs"
            );
        }
        verify_archives(&tx, Some(&identity), &self.pin_metadata, root.state_height)?;
        let mut rows = Vec::new();
        // Preserve the exact hashes that become unreferenced when this intent's
        // preparation/admission records are removed in the same transaction.
        {
            let mut statement = tx.prepare("SELECT height,hash FROM retained_header_hashes WHERE hash NOT IN (SELECT header_hash FROM start_preparations WHERE intent!=?1 UNION SELECT header_hash FROM work_starts WHERE intent!=?1 UNION SELECT header_hash FROM runtime_admissions WHERE intent!=?1) ORDER BY height")?;
            let mut hashes = statement.query([request.intent.as_slice()])?;
            while let Some(row) = hashes.next()? {
                ensure!(rows.len() < 3 * 4096, "retired header hash bound");
                rows.push(json!({"table":"retained_header_hashes","cells":[["integer",row.get::<_,u64>(0)?],["blob",hex::encode(row.get::<_,Vec<u8>>(1)?)]]}));
            }
        }
        let intent_tables = [
            "start_preparations",
            "work_starts",
            "runtime_admissions",
            "signed_funding",
            "funding_replacements",
            "retired_funding",
            "signed_cancellations",
            "work_scopes",
        ];
        for table in intent_tables {
            rows.extend(capture(&tx, table, "intent", &request.intent)?);
        }
        let mut ids = std::collections::BTreeSet::new();
        for role in &funding.lines {
            let line = role.terms.as_ref().context("retirement role")?;
            ensure!(
                line.work_id == scoped_work_id(&funding.intent, role.role, &line.payee)?
                    && ids.insert(line.work_id.clone()),
                "retirement work scope"
            );
            for table in ["signed_starts", "signed_results"] {
                rows.extend(capture(&tx, table, "work_id", &line.work_id)?);
            }
        }
        let (old, previous): (u64, Vec<u8>) = tx.query_row(
            "SELECT ordinal,digest FROM work_archive_head WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let ordinal = old
            .checked_add(1)
            .context("work archive ordinal exhausted")?;
        let mut record = json!({"version":1,"ordinal":ordinal,"height":root.state_height,"pin":hex::encode(&self.pin_metadata),"previous":hex::encode(previous),"header":hex::encode(serde_json::to_vec(&self.verifier.head)?),"root":hex::encode(root.root),"observed_at":now.to_string(),"funding":hex::encode(bytes),"proof":hex::encode(request.reservation_proof),"rows":rows});
        if rules == 8 {
            record["rules"] = json!(rules);
        }
        let payload = serde_json::to_vec(&record)?;
        ensure!(
            payload.len() <= MAX_ARCHIVE_BYTES,
            "work archive payload bounds"
        );
        let digest = blake3::hash(&payload);
        let signature = identity.sign(&[DOMAIN, &payload].concat());
        let pending: u64 = tx.query_row("SELECT count(*) FROM work_cleanup", [], |r| r.get(0))?;
        ensure!(pending < 4096, "pending work cleanup capacity");
        let checkpoint = self.verifier.checkpoint();
        let cleanup = cleanup_payload(
            &self.pin_metadata,
            &funding.encode_to_vec(),
            checkpoint.height,
            checkpoint.block_hash.as_bytes(),
        )?;
        let cleanup_signature = identity.sign(&[CLEANUP_DOMAIN, &cleanup].concat());
        tx.execute(
            "INSERT INTO work_cleanup VALUES(?1,?2,?3,?4,?5)",
            params![
                &funding.intent,
                funding.encode_to_vec(),
                checkpoint.height,
                checkpoint.block_hash.as_bytes(),
                cleanup_signature.as_slice()
            ],
        )?;
        tx.execute(
            "INSERT INTO work_archives VALUES(?1,?2,?3,?4,?5)",
            params![
                ordinal,
                root.state_height,
                payload,
                digest.as_bytes(),
                signature.as_slice()
            ],
        )?;
        tx.execute(
            "UPDATE work_archive_head SET ordinal=?1,height=?2,digest=?3 WHERE id=1",
            params![ordinal, root.state_height, digest.as_bytes()],
        )?;
        tx.execute(
            "DELETE FROM work_archives WHERE ordinal<=?1",
            [ordinal.saturating_sub(MAX_ARCHIVES)],
        )?;
        tx.execute(
            "INSERT INTO work_retirement_permit VALUES(?1)",
            [request.intent.as_slice()],
        )?;
        for id in ids {
            tx.execute("INSERT INTO work_retirement_ids VALUES(?1)", [&id])?;
            for table in ["signed_starts", "signed_results"] {
                tx.execute(&format!("DELETE FROM {table} WHERE work_id=?1"), [&id])?;
            }
        }
        for table in intent_tables {
            tx.execute(
                &format!("DELETE FROM {table} WHERE intent=?1"),
                [request.intent.as_slice()],
            )?;
        }
        tx.execute("DELETE FROM retained_header_hashes WHERE hash NOT IN (SELECT header_hash FROM start_preparations UNION SELECT header_hash FROM work_starts UNION SELECT header_hash FROM runtime_admissions)",[])?;
        tx.execute("DELETE FROM work_retirement_ids", [])?;
        tx.execute("DELETE FROM work_retirement_permit", [])?;
        tx.commit()?;
        Ok(true)
    }
}
