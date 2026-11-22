//! Local durable client trust. The caller supplies an independently authenticated
//! initial checkpoint and witness inputs; endpoint independence is not inferred.
use crate::{
    decode_light_block_json,
    reference::{ReferenceProofs, ReferenceQuery},
    reference_start::GovernedAdmittedWork,
    Checkpoint, FinalityVerifier, TrustPolicy, VerifiedStateRoot, MAX_LIGHT_BLOCK_BYTES,
};
use anyhow::{bail, ensure, Context, Result};
use dainet_identity::Identity;
use dainet_public_application::{reference::proof, Transaction as ApplicationTransaction};
use dainet_settlement::reference_funding::{
    control_signing_bytes, operation, Control, Operation, SignedControl,
};
use prost::Message;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use std::{
    fs,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    sync::Arc,
    time::Duration,
};
use tendermint::Time;

const APP_ID: u32 = 0x44414656;
const MAX_HEADERS: u64 = 4096;
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const SEAL_DOMAIN: &[u8] = b"dainet/local-verifier-restart/v1\0";
mod execution_ancestor;
mod recovery;
mod service_custody;
mod service_pipeline;
mod service_transfer;
mod service_validation;
pub use recovery::{RecoveryJournal, RecoveryProgress};
pub use service_custody::{
    AdmittedCustodyProvider, AdmittedCustodyReview, CustodyAdjudicationRequest,
    CustodyAdmissionEvidence,
};
pub use service_transfer::{AdmittedTransfer, TransferAdmissionEvidence, TransferDecisionRequest};
mod header_retention;
pub(crate) mod work_retention;
pub(crate) use header_retention::hash as retained_header_hash;
pub use work_retention::{verify_work_archive, WorkArchiveSummary, WorkCleanup, WorkRetirement};
type LocalWorkStart = (Vec<u8>, Vec<u8>, u64, Vec<u8>);
type SignedResultRecord = (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>);

pub struct DurableVerifier {
    pub(crate) db: Connection,
    pub(crate) verifier: FinalityVerifier,
    count: u64,
    pub(crate) bytes: u64,
    archive_bytes: u64,
    signer: Option<Arc<Identity>>,
    pin_metadata: Vec<u8>,
}

/// Fresh finalized evidence required before publishing a provider result. The
/// payer proof is carried by `reference`; the provider account is proved
/// separately because it owns the result-control sequence.
pub struct GovernedResultProofs<'a> {
    pub reference: ReferenceProofs<'a>,
    pub provider_account: &'a [u8],
}

/// Exact signed combined transaction, persisted before exposure. Re-emitting the
/// same bytes is idempotent; another payload at the same provider sequence fails.
pub struct SignedGovernedResult {
    bytes: Vec<u8>,
    sequence: u64,
    result: [u8; 32],
}
impl SignedGovernedResult {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
    pub fn result(&self) -> &[u8; 32] {
        &self.result
    }
}

/// Canonical original trust metadata, supplied independently for archive checks.
pub fn checkpoint_metadata(pin: &Checkpoint, policy: TrustPolicy) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(&serde_json::json!({
        "chain":pin.chain_id,"height":pin.height,"hash":pin.block_hash,
        "trust_seconds":policy.trusting_period.as_secs(),"trust_nanos":policy.trusting_period.subsec_nanos(),
        "drift_seconds":policy.clock_drift.as_secs(),"drift_nanos":policy.clock_drift.subsec_nanos()
    }))?)
}

impl DurableVerifier {
    /// Existing history is reverified from the original pin at its recorded local
    /// verification times, then current freshness is required. No implicit reset.
    pub fn open(
        path: &Path,
        pin: &Checkpoint,
        initial: &[u8],
        policy: TrustPolicy,
        now: Time,
    ) -> Result<Self> {
        Self::open_inner(path, pin, initial, policy, now, None, false)
    }

    /// Resume only locally sealed, previously verified descendants. The signer
    /// is the configured node identity, never an identity learned from peers.
    pub fn open_with_identity(
        path: &Path,
        pin: &Checkpoint,
        initial: &[u8],
        policy: TrustPolicy,
        now: Time,
        signer: Arc<Identity>,
    ) -> Result<Self> {
        Self::open_inner(path, pin, initial, policy, now, Some(signer), false)
    }

