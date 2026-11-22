//! Explicit new trust plus backwards hash ancestry. Quarantined progress never
//! grants execution and never fabricates historical verification times.
use super::*;
use serde_json::{json, Value};
const STATE_DOMAIN: &[u8] = b"dainet/local-trust-recovery-progress/v1\0";
const AUDIT_DOMAIN: &[u8] = b"dainet/local-trust-recovery-audit/v1\0";
const MAX_STATE: usize = 1_100_000;

pub struct RecoveryJournal {
    journal: DurableVerifier,
    policy: TrustPolicy,
}
pub struct RecoveryProgress {
    pub id: [u8; 32],
    pub origin: Checkpoint,
    pub target: Checkpoint,
    pub cursor_height: u64,
    pub verified_headers: u64,
    pub complete: bool,
    pub required_ancestor: Option<Checkpoint>,
}
pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE recovery_state(id INTEGER PRIMARY KEY CHECK(id=1),payload BLOB NOT NULL CHECK(length(payload)<=1100000),signature BLOB NOT NULL CHECK(length(signature)=64));
        CREATE TABLE recovery_audit_head(id INTEGER PRIMARY KEY CHECK(id=1),ordinal INTEGER NOT NULL,height INTEGER NOT NULL,digest BLOB NOT NULL CHECK(length(digest)=32));
        INSERT INTO recovery_audit_head VALUES(1,0,0,zeroblob(32));
        CREATE TRIGGER recovery_head_no_delete BEFORE DELETE ON recovery_audit_head BEGIN SELECT RAISE(ABORT,'recovery audit'); END;
        CREATE TRIGGER recovery_head_no_rollback BEFORE UPDATE ON recovery_audit_head WHEN NEW.ordinal!=OLD.ordinal+1 OR NEW.height<=OLD.height BEGIN SELECT RAISE(ABORT,'recovery audit rollback'); END;
        CREATE TABLE recovery_audit(ordinal INTEGER PRIMARY KEY,payload BLOB NOT NULL CHECK(length(payload)<=16384),signature BLOB NOT NULL CHECK(length(signature)=64),digest BLOB NOT NULL CHECK(length(digest)=32));
        CREATE TRIGGER recovery_audit_no_update BEFORE UPDATE ON recovery_audit BEGIN SELECT RAISE(ABORT,'immutable recovery audit'); END;
        CREATE TRIGGER recovery_audit_no_delete BEFORE DELETE ON recovery_audit WHEN OLD.ordinal>(SELECT ordinal-32 FROM recovery_audit_head WHERE id=1) BEGIN SELECT RAISE(ABORT,'retained recovery audit'); END;")?;
    Ok(())
}
fn check_signature(key: &Identity, domain: &[u8], payload: &[u8], signature: &[u8]) -> Result<()> {
    ed25519_dalek::VerifyingKey::from_bytes(&key.public_key())?.verify_strict(
        &[domain, payload].concat(),
        &ed25519_dalek::Signature::from_slice(signature)?,
    )?;
    Ok(())
}
pub(super) fn verify_audit(
    db: &Connection,
    key: Option<&Identity>,
    pin: &[u8],
    maximum: u64,
) -> Result<()> {
    let (head, height, digest): (u64, u64, Vec<u8>) = db.query_row(
        "SELECT ordinal,height,digest FROM recovery_audit_head WHERE id=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let count: u64 = db.query_row("SELECT count(*) FROM recovery_audit", [], |r| r.get(0))?;
    ensure!(
        count == head.min(32) && height <= maximum,
        "recovery audit interval/height"
    );
    if head == 0 {
        ensure!(
            height == 0 && digest == vec![0; 32],
            "recovery audit origin"
        );
        return Ok(());
    }
    let key = key.context("recovery audit requires configured identity")?;
    let mut query =
        db.prepare("SELECT ordinal,payload,signature,digest FROM recovery_audit ORDER BY ordinal")?;
    let mut rows = query.query([])?;
    let mut ordinal = head - count;
    let mut last = 0;
    let mut previous: Option<Vec<u8>> = None;
    while let Some(row) = rows.next()? {
        ordinal += 1;
        let payload: Vec<u8> = row.get(1)?;
        let signed: Vec<u8> = row.get(2)?;
        let digest: Vec<u8> = row.get(3)?;
        ensure!(
            ordinal == row.get::<_, u64>(0)?
                && payload.len() <= 16384
                && digest == blake3::hash(&payload).as_bytes(),
            "recovery audit record"
        );
        check_signature(key, AUDIT_DOMAIN, &payload, &signed)?;
        let value: Value = serde_json::from_slice(&payload)?;
        ensure!(
            serde_json::to_vec(&value)? == payload
                && value["version"] == 1
                && value["ordinal"] == ordinal
                && value["pin"] == hex::encode(pin),
            "recovery audit scope"
        );
        let at = value["target_height"]
            .as_u64()
            .context("recovery audit height")?;
        ensure!(at > last && at <= height, "recovery audit height sequence");
        if let Some(previous) = previous {
            ensure!(
                value["previous"] == hex::encode(previous),
                "recovery audit chain"
            );
        } else if ordinal == 1 {
            ensure!(
                value["previous"] == hex::encode([0; 32]),
                "recovery audit origin"
            );
        }
        previous = Some(digest);
        last = at;
    }
    ensure!(
        last == height && previous == Some(digest),
        "recovery audit head"
    );
    Ok(())
}
fn block(value: &Value, name: &str) -> Result<crate::ConsensusLightBlock> {
    decode_light_block_json(&hex::decode(
        value[name].as_str().context("recovery block missing")?,
    )?)
}
pub(super) fn authenticates_ancestor(
    db: &Connection,
    key: &Identity,
    pin: &[u8],
    head: u64,
    height: u64,
    hash: &[u8; 32],
) -> Result<bool> {
    verify_audit(db, Some(key), pin, head)?;
    let mut query =
        db.prepare("SELECT payload FROM recovery_audit ORDER BY ordinal DESC LIMIT 32")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let value: Value = serde_json::from_slice(&row.get::<_, Vec<u8>>(0)?)?;
        if value["ancestor"]["seen"] == true
            && value["ancestor"]["height"] == height
            && value["ancestor"]["hash"] == hex::encode(hash)
        {
            return Ok(true);
        }
    }
    Ok(false)
}
fn checkpoint(block: &crate::ConsensusLightBlock) -> Checkpoint {
    Checkpoint {
        chain_id: block.signed_header.header.chain_id.clone(),
        height: block.height().value(),
        block_hash: block.signed_header.header.hash(),
    }
}
fn same(a: &Checkpoint, b: &Checkpoint) -> bool {
    a.chain_id == b.chain_id && a.height == b.height && a.block_hash == b.block_hash
}
fn full_commit(block: &crate::ConsensusLightBlock) -> Result<()> {
    crate::validate_shape(block)?;
    let verifier = crate::ProdVerifier::default();
    crate::success(verifier.verify_validator_sets(&block.as_untrusted_state()))?;
    crate::success(verifier.verify_commit(&block.as_untrusted_state()))
}
fn status(value: &Value, origin: Checkpoint) -> Result<RecoveryProgress> {
    let target = checkpoint(&block(value, "target")?);
    let cursor = block(value, "cursor")?;
    Ok(RecoveryProgress {
        id: hex::decode(value["id"].as_str().context("recovery id")?)?
            .as_slice()
            .try_into()?,
        complete: cursor.height().value()
            == value["endpoint"].as_u64().context("recovery endpoint")?
            && (value["ancestor"].is_null() || value["ancestor"]["seen"] == true),
        required_ancestor: if value["ancestor"].is_null() {
            None
        } else {
            Some(Checkpoint {
                chain_id: origin.chain_id.clone(),
                height: value["ancestor"]["height"]
                    .as_u64()
                    .context("recovery ancestor height")?,
                block_hash: crate::Hash::Sha256(
                    hex::decode(
                        value["ancestor"]["hash"]
                            .as_str()
                            .context("recovery ancestor hash")?,
                    )?
                    .as_slice()
                    .try_into()?,
                ),
            })
        },
        origin,
        target,
        cursor_height: cursor.height().value(),
        verified_headers: value["headers"].as_u64().context("recovery header count")?,
    })
}
impl RecoveryJournal {
    /// Existing expired journals only. This type exposes no work authorization.
    pub fn open(
        path: &Path,
        pin: &Checkpoint,
        policy: TrustPolicy,
        now: Time,
        key: Arc<Identity>,
    ) -> Result<Self> {
        ensure!(
            fs::symlink_metadata(path)?.is_file(),
            "existing recovery journal required"
        );
        let journal = DurableVerifier::open_inner(path, pin, &[], policy, now, Some(key), true)?;
        Ok(Self { journal, policy })
    }
    pub fn origin(&self) -> Checkpoint {
        self.journal.checkpoint()
    }
    fn identity(&self) -> Result<&Identity> {
        self.journal.signer.as_deref().context("recovery identity")
    }
    fn load(&self, now: Time) -> Result<Option<Value>> {
        guard(&self.journal.db, &self.journal.verifier, self.journal.bytes)?;
        check_work_time(&self.journal.db, now)?;
        let row: Option<(Vec<u8>, Vec<u8>)> = self
            .journal
            .db
            .query_row(
                "SELECT payload,signature FROM recovery_state WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((payload, signed)) = row else {
            return Ok(None);
        };
        ensure!(payload.len() <= MAX_STATE, "recovery progress size");
        check_signature(self.identity()?, STATE_DOMAIN, &payload, &signed)?;
        let value: Value = serde_json::from_slice(&payload)?;
        let origin = self.origin();
        ensure!(
            serde_json::to_vec(&value)? == payload
                && value["version"] == 1
                && value["pin"] == hex::encode(&self.journal.pin_metadata)
                && value["origin_height"] == origin.height
                && value["origin_hash"] == origin.block_hash.to_string()
                && value["origin_bytes"] == self.journal.bytes,
            "recovery progress scope/stale journal"
        );
        let at: Time = value["last_at"]
            .as_str()
            .context("recovery time")?
            .parse()?;
        ensure!(now >= at, "recovery clock moved backwards");
        let progress = status(&value, origin)?;
        ensure!(
            progress.cursor_height >= value["endpoint"].as_u64().context("recovery endpoint")?
                && progress.cursor_height <= progress.target.height
                && progress.verified_headers == progress.target.height - progress.cursor_height + 1,
            "recovery progress interval"
        );
        Ok(Some(value))
    }
    pub fn progress(&self, now: Time) -> Result<Option<RecoveryProgress>> {
        self.load(now)?
            .map(|value| status(&value, self.origin()))
            .transpose()
    }
    fn store(&mut self, value: &Value, now: Time, expected: Option<&Value>) -> Result<()> {
        let payload = serde_json::to_vec(value)?;
        ensure!(payload.len() <= MAX_STATE, "recovery progress bound");
        let signed = self.identity()?.sign(&[STATE_DOMAIN, &payload].concat());
        let tx = self
            .journal
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.journal.verifier, self.journal.bytes)?;
        observe_work_time(&tx, now)?;
        let old: Option<Vec<u8>> = tx
            .query_row("SELECT payload FROM recovery_state WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()?;
        ensure!(
            old == expected.map(serde_json::to_vec).transpose()?,
            "recovery progress changed; reopen"
        );
        tx.execute("INSERT INTO recovery_state VALUES(1,?1,?2) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload,signature=excluded.signature",params![payload,signed.as_slice()])?;
        tx.commit()?;
        Ok(())
    }
    /// Caller must obtain explicit owner approval of this independently
    /// authenticated target. Peer transport or matching witnesses is not approval.
    pub fn approve(
        &mut self,
        expected_origin: &Checkpoint,
        target: &Checkpoint,
        primary: &[u8],
        witness: &[u8],
        now: Time,
    ) -> Result<RecoveryProgress> {
        ensure!(
            same(expected_origin, &self.origin()),
            "recovery preview is stale"
        );
        ensure!(
            self.load(now)?.is_none(),
            "recovery already pending; explicitly discard before replacement"
        );
        ensure!(
            target.chain_id == expected_origin.chain_id
                && target.height > expected_origin.height
                && target.height - expected_origin.height <= 10_000_000,
            "recovery target scope/distance"
        );
        let first = decode_light_block_json(primary)?;
        let second = decode_light_block_json(witness)?;
        FinalityVerifier::from_checkpoint(target, first.clone(), self.policy, now)?;
        FinalityVerifier::from_checkpoint(target, second, self.policy, now)?;
        ensure!(
            first.time() > self.journal.verifier.head.time(),
            "recovery target time"
        );
        let id = blake3::derive_key(
            "dainet/explicit-recovery-id/v1",
            &[
                self.journal.pin_metadata.as_slice(),
                expected_origin.block_hash.as_bytes(),
                target.block_hash.as_bytes(),
                now.to_string().as_bytes(),
            ]
            .concat(),
        );
        let value = json!({"version":1,"id":hex::encode(id),"pin":hex::encode(&self.journal.pin_metadata),"origin_height":expected_origin.height,"origin_hash":expected_origin.block_hash.to_string(),"origin_bytes":self.journal.bytes,"endpoint":expected_origin.height,"ancestor":null,
            "target":hex::encode(primary),"cursor":hex::encode(primary),"headers":1,"approved_at":now.to_string(),"last_at":now.to_string(),"bridge_digest":hex::encode(blake3::hash(primary).as_bytes())});
        self.store(&value, now, None)?;
        status(&value, self.origin())
    }
    /// Bind the broker's protected application-wide floor before fetching the
    /// bridge. If it precedes this journal's origin, verify further backwards.
    pub fn require_ancestor(
        &mut self,
        id: &[u8; 32],
        height: u64,
        hash: &[u8; 32],
        now: Time,
    ) -> Result<RecoveryProgress> {
        let previous = self.load(now)?.context("recovery not approved")?;
        let progress = status(&previous, self.origin())?;
        ensure!(
            &progress.id == id
                && height > 0
                && height <= progress.target.height
                && progress.target.height - height <= 10_000_000,
            "recovery ancestor scope"
        );
        if let Some(old) = progress.required_ancestor {
            ensure!(
                old.height == height && old.block_hash.as_bytes() == hash,
                "recovery ancestor changed; discard and restart"
            );
            return status(&previous, self.origin());
        }
        ensure!(
            progress.verified_headers == 1,
            "bind recovery ancestor before fetching history"
        );
        let seen = height == progress.target.height;
        ensure!(
            !seen || progress.target.block_hash.as_bytes() == hash,
            "recovery target differs from execution floor"
        );
        let mut value = previous.clone();
        value["endpoint"] = json!(height.min(progress.origin.height));
        value["ancestor"] = json!({"height":height,"hash":hex::encode(hash),"seen":seen});
        value["last_at"] = json!(now.to_string());
        self.store(&value, now, Some(&previous))?;
        status(&value, self.origin())
    }
    /// Headers are ordered backwards, immediately preceding the saved cursor.
    pub fn append(
        &mut self,
        id: &[u8; 32],
        primary: &[Vec<u8>],
        witness: &[Vec<u8>],
        now: Time,
    ) -> Result<RecoveryProgress> {
        ensure!(
            !primary.is_empty() && primary.len() <= 8 && primary.len() == witness.len(),
            "recovery batch bound"
        );
        let previous = self.load(now)?.context("recovery not approved")?;
        let mut value = previous.clone();
        let progress = status(&value, self.origin())?;
        ensure!(&progress.id == id, "recovery id changed");
        let target = block(&value, "target")?;
        FinalityVerifier::from_checkpoint(&progress.target, target, self.policy, now)?;
        let mut child = block(&value, "cursor")?;
        for (primary, witness) in primary.iter().zip(witness) {
            let parent = decode_light_block_json(primary)?;
            let other = decode_light_block_json(witness)?;
            full_commit(&parent)?;
            full_commit(&other)?;
            ensure!(
                same(&checkpoint(&parent), &checkpoint(&other)),
                "recovery witnesses disagree"
            );
            ensure!(
                parent.height().value()
                    >= value["endpoint"].as_u64().context("recovery endpoint")?
                    && parent.height().value() + 1 == child.height().value()
                    && parent.signed_header.header.chain_id == progress.origin.chain_id
                    && child.signed_header.header.last_block_id.map(|v| v.hash)
                        == Some(parent.signed_header.header.hash())
                    && parent.time() < child.time()
                    && parent.next_validators.hash() == child.validators.hash(),
                "recovery ancestry/validator link"
            );
            if parent.height().value() == progress.origin.height {
                ensure!(
                    same(&checkpoint(&parent), &progress.origin),
                    "recovery does not join original history"
                );
            }
            if let Some(required) = &progress.required_ancestor {
                if parent.height().value() == required.height {
                    ensure!(
                        parent.signed_header.header.hash() == required.block_hash,
                        "recovery execution ancestor mismatch"
                    );
                    value["ancestor"]["seen"] = json!(true);
                }
            }
            let digest = hex::decode(value["bridge_digest"].as_str().context("recovery digest")?)?;
            value["bridge_digest"] = json!(hex::encode(blake3::derive_key(
                "dainet/recovery-bridge/v1",
                &[
                    digest.as_slice(),
                    parent.signed_header.header.hash().as_bytes()
                ]
                .concat()
            )));
            value["headers"] = json!(value["headers"].as_u64().context("recovery count")? + 1);
            value["cursor"] = json!(hex::encode(primary));
            child = parent;
        }
        value["last_at"] = json!(now.to_string());
        self.store(&value, now, Some(&previous))?;
        status(&value, self.origin())
    }
    /// Discard quarantined progress only; original trust/work/history is intact.
    pub fn discard(&mut self, id: &[u8; 32], now: Time) -> Result<()> {
        let previous = self.load(now)?.context("recovery not pending")?;
        ensure!(
            &status(&previous, self.origin())?.id == id,
            "recovery id changed"
        );
        let tx = self
            .journal
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.journal.verifier, self.journal.bytes)?;
        observe_work_time(&tx, now)?;
        ensure!(
            tx.execute(
                "DELETE FROM recovery_state WHERE id=1 AND payload=?1",
                [serde_json::to_vec(&previous)?]
            )? == 1,
            "recovery changed"
        );
        tx.commit()?;
        Ok(())
    }
    pub fn finish(mut self, id: &[u8; 32], now: Time) -> Result<Checkpoint> {
        let value = self.load(now)?.context("recovery not pending")?;
        let progress = status(&value, self.origin())?;
        ensure!(
            &progress.id == id && progress.complete,
            "recovery bridge incomplete or changed"
        );
        let target = block(&value, "target")?;
        let verified =
            FinalityVerifier::from_checkpoint(&progress.target, target, self.policy, now)?;
        let header = hex::decode(value["target"].as_str().context("recovery target")?)?;
        let bytes = self
            .journal
            .bytes
            .checked_add(header.len() as u64)
            .context("recovery byte counter")?;
        let key = self
            .journal
            .signer
            .as_ref()
            .context("recovery identity")?
            .clone();
        let tx = self
            .journal
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.journal.verifier, self.journal.bytes)?;
        observe_work_time(&tx, now)?;
        let stored: Vec<u8> =
            tx.query_row("SELECT payload FROM recovery_state WHERE id=1", [], |r| {
                r.get(0)
            })?;
        ensure!(
            stored == serde_json::to_vec(&value)?,
            "recovery progress changed"
        );
        verify_audit(
            &tx,
            Some(&key),
            &self.journal.pin_metadata,
            progress.origin.height,
        )?;
        let (ordinal, previous): (u64, Vec<u8>) = tx.query_row(
            "SELECT ordinal,digest FROM recovery_audit_head WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let ordinal = ordinal
            .checked_add(1)
            .filter(|n| *n <= i64::MAX as u64)
            .context("recovery audit exhausted")?;
        let audit = serde_json::to_vec(
            &json!({"version":1,"ordinal":ordinal,"pin":hex::encode(&self.journal.pin_metadata),"id":hex::encode(id),"origin_height":progress.origin.height,"origin_hash":progress.origin.block_hash.to_string(),"target_height":progress.target.height,"target_hash":progress.target.block_hash.to_string(),"approved_at":value["approved_at"],"completed_at":now.to_string(),"bridge_digest":value["bridge_digest"],"headers":progress.verified_headers,"ancestor":value["ancestor"],"previous":hex::encode(previous)}),
        )?;
        let signed = key.sign(&[AUDIT_DOMAIN, &audit].concat());
        let digest = blake3::hash(&audit);
        tx.execute(
            "INSERT INTO recovery_audit VALUES(?1,?2,?3,?4)",
            params![ordinal, audit, signed.as_slice(), digest.as_bytes()],
        )?;
        tx.execute(
            "UPDATE recovery_audit_head SET ordinal=?1,height=?2,digest=?3 WHERE id=1",
            params![ordinal, progress.target.height, digest.as_bytes()],
        )?;
        tx.execute(
            "DELETE FROM recovery_audit WHERE ordinal<=?1",
            [ordinal.saturating_sub(32)],
        )?;
        tx.execute(
            "INSERT INTO headers VALUES(?1,?2,?3,?4,?5)",
            params![
                progress.target.height,
                header,
                now.to_string(),
                progress.target.block_hash.as_bytes(),
                bytes
            ],
        )?;
        let seal = serde_json::to_vec(
            &json!({"version":1,"pin":hex::encode(&self.journal.pin_metadata),"header":hex::encode(&header),"verified_at":now.to_string(),"total_bytes":bytes}),
        )?;
        let signature = key.sign(&[SEAL_DOMAIN, &seal].concat());
        tx.execute(
            "INSERT INTO restart_seals VALUES(?1,?2,?3)",
            params![progress.target.height, seal, signature.as_slice()],
        )?;
        header_retention::compact(&tx, progress.target.height, bytes)?;
        tx.execute("DELETE FROM recovery_state WHERE id=1", [])?;
        tx.commit()?;
        Ok(verified.checkpoint())
    }
}
