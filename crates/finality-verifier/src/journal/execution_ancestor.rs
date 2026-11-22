//! Preserve one authenticated common ancestor across raw-header pruning.
use super::*;
const DOMAIN: &[u8] = b"dainet/local-execution-ancestor/v1\0";
type AncestorRecord = (u64, Vec<u8>, Vec<u8>, Vec<u8>);

pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE execution_ancestor(id INTEGER PRIMARY KEY CHECK(id=1), height INTEGER NOT NULL CHECK(height>0), hash BLOB NOT NULL CHECK(length(hash)=32), payload BLOB NOT NULL CHECK(length(payload)<=8192), signature BLOB NOT NULL CHECK(length(signature)=64));
        CREATE TRIGGER execution_ancestor_no_delete BEFORE DELETE ON execution_ancestor BEGIN SELECT RAISE(ABORT,'execution ancestor'); END;
        CREATE TRIGGER execution_ancestor_monotonic BEFORE UPDATE ON execution_ancestor WHEN NEW.height<OLD.height OR (NEW.height=OLD.height AND NEW.hash!=OLD.hash) BEGIN SELECT RAISE(ABORT,'execution ancestor rollback/conflict'); END;")?;
    Ok(())
}

pub(super) fn verify(
    db: &Connection,
    signer: Option<&Identity>,
    pin: &[u8],
    head: u64,
) -> Result<Option<(u64, Vec<u8>)>> {
    let record: Option<AncestorRecord> = db
        .query_row(
            "SELECT height,hash,payload,signature FROM execution_ancestor WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((height, hash, payload, signature)) = record else {
        return Ok(None);
    };
    ensure!(
        height <= head && payload.len() <= 8192,
        "execution ancestor height/size"
    );
    let signer = signer.context("execution ancestor requires configured local identity")?;
    ed25519_dalek::VerifyingKey::from_bytes(&signer.public_key())?.verify_strict(
        &[DOMAIN, &payload].concat(),
        &ed25519_dalek::Signature::from_slice(&signature)?,
    )?;
    let expected = serde_json::to_vec(
        &serde_json::json!({"version":1,"pin":hex::encode(pin),"height":height,"hash":hex::encode(&hash)}),
    )?;
    ensure!(payload == expected, "execution ancestor scope");
    Ok(Some((height, hash)))
}

impl DurableVerifier {
    /// The requested anchor must already belong to this verified history. A new
    /// independent pin above it does not prove ancestry and fails closed.
    pub fn pin_execution_ancestor(
        &mut self,
        height: u64,
        hash: &[u8; 32],
        now: Time,
    ) -> Result<()> {
        fresh(&self.verifier, now)?;
        let signer = self
            .signer
            .as_ref()
            .context("execution ancestor requires configured local identity")?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        guard(&tx, &self.verifier, self.bytes)?;
        observe_work_time(&tx, now)?;
        ensure!(
            height > 0 && height <= self.verifier.checkpoint().height,
            "execution ancestor beyond head"
        );
        let previous = verify(
            &tx,
            Some(signer),
            &self.pin_metadata,
            self.verifier.checkpoint().height,
        )?;
        if previous
            .as_ref()
            .is_some_and(|(h, value)| *h == height && value == hash)
        {
            tx.commit()?;
            return Ok(());
        }
        let authenticated = match super::header_retention::known_hash(&tx, height)? {
            Some(known) => known == hash,
            None => super::recovery::authenticates_ancestor(
                &tx,
                signer,
                &self.pin_metadata,
                self.verifier.checkpoint().height,
                height,
                hash,
            )?,
        };
        ensure!(
            authenticated,
            "execution ancestor differs from verified history"
        );
        if previous.is_none_or(|(h, _)| height >= h) {
            let payload = serde_json::to_vec(
                &serde_json::json!({"version":1,"pin":hex::encode(&self.pin_metadata),"height":height,"hash":hex::encode(hash)}),
            )?;
            let signature = signer.sign(&[DOMAIN, &payload].concat());
            tx.execute("INSERT INTO execution_ancestor VALUES(1,?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET height=excluded.height,hash=excluded.hash,payload=excluded.payload,signature=excluded.signature",params![height,hash,payload,signature.as_slice()])?;
        }
        tx.commit()?;
        Ok(())
    }
}