    fn open_inner(
        path: &Path,
        pin: &Checkpoint,
        initial: &[u8],
        policy: TrustPolicy,
        now: Time,
        signer: Option<Arc<Identity>>,
        recovery_only: bool,
    ) -> Result<Self> {
        ensure!(
            initial.len() <= MAX_LIGHT_BLOCK_BYTES,
            "checkpoint input too large"
        );
        let metadata = checkpoint_metadata(pin, policy)?;
        let parent = fs::symlink_metadata(path.parent().context("trust parent missing")?)?;
        ensure!(
            parent.is_dir()
                && parent.uid() == rustix::process::getuid().as_raw()
                && parent.mode() & 0o077 == 0,
            "trust parent must be private owner directory"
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
        let file = fs::symlink_metadata(path)?;
        ensure!(
            file.is_file() && file.uid() == parent.uid() && file.mode() & 0o777 == 0o600,
            "trust database must be owner-only regular file"
        );
        let mut db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(Duration::from_secs(3))?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: u32 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let app: u32 = tx.pragma_query_value(None, "application_id", |r| r.get(0))?;
        if app == 0 && version == 0 {
            let tables: u64 = tx.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'",
                [],
                |r| r.get(0),
            )?;
            ensure!(tables == 0, "foreign trust database");
            let first = FinalityVerifier::from_checkpoint(
                pin,
                decode_light_block_json(initial)?,
                policy,
                now,
            )?;
            tx.execute_batch("CREATE TABLE pin(id INTEGER PRIMARY KEY CHECK(id=1), payload BLOB NOT NULL);
                CREATE TABLE headers(height INTEGER PRIMARY KEY, payload BLOB NOT NULL CHECK(length(payload)<=262144), verified_at TEXT NOT NULL, hash BLOB NOT NULL CHECK(length(hash)=32), total_bytes INTEGER NOT NULL);
                CREATE TABLE conflict(id INTEGER PRIMARY KEY CHECK(id=1), primary_header BLOB NOT NULL, witness_header BLOB NOT NULL, observed_at TEXT NOT NULL);
                CREATE TRIGGER headers_no_update BEFORE UPDATE ON headers BEGIN SELECT RAISE(ABORT,'append only'); END;
                CREATE TRIGGER headers_no_delete BEFORE DELETE ON headers BEGIN SELECT RAISE(ABORT,'append only'); END;
                CREATE TRIGGER pin_no_update BEFORE UPDATE ON pin BEGIN SELECT RAISE(ABORT,'immutable pin'); END;
                CREATE TRIGGER pin_no_delete BEFORE DELETE ON pin BEGIN SELECT RAISE(ABORT,'immutable pin'); END;
                CREATE TRIGGER conflict_no_update BEFORE UPDATE ON conflict BEGIN SELECT RAISE(ABORT,'immutable conflict'); END;
                CREATE TRIGGER conflict_no_delete BEFORE DELETE ON conflict BEGIN SELECT RAISE(ABORT,'immutable conflict'); END;")?;
            tx.execute("INSERT INTO pin VALUES(1,?1)", [&metadata])?;
            tx.execute(
                "INSERT INTO headers VALUES(?1,?2,?3,?4,?5)",
                params![
                    pin.height,
                    initial,
                    now.to_string(),
                    first.checkpoint().block_hash.as_bytes(),
                    initial.len() as u64
                ],
            )?;
            tx.pragma_update(None, "application_id", APP_ID)?;
            tx.pragma_update(None, "user_version", 1)?;
        } else {
            ensure!(
                app == APP_ID && (1..=14).contains(&version),
                "foreign or unsupported trust database"
            );
        }
        // Additive v2 migration: retain the original pin, signed history and latch.
        if version < 2 {
            tx.execute_batch("CREATE TABLE work_policy(id INTEGER PRIMARY KEY CHECK(id=1), payload BLOB NOT NULL);
                CREATE TABLE work_starts(work_id BLOB PRIMARY KEY CHECK(length(work_id)=32), intent BLOB NOT NULL CHECK(length(intent)=32), job BLOB NOT NULL CHECK(length(job)=32), height INTEGER NOT NULL, header_hash BLOB NOT NULL CHECK(length(header_hash)=32), admitted_at TEXT NOT NULL);
                CREATE TRIGGER work_policy_no_update BEFORE UPDATE ON work_policy BEGIN SELECT RAISE(ABORT,'immutable work policy'); END;
                CREATE TRIGGER work_policy_no_delete BEFORE DELETE ON work_policy BEGIN SELECT RAISE(ABORT,'immutable work policy'); END;
                CREATE TRIGGER work_starts_no_update BEFORE UPDATE ON work_starts BEGIN SELECT RAISE(ABORT,'work tombstone'); END;
                CREATE TRIGGER work_starts_no_delete BEFORE DELETE ON work_starts BEGIN SELECT RAISE(ABORT,'work tombstone'); END;")?;
            tx.pragma_update(None, "user_version", 2)?;
        }
        if version < 3 {
            tx.execute_batch("CREATE TABLE work_clock(id INTEGER PRIMARY KEY CHECK(id=1), observed_at TEXT NOT NULL);
                CREATE TRIGGER work_clock_no_delete BEFORE DELETE ON work_clock BEGIN SELECT RAISE(ABORT,'clock floor'); END;")?;
            let mut floor = now;
            let mut count = 0;
            {
                let mut statement = tx.prepare("SELECT verified_at FROM headers UNION ALL SELECT admitted_at FROM work_starts LIMIT 8193")?;
                let mut rows = statement.query([])?;
                while let Some(row) = rows.next()? {
                    count += 1;
                    ensure!(count <= 8192, "clock migration history bound");
                    let at: Time = row.get::<_, String>(0)?.parse()?;
                    floor = floor.max(at);
                }
            }
            ensure!(now >= floor, "local clock below prior authorization time");
            tx.execute("INSERT INTO work_clock VALUES(1,?1)", [floor.to_string()])?;
            tx.pragma_update(None, "user_version", 3)?;
        }
        if version < 4 {
            tx.execute_batch("CREATE TABLE start_preparations(work_id BLOB PRIMARY KEY CHECK(length(work_id)=32), intent BLOB NOT NULL CHECK(length(intent)=32), job BLOB NOT NULL CHECK(length(job)=32), request BLOB NOT NULL CHECK(length(request)<=2048), height INTEGER NOT NULL, header_hash BLOB NOT NULL CHECK(length(header_hash)=32), prepared_at TEXT NOT NULL);
                CREATE TRIGGER preparations_no_update BEFORE UPDATE ON start_preparations BEGIN SELECT RAISE(ABORT,'start preparation'); END;
                CREATE TRIGGER preparations_no_delete BEFORE DELETE ON start_preparations BEGIN SELECT RAISE(ABORT,'start preparation'); END;")?;
            tx.pragma_update(None, "user_version", 4)?;
        }
        if version < 5 {
            tx.execute_batch("CREATE TABLE signed_starts(provider BLOB NOT NULL CHECK(length(provider)=32), sequence INTEGER NOT NULL CHECK(sequence>0), work_id BLOB NOT NULL UNIQUE CHECK(length(work_id)=32), payload BLOB NOT NULL CHECK(length(payload)<=4096), PRIMARY KEY(provider,sequence));
                CREATE TRIGGER signed_starts_no_update BEFORE UPDATE ON signed_starts BEGIN SELECT RAISE(ABORT,'signed start'); END;
                CREATE TRIGGER signed_starts_no_delete BEFORE DELETE ON signed_starts BEGIN SELECT RAISE(ABORT,'signed start'); END;")?;
            tx.pragma_update(None, "user_version", 5)?;
        }
        if version < 6 {
            tx.execute_batch("CREATE TABLE signed_results(provider BLOB NOT NULL CHECK(length(provider)=32), sequence INTEGER NOT NULL CHECK(sequence>0), work_id BLOB NOT NULL UNIQUE CHECK(length(work_id)=32), start_nonce BLOB NOT NULL CHECK(length(start_nonce)=32), result BLOB NOT NULL CHECK(length(result)=32), payload BLOB NOT NULL CHECK(length(payload)<=4096), PRIMARY KEY(provider,sequence));
                CREATE TRIGGER signed_results_no_update BEFORE UPDATE ON signed_results BEGIN SELECT RAISE(ABORT,'signed result'); END;
                CREATE TRIGGER signed_results_no_delete BEFORE DELETE ON signed_results BEGIN SELECT RAISE(ABORT,'signed result'); END;")?;
            tx.pragma_update(None, "user_version", 6)?;
        }
        if version < 7 {
            tx.execute_batch("CREATE TABLE signed_funding(payer BLOB NOT NULL CHECK(length(payer)=32), sequence INTEGER NOT NULL CHECK(sequence>0), intent BLOB NOT NULL UNIQUE CHECK(length(intent)=32), payload BLOB NOT NULL CHECK(length(payload)<=16384), PRIMARY KEY(payer,sequence));
                CREATE TRIGGER signed_funding_no_update BEFORE UPDATE ON signed_funding BEGIN SELECT RAISE(ABORT,'signed funding'); END;
                CREATE TRIGGER signed_funding_no_delete BEFORE DELETE ON signed_funding BEGIN SELECT RAISE(ABORT,'signed funding'); END;")?;
            tx.pragma_update(None, "user_version", 7)?;
        }
        if version < 8 {
            tx.execute_batch("CREATE TABLE restart_seals(height INTEGER PRIMARY KEY, payload BLOB NOT NULL CHECK(length(payload)<=1048576), signature BLOB NOT NULL CHECK(length(signature)=64));
                CREATE TRIGGER seals_no_update BEFORE UPDATE ON restart_seals BEGIN SELECT RAISE(ABORT,'immutable seal'); END;
                CREATE TRIGGER seals_no_delete BEFORE DELETE ON restart_seals BEGIN SELECT RAISE(ABORT,'immutable seal'); END;")?;
            tx.pragma_update(None, "user_version", 8)?;
        }
        if version < 9 {
            tx.execute_batch("CREATE TABLE signed_cancellations(payer BLOB NOT NULL CHECK(length(payer)=32), sequence INTEGER NOT NULL CHECK(sequence>0), intent BLOB NOT NULL CHECK(length(intent)=32), payload BLOB NOT NULL CHECK(length(payload)<=4096), PRIMARY KEY(payer,sequence));
                CREATE TRIGGER cancellations_no_update BEFORE UPDATE ON signed_cancellations BEGIN SELECT RAISE(ABORT,'signed cancellation'); END;
                CREATE TRIGGER cancellations_no_delete BEFORE DELETE ON signed_cancellations BEGIN SELECT RAISE(ABORT,'signed cancellation'); END;")?;
            tx.pragma_update(None, "user_version", 9)?;
        }
        if version < 10 {
            tx.execute_batch("CREATE TABLE funding_replacements(payer BLOB NOT NULL CHECK(length(payer)=32), sequence INTEGER NOT NULL CHECK(sequence>0), intent BLOB NOT NULL UNIQUE CHECK(length(intent)=32), payload BLOB NOT NULL CHECK(length(payload)<=16384), PRIMARY KEY(payer,sequence,intent));
                CREATE TABLE retired_funding(intent BLOB PRIMARY KEY CHECK(length(intent)=32), funding BLOB NOT NULL CHECK(length(funding)<=16384), evidence BLOB NOT NULL CHECK(length(evidence)<=131072));
                CREATE VIEW funding_authorizations AS SELECT payer,sequence,intent,payload FROM signed_funding UNION ALL SELECT payer,sequence,intent,payload FROM funding_replacements;
                CREATE TRIGGER replacements_no_update BEFORE UPDATE ON funding_replacements BEGIN SELECT RAISE(ABORT,'signed funding'); END;
                CREATE TRIGGER replacements_no_delete BEFORE DELETE ON funding_replacements BEGIN SELECT RAISE(ABORT,'signed funding'); END;
                CREATE TRIGGER retired_funding_no_update BEFORE UPDATE ON retired_funding BEGIN SELECT RAISE(ABORT,'retired funding evidence'); END;
                CREATE TRIGGER retired_funding_no_delete BEFORE DELETE ON retired_funding BEGIN SELECT RAISE(ABORT,'retired funding evidence'); END;")?;
            tx.pragma_update(None, "user_version", 10)?;
        }
        if version < 11 {
            tx.execute_batch("CREATE TABLE runtime_admissions(intent BLOB NOT NULL CHECK(length(intent)=32), work_id BLOB NOT NULL CHECK(length(work_id)=32), executor BLOB NOT NULL CHECK(length(executor)=32), role INTEGER NOT NULL CHECK(role BETWEEN 1 AND 3), nonce BLOB NOT NULL CHECK(length(nonce)=32), job BLOB NOT NULL CHECK(length(job)=32), height INTEGER NOT NULL, header_hash BLOB NOT NULL CHECK(length(header_hash)=32), admitted_at TEXT NOT NULL, PRIMARY KEY(intent,work_id));
                CREATE TRIGGER runtime_admissions_no_update BEFORE UPDATE ON runtime_admissions BEGIN SELECT RAISE(ABORT,'runtime tombstone'); END;
                CREATE TRIGGER runtime_admissions_no_delete BEFORE DELETE ON runtime_admissions BEGIN SELECT RAISE(ABORT,'runtime tombstone'); END;")?;
            tx.pragma_update(None, "user_version", 11)?;
        }
        if version < 12 {
            header_retention::migrate(&tx, pin.height)?;
            tx.pragma_update(None, "user_version", 12)?;
        }
        if version < 13 {
            work_retention::migrate(&tx)?;
            execution_ancestor::migrate(&tx)?;
            tx.pragma_update(None, "user_version", 13)?;
        }
        if version < 14 {
            recovery::migrate(&tx)?;
            tx.pragma_update(None, "user_version", 14)?;
        }
        let stored: Vec<u8> = tx.query_row(
            "SELECT payload FROM pin WHERE id=1 AND length(payload)<=2048",
            [],
            |r| r.get(0),
        )?;
        ensure!(
            stored == metadata,
            "trust pin or policy mismatch; no automatic reset"
        );
        let conflicts: u64 = tx.query_row("SELECT COUNT(*) FROM conflict", [], |r| r.get(0))?;
        ensure!(
            conflicts == 0,
            "conflicting finality retained; explicit independent recovery required"
        );
        let mut verifier: Option<FinalityVerifier> = None;
        let mut count = 0_u64;
        let mut bytes = 0_u64;
        let mut archive_bytes = 0_u64;
        let mut replay_height = pin.height;
        if version >= 8 || signer.is_some() {
            let seal: Option<(u64, Vec<u8>, Vec<u8>)> = tx.query_row(
                "SELECT height,payload,signature FROM restart_seals ORDER BY height DESC LIMIT 1", [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            ).optional()?;
            if let Some((height, payload, signature)) = seal {
                let identity = signer
                    .as_ref()
                    .context("sealed history requires configured node identity")?;
                ensure!(payload.len() <= 1_048_576, "restart seal size");
                let key = ed25519_dalek::VerifyingKey::from_bytes(&identity.public_key())?;
                key.verify_strict(
                    &[SEAL_DOMAIN, &payload].concat(),
                    &ed25519_dalek::Signature::from_slice(&signature)?,
                )?;
                let seal: serde_json::Value = serde_json::from_slice(&payload)?;
                ensure!(
                    serde_json::to_vec(&seal)? == payload
                        && seal["pin"] == hex::encode(&metadata)
                        && seal["version"] == 1,
                    "restart seal scope"
                );
                let sealed_header = hex::decode(seal["header"].as_str().context("seal header")?)?;
                let block = decode_light_block_json(&sealed_header)?;
                ensure!(
                    block.height().value() == height
                        && height >= pin.height
                        && block.signed_header.header.chain_id == pin.chain_id,
                    "restart seal header scope"
                );
                let at: Time = seal["verified_at"]
                    .as_str()
                    .context("seal verification time")?
                    .parse()?;
                bytes = seal["total_bytes"].as_u64().context("seal byte counter")?;
                let stored: (Vec<u8>, String, Vec<u8>, u64) = tx.query_row(
                    "SELECT payload,verified_at,hash,total_bytes FROM headers WHERE height=?1",
                    [height],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )?;
                ensure!(
                    stored.0 == sealed_header
                        && stored.1 == at.to_string()
                        && stored.2 == block.signed_header.header.hash().as_bytes()
                        && stored.3 == bytes,
                    "sealed history inconsistent"
                );
                archive_bytes = bytes
                    .checked_sub(sealed_header.len() as u64)
                    .context("seal byte counter underflow")?;
                replay_height = height;
                // Replay includes this anchor to check cumulative byte accounting.
                bytes = archive_bytes;
            }
        }
        {
            let mut stmt=tx.prepare("SELECT height,payload,verified_at,hash,total_bytes,length(payload) FROM headers WHERE height>=?1 ORDER BY height LIMIT 4097")?;
            let mut rows = stmt.query([replay_height])?;
            while let Some(row) = rows.next()? {
                count += 1;
                let length: u64 = row.get(5)?;
                bytes = bytes.checked_add(length).context("trust size overflow")?;
                ensure!(
                    count <= MAX_HEADERS
                        && length <= MAX_LIGHT_BLOCK_BYTES as u64
                        && bytes
                            .checked_sub(archive_bytes)
                            .is_some_and(|active| active <= MAX_BYTES),
                    "trust replay budget exhausted"
                );
                let payload: Vec<u8> = row.get(1)?;
                let at: Time = row.get::<_, String>(2)?.parse()?;
                let block = decode_light_block_json(&payload)?;
                if let Some(v) = &mut verifier {
                    v.advance(block, at)?;
                } else {
                    let cp = if replay_height == pin.height {
                        pin.clone()
                    } else {
                        Checkpoint {
                            chain_id: pin.chain_id.clone(),
                            height: replay_height,
                            block_hash: block.signed_header.header.hash(),
                        }
                    };
                    verifier = Some(FinalityVerifier::from_checkpoint(&cp, block, policy, at)?);
                }
                let checkpoint = verifier.as_ref().unwrap().checkpoint();
                ensure!(
                    checkpoint.height == row.get::<_, u64>(0)?
                        && checkpoint.block_hash.as_bytes() == row.get::<_, Vec<u8>>(3)?
                        && bytes == row.get::<_, u64>(4)?,
                    "trust history inconsistent"
                );
            }
        }
        let verifier = verifier.context("trust history missing")?;
        if recovery_only {
            ensure!(
                now >= verifier.last_local_time,
                "recovery clock moved backwards"
            );
            ensure!(
                now >= (verifier.head.time() + policy.trusting_period)?,
                "recovery requires expired trust"
            );
        } else {
            fresh(&verifier, now)?;
        }
        observe_work_time(&tx, now)?;
        // A live legacy journal may already be at the old lifetime bound.
        // Seal its fully replay-verified head before requiring another append.
        // Expired heads have already failed above; migration never resets trust.
        if let Some(identity) = signer
            .as_ref()
            .filter(|_| !recovery_only && (count >= 256 || bytes - archive_bytes >= MAX_BYTES / 2))
        {
            let checkpoint = verifier.checkpoint();
            let (header, at): (Vec<u8>, String) = tx.query_row(
                "SELECT payload,verified_at FROM headers WHERE height=?1",
                [checkpoint.height],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let payload = serde_json::to_vec(
                &serde_json::json!({"version":1,"pin":hex::encode(&metadata),"header":hex::encode(&header),"verified_at":at,"total_bytes":bytes}),
            )?;
            let signature = identity.sign(&[SEAL_DOMAIN, &payload].concat());
            tx.execute(
                "INSERT INTO restart_seals VALUES(?1,?2,?3)",
                params![checkpoint.height, payload, signature.as_slice()],
            )?;
            archive_bytes = bytes - header.len() as u64;
            count = 1;
        }
        if signer.is_some() {
            header_retention::compact(&tx, verifier.checkpoint().height, bytes)?;
        }
        work_retention::verify_archives(
            &tx,
            signer.as_deref(),
            &metadata,
            verifier.checkpoint().height.saturating_sub(1),
        )?;
        execution_ancestor::verify(
            &tx,
            signer.as_deref(),
            &metadata,
            verifier.checkpoint().height,
        )?;
        recovery::verify_audit(
            &tx,
            signer.as_deref(),
            &metadata,
            verifier.checkpoint().height,
        )?;
        tx.commit()?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        Ok(Self {
            db,
            verifier,
            count,
            bytes,
            archive_bytes,
            signer,
            pin_metadata: metadata,
        })
    }
    pub fn checkpoint(&self) -> Checkpoint {
        self.verifier.checkpoint()
    }
    pub fn verify_state_root(
        &self,
        height: u64,
        root: &[u8; 32],
        now: Time,
    ) -> Result<VerifiedStateRoot> {
        fresh(&self.verifier, now)?;
        check_work_time(&self.db, now)?;
        guard(&self.db, &self.verifier, self.bytes)?;
        self.verifier.verify_state_root(height, root)
    }
    /// Return the current consensus-authenticated application root after durable
    /// freshness/conflict checks. Object authorization still requires a proof.
    pub fn verified_head(&self, now: Time) -> Result<VerifiedStateRoot> {
        fresh(&self.verifier, now)?;
        check_work_time(&self.db, now)?;
        guard(&self.db, &self.verifier, self.bytes)?;
        crate::state_root(&self.verifier.head)
    }
    /// Verify both next-header inputs from the same previous trusted state.
    /// Invalid inputs never advance. Valid conflicting commitments persist a
    /// safety latch; neither branch becomes authorization. Transport must bind
    /// each input to its configured independent source outside this local API.
    pub fn advance_with_witness(
        &mut self,
        primary: &[u8],
        witness: &[u8],
        now: Time,
    ) -> Result<VerifiedStateRoot> {
        fresh(&self.verifier, now)?;
        let mut next = self.verifier.clone();
        let verified = next.advance(decode_light_block_json(primary)?, now)?;
        let mut other = self.verifier.clone();
        other.advance(decode_light_block_json(witness)?, now)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        if next.checkpoint().block_hash != other.checkpoint().block_hash {
            tx.execute(
                "INSERT INTO conflict VALUES(1,?1,?2,?3)",
                params![primary, witness, now.to_string()],
            )?;
            tx.commit()?;
            bail!("conflicting finality retained; public authorization halted");
        }
        let bytes = self
            .bytes
            .checked_add(primary.len() as u64)
            .context("trust size overflow")?;
        ensure!(
            self.count < MAX_HEADERS
                && bytes
                    .checked_sub(self.archive_bytes)
                    .is_some_and(|active| active <= MAX_BYTES),
            "trust journal capacity; preserve history"
        );
        let cp = next.checkpoint();
        tx.execute(
            "INSERT INTO headers VALUES(?1,?2,?3,?4,?5)",
            params![
                cp.height,
                primary,
                now.to_string(),
                cp.block_hash.as_bytes(),
                bytes
            ],
        )?;
        let seal = self
            .signer
            .as_ref()
            .filter(|_| self.count >= 255 || bytes - self.archive_bytes >= MAX_BYTES / 2);
        if let Some(identity) = seal {
            let payload = serde_json::to_vec(
                &serde_json::json!({"version":1,"pin":hex::encode(&self.pin_metadata),"header":hex::encode(primary),"verified_at":now.to_string(),"total_bytes":bytes}),
            )?;
            let signature = identity.sign(&[SEAL_DOMAIN, &payload].concat());
            tx.execute(
                "INSERT INTO restart_seals VALUES(?1,?2,?3)",
                params![cp.height, payload, signature.as_slice()],
            )?;
        }
        if self.signer.is_some() {
            header_retention::compact(&tx, cp.height, bytes)?;
        }
        tx.commit()?;
        self.verifier = next;
        self.bytes = bytes;
        self.count += 1;
        if seal.is_some() {
            self.count = 1;
            self.archive_bytes = bytes - primary.len() as u64;
        }
        Ok(verified)
    }

    /// Sign a provider result only after the caller presents fresh finalized
    /// rules-v3 state containing the exact governed start used by the local
    /// one-use admission. This signs a result commitment, not proof of honest
    /// computation; independent funded reviewers still decide payment.
    pub fn sign_governed_reference_result(
        &mut self,
        admission: &GovernedAdmittedWork,
        signer: &Identity,
        result: [u8; 32],
        query: &ReferenceQuery,
        proofs: GovernedResultProofs<'_>,
        now: Time,
    ) -> Result<SignedGovernedResult> {
        ensure!(
            result.iter().any(|value| *value != 0)
                && signer.public_key().as_slice() == admission.policy().provider,
            "invalid governed result or provider identity"
        );
        fresh(&self.verifier, now)?;
        let rules = admission.rules();
        let snapshot = self.reference_snapshot_for_rules(rules, query, proofs.reference, now)?;
        let root = snapshot.finalized();
        let policy = admission.policy();
        let offer = admission.offer();
        let reservation = snapshot.reservation();
        let funding = reservation
            .funding
            .as_ref()
            .context("missing governed result funding")?;
        let assignment = snapshot.assignment();
        ensure!(
            query.application_genesis.as_slice() == policy.application_genesis
                && query.intent == offer.intent
                && query.payer == offer.payer
                && query.policy.as_slice() == policy.policy
                && funding.version == if rules >= 7 { 3 } else { 2 }
                && funding.provider == policy.provider
                && funding.intent == offer.intent
                && funding.job == admission.job().commitment()
                && funding.assignment == assignment.id()?
                && assignment.policy == policy.policy
                && assignment.model == policy.model
                && assignment.runtime == policy.runtime
                && assignment.suite == policy.suite,
            "governed result scope mismatch"
        );
        ensure!(
            reservation.remaining > 0
                && reservation.result.is_empty()
                && reservation.result_conflict.is_empty()
                && reservation.starts.iter().any(|start| {
                    start.work_id == offer.work_id
                        && start.nonce.as_slice() == admission.start_nonce()
                })
                && root.state_height >= admission.state_height(),
            "governed result start/state mismatch"
        );
        let submission_height = root
            .state_height
            .checked_add(1)
            .context("result submission height overflow")?;
        ensure!(
            submission_height < funding.provider_deadline,
            "provider result cannot commit before deadline"
        );
        let provider: [u8; 32] = policy.provider.as_slice().try_into()?;
        let account = proof::verify_account_for_rules(
            proofs.provider_account,
            &query.application_genesis,
            root.state_height,
            &root.root,
            &provider,
            rules,
        )?;
        let sequence = account
            .sequence
            .checked_add(1)
            .context("provider result sequence exhausted")?;
        let command = Control {
            genesis: funding.reservation_genesis.clone(),
            issuer: policy.provider.clone(),
            sequence,
            intent: offer.intent.to_vec(),
            action: 3,
            work_id: offer.work_id.to_vec(),
            nonce: admission.start_nonce().to_vec(),
            result: result.to_vec(),
        };
        let signed = SignedControl {
            signature: signer.sign(&control_signing_bytes(&command)).to_vec(),
            command: Some(command),
        };
        let bytes = ApplicationTransaction {
            kind: 2,
            payload: Operation {
                action: Some(operation::Action::Control(signed)),
            }
            .encode_to_vec(),
        }
        .encode_to_vec();
        ensure!(bytes.len() <= 4096, "signed governed result exceeds bound");

        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        let local_start: Option<LocalWorkStart> = tx
            .query_row(
                "SELECT intent,job,height,header_hash FROM work_starts WHERE work_id=?1",
                [&offer.work_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        ensure!(
            local_start.is_some_and(|(intent, job, height, header_hash)| {
                intent == offer.intent
                    && job == admission.job().commitment()
                    && height == admission.state_height()
                    && header_hash == admission.proof_header_hash().as_bytes()
            }),
            "governed result lacks matching local execution admission"
        );
        crate::reference_cancel::exclusive_sequence(&tx, &policy.provider, sequence, 3)?;
        let old: Option<SignedResultRecord> = tx
            .query_row(
                "SELECT work_id,start_nonce,result,payload FROM signed_results WHERE provider=?1 AND sequence=?2",
                params![&policy.provider, sequence],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        if let Some((work_id, start_nonce, old_result, payload)) = old {
            ensure!(
                work_id == offer.work_id
                    && start_nonce.as_slice() == admission.start_nonce()
                    && old_result == result
                    && payload == bytes,
                "provider sequence already reserved for another result"
            );
        } else {
            let other_work: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM signed_results WHERE work_id=?1)",
                [&offer.work_id],
                |row| row.get(0),
            )?;
            ensure!(
                !other_work,
                "provider work already signed with another result"
            );
            let count: u64 =
                tx.query_row("SELECT COUNT(*) FROM signed_results", [], |row| row.get(0))?;
            ensure!(count < 4096, "signed result history full; preserve records");
            tx.execute(
                "INSERT INTO signed_results VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    &policy.provider,
                    sequence,
                    &offer.work_id,
                    admission.start_nonce().as_slice(),
                    result.as_slice(),
                    &bytes
                ],
            )?;
        }
        tx.commit()?;
        Ok(SignedGovernedResult {
            bytes,
            sequence,
            result,
        })
    }
}
pub(crate) fn fresh(v: &FinalityVerifier, now: Time) -> Result<()> {
    ensure!(now >= v.last_local_time, "local clock moved backwards");
    ensure!(
        now < (v.head.time() + v.policy.trusting_period).context("trust expiry overflow")?,
        "trust checkpoint expired; no automatic reset"
    );
    Ok(())
}
pub(crate) fn guard(db: &Connection, v: &FinalityVerifier, bytes: u64) -> Result<()> {
    let conflicts: u64 = db.query_row("SELECT COUNT(*) FROM conflict", [], |r| r.get(0))?;
    ensure!(
        conflicts == 0,
        "conflicting finality retained; public authorization halted"
    );
    let (height, hash, used): (u64, Vec<u8>, u64) = db.query_row(
        "SELECT height,hash,total_bytes FROM headers ORDER BY height DESC LIMIT 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let cp = v.checkpoint();
    ensure!(
        height == cp.height && hash == cp.block_hash.as_bytes() && used == bytes,
        "trust journal changed; reopen before use"
    );
    Ok(())
}

/// Call under the same immediate transaction as an authorization mutation.
pub(crate) fn observe_work_time(db: &Connection, now: Time) -> Result<()> {
    check_work_time(db, now)?;
    ensure!(
        db.execute(
            "UPDATE work_clock SET observed_at=?1 WHERE id=1",
            [now.to_string()]
        )? == 1,
        "clock floor missing"
    );
    Ok(())
}
pub(crate) fn check_work_time(db: &Connection, now: Time) -> Result<()> {
    let value: String = db.query_row("SELECT observed_at FROM work_clock WHERE id=1", [], |r| {
        r.get(0)
    })?;
    ensure!(value.len() <= 64, "invalid clock floor");
    let floor: Time = value.parse()?;
    ensure!(now >= floor, "local clock below durable observed time");
    Ok(())
}
