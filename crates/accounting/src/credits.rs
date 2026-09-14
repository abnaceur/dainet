//! Controlled provisional credit evidence. No globally final ordering is claimed.
use anyhow::{bail, Context, Result};
use dainet_registry::{Bundle, Policy};
use dainet_scheduler::{self as work, Settlement};
use prost::Message;
use rusqlite::{params, Connection, OpenFlags};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    os::unix::fs::PermissionsExt,
    path::Path,
};
pub const LIMIT: usize = 4096;
#[derive(Clone, PartialEq, Message)]
pub struct Object {
    #[prost(message, optional, tag = "3")]
    pub custody: Option<super::custody::Evidence>,
    #[prost(message, optional, tag = "1")]
    pub work: Option<Settlement>,
    #[prost(message, optional, tag = "2")]
    pub grant: Option<Grant>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Grant {
    #[prost(bytes = "vec", tag = "1")]
    pub manifest: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub certificate: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub recipient: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Page {
    #[prost(uint32, tag = "2")]
    pub version: u32,
    #[prost(bytes = "vec", repeated, tag = "1")]
    pub objects: Vec<Vec<u8>>,
}
#[derive(Clone, Serialize)]
pub struct Evidence {
    pub id: String,
    pub business: String,
    pub kind: String,
    pub sender: String,
    pub recipient: String,
    pub units: i64,
    pub at: u64,
}
#[derive(Serialize)]
pub struct Balance {
    pub network_policy: String,
    pub pricing_version: u32,
    pub status: String,
    pub provisional: bool,
    pub account: String,
    pub net: i64,
    pub reserved: i64,
    pub available: i64,
    pub disputed_jobs: usize,
    pub deficit_accounts: usize,
    pub objects: usize,
    pub digest: String,
}
/// Local inspection only. Totals use the entire bounded journal, not the recent
/// display window. This type does not authorize public spending or mint credit.
#[derive(Serialize)]
pub struct AccountReport {
    pub balance: Balance,
    pub received: i64,
    pub spent: i64,
    pub private_grants_received: i64,
    pub service_received: i64,
    pub evidence_count: usize,
    pub recent: Vec<ReceiptView>,
}
#[derive(Serialize)]
pub struct ReceiptView {
    pub evidence: Evidence,
    /// Included in the provisional projection, disputed, or an older cumulative
    /// custody statement. Included is not a claim of public finality.
    pub projection: &'static str,
}
pub fn node(bytes: &[u8]) -> String {
    format!("ed25519:{}", hex::encode(bytes))
}
fn verify(bytes: &[u8], policy: &Policy) -> Result<Evidence> {
    if bytes.len() > 24576 {
        bail!("accounting object bound");
    }
    let object: Object = work::decode(bytes)?;
    match (object.work, object.grant, object.custody) {
        (Some(value), None, None) => {
            let r = work::settlement(&value)?;
            if r.pricing_version != 2 || r.policy != policy.id()? {
                bail!("receipt is not spendable in this policy");
            }
            let at = work::archived(&value.receipt, 6)?.body().issued_at;
            if at > work::now()?.saturating_add(120) {
                bail!("future accounting evidence");
            }
            Ok(Evidence {
                id: format!("work:{}", hex::encode(work::hash(&r.encode_to_vec()))),
                business: r.job,
                kind: r.work,
                sender: node(&r.requester),
                recipient: node(&r.provider),
                units: r.price as i64,
                at,
            })
        }
        (None, Some(g), None) => {
            let model = dainet_store::manifest::verify(&g.manifest)?;
            dainet_registry::admitted_certificate(policy, &model, &g.certificate, work::now()?)?;
            let bundle: Bundle = work::decode(&g.certificate)?;
            let mut latest = None;
            for bytes in &bundle.records {
                let b = dainet_registry::verify(bytes, policy, work::now()?)?;
                if b.issuer == g.recipient
                    && latest
                        .as_ref()
                        .is_none_or(|old: &dainet_registry::Body| b.sequence > old.sequence)
                {
                    latest = Some(b);
                }
            }
            let vote = latest.context("recipient did not validate")?;
            if vote.kind != 2 {
                bail!("recipient approval required");
            }
            let root = model.id()?;
            let recipient = node(&g.recipient);
            Ok(Evidence {
                id: format!(
                    "validation:{}",
                    hex::encode(work::hash(format!("{root}{recipient}").as_bytes()))
                ),
                business: root,
                kind: "validation".into(),
                sender: String::new(),
                recipient,
                units: 8,
                at: vote.issued_at,
            })
        }
        (None, None, Some(c)) => super::custody::verify(&c, policy),
        _ => bail!("one accounting evidence kind required"),
    }
}
struct Claim {
    issuer: Vec<u8>,
    domain: &'static str,
    scope: String,
    kind: u32,
    sequence: u64,
    nonce: Vec<u8>,
    signed: String,
}
fn claims(bytes: &[u8], policy: &Policy) -> Result<Vec<Claim>> {
    let object: Object = work::decode(bytes)?;
    let mut claims = vec![];
    if let Some(value) = object.work {
        for (kind, bytes) in [(6, value.receipt), (7, value.ack)] {
            let value = work::archived(&bytes, kind)?;
            let b = value.body();
            if b.issued_at > work::now()?.saturating_add(120) {
                bail!("future work evidence");
            }
            claims.push(Claim {
                issuer: b.issuer.clone(),
                domain: "work",
                scope: String::new(),
                kind,
                sequence: b.sequence,
                nonce: b.nonce.clone(),
                signed: hex::encode(work::hash(&bytes)),
            });
        }
    }
    if let Some(grant) = object.grant {
        let bundle: Bundle = work::decode(&grant.certificate)?;
        for bytes in bundle.records {
            let b = dainet_registry::verify(&bytes, policy, work::now()?)?;
            claims.push(Claim {
                issuer: b.issuer,
                domain: "registry",
                scope: b.root,
                kind: 0,
                sequence: b.sequence,
                nonce: b.nonce,
                signed: hex::encode(work::hash(&bytes)),
            });
        }
    }
    if let Some(evidence) = object.custody {
        let c: super::custody::Challenge =
            work::decode(&work::archived(&evidence.challenge, 10)?.body().payload)?;
        for (kind, bytes) in [
            (9, c.lease),
            (10, evidence.challenge),
            (11, evidence.answer),
            (12, evidence.acknowledgment),
        ] {
            let signed = work::archived(&bytes, kind)?;
            let b = signed.body();
            claims.push(Claim {
                issuer: b.issuer.clone(),
                domain: "work",
                scope: String::new(),
                kind,
                sequence: b.sequence,
                nonce: b.nonce.clone(),
                signed: hex::encode(work::hash(&bytes)),
            });
        }
    }
    Ok(claims)
}
pub fn validation_objects(
    manifest: &[u8],
    certificate: &[u8],
    policy: &Policy,
) -> Result<Vec<Vec<u8>>> {
    let model = dainet_store::manifest::verify(manifest)?;
    dainet_registry::admitted_certificate(policy, &model, certificate, work::now()?)?;
    let bundle: Bundle = work::decode(certificate)?;
    let mut recipients = BTreeSet::new();
    for bytes in &bundle.records {
        let b = dainet_registry::verify(bytes, policy, work::now()?)?;
        if b.kind == 2 {
            recipients.insert(b.issuer);
        }
    }
    Ok(recipients
        .into_iter()
        .filter_map(|recipient| {
            let bytes = Object {
                custody: None,
                work: None,
                grant: Some(Grant {
                    manifest: manifest.to_vec(),
                    certificate: certificate.to_vec(),
                    recipient,
                }),
            }
            .encode_to_vec();
            verify(&bytes, policy).ok().map(|_| bytes)
        })
        .collect())
}
pub struct Ledger {
    db: Connection,
    policy: Policy,
}
impl Ledger {
    pub fn open(path: &Path, policy: Policy) -> Result<Self> {
        policy.validate()?;
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        if path != Path::new(":memory:") {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        db.busy_timeout(std::time::Duration::from_secs(3))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        let schema: u32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if schema > 1 {
            bail!("credit schema newer than daemon");
        }
        db.execute_batch("CREATE TABLE IF NOT EXISTS meta(version INTEGER PRIMARY KEY,policy TEXT NOT NULL);CREATE TABLE IF NOT EXISTS objects(id TEXT PRIMARY KEY,business TEXT NOT NULL,kind TEXT NOT NULL,sender TEXT NOT NULL,recipient TEXT NOT NULL,units INTEGER NOT NULL,at INTEGER NOT NULL,bytes BLOB NOT NULL);CREATE TRIGGER IF NOT EXISTS immutable_credit_update BEFORE UPDATE ON objects BEGIN SELECT RAISE(ABORT,'append only');END;CREATE TRIGGER IF NOT EXISTS immutable_credit_delete BEFORE DELETE ON objects BEGIN SELECT RAISE(ABORT,'append only');END;CREATE TABLE IF NOT EXISTS holds(id TEXT PRIMARY KEY,parent TEXT NOT NULL,account TEXT NOT NULL,amount INTEGER NOT NULL);")?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS claims(issuer BLOB NOT NULL,domain TEXT NOT NULL,scope TEXT NOT NULL,kind INTEGER NOT NULL,sequence INTEGER NOT NULL,nonce BLOB NOT NULL,signed TEXT NOT NULL,object TEXT NOT NULL);CREATE INDEX IF NOT EXISTS claim_sequence ON claims(issuer,domain,scope,kind,sequence);CREATE INDEX IF NOT EXISTS claim_nonce ON claims(issuer,domain,nonce);")?;
        db.execute("INSERT OR IGNORE INTO meta VALUES(1,?1)", [policy.id()?])?;
        let (version, id): (u32, String) = db.query_row(
            "SELECT version,policy FROM meta ORDER BY version DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if version != 1 || id != policy.id()? {
            bail!("credit policy migration required");
        }
        db.pragma_update(None, "user_version", 1)?;
        // All in-process work vanished; immutable receipts are refreshed before new spending.
        db.execute("DELETE FROM holds", [])?;
        Ok(Self { db, policy })
    }
    pub fn ingest(&mut self, bytes: &[u8]) -> Result<bool> {
        let e = verify(bytes, &self.policy)?;
        let exists: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM objects WHERE id=?1)",
            [&e.id],
            |r| r.get(0),
        )?;
        if exists {
            return Ok(false);
        }
        let count: i64 = self
            .db
            .query_row("SELECT count(*) FROM objects", [], |r| r.get(0))?;
        if count >= LIMIT as i64 {
            bail!("credit evidence journal full");
        }
        let claims = claims(bytes, &self.policy)?;
        let tx = self.db.transaction()?;
        tx.execute(
            "INSERT INTO objects VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                e.id,
                e.business,
                e.kind,
                e.sender,
                e.recipient,
                e.units,
                e.at,
                bytes
            ],
        )?;
        for c in claims {
            tx.execute(
                "INSERT INTO claims VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![c.issuer, c.domain, c.scope, c.kind, c.sequence, c.nonce, c.signed, e.id],
            )?;
        }
        tx.commit()?;
        Ok(true)
    }
    pub fn evidence(&self) -> Result<Vec<Evidence>> {
        let mut q = self.db.prepare(
            "SELECT id,business,kind,sender,recipient,units,at FROM objects ORDER BY id LIMIT 4096",
        )?;
        let values = q
            .query_map([], |r| {
                Ok(Evidence {
                    id: r.get(0)?,
                    business: r.get(1)?,
                    kind: r.get(2)?,
                    sender: r.get(3)?,
                    recipient: r.get(4)?,
                    units: r.get(5)?,
                    at: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(values)
    }
    fn conflicts(&self, evidence: &[Evidence]) -> Result<BTreeSet<String>> {
        let mut jobs = BTreeMap::<String, usize>::new();
        for e in evidence {
            if e.kind != "validation" && e.kind != "storage-proof" {
                *jobs.entry(e.business.clone()).or_default() += 1;
            }
        }
        let mut disputed: BTreeSet<_> = jobs
            .into_iter()
            .filter(|(_, n)| *n > 1)
            .map(|(id, _)| id)
            .collect();
        let mut q=self.db.prepare("SELECT DISTINCT objects.business FROM objects JOIN claims ON objects.id=claims.object WHERE (claims.issuer,claims.domain,claims.scope,claims.kind,claims.sequence) IN (SELECT issuer,domain,scope,kind,sequence FROM claims GROUP BY issuer,domain,scope,kind,sequence HAVING count(DISTINCT signed)>1) OR (claims.issuer,claims.domain,claims.nonce) IN (SELECT issuer,domain,nonce FROM claims GROUP BY issuer,domain,nonce HAVING count(DISTINCT signed)>1)")?;
        for row in q.query_map([], |r| r.get::<_, String>(0))? {
            disputed.insert(row?);
        }
        Ok(disputed)
    }
    pub fn reputation_evidence(&self) -> Result<Vec<Evidence>> {
        let evidence = self.evidence()?;
        let conflicts = self.conflicts(&evidence)?;
        let mut custody = BTreeMap::new();
        for e in &evidence {
            if e.kind == "storage-proof" {
                let units = custody.entry(e.business.clone()).or_insert(0);
                *units = (*units).max(e.units);
            }
        }
        Ok(evidence
            .into_iter()
            .filter(|e| {
                !conflicts.contains(&e.business)
                    && (e.kind != "storage-proof" || custody.get(&e.business) == Some(&e.units))
            })
            .collect())
    }
    pub fn balance(&self, account: &str) -> Result<Balance> {
        let evidence = self.evidence()?;
        let disputed = self.conflicts(&evidence)?;
        let mut balances = BTreeMap::<String, i64>::new();
        let mut custody = BTreeMap::new();
        for e in &evidence {
            if e.kind == "storage-proof" {
                let units = custody.entry(e.business.clone()).or_insert(0);
                *units = (*units).max(e.units);
            }
        }
        let mut ids = self.policy.id()?;
        ids.push('\n');
        for e in &evidence {
            ids.push_str(&e.id);
            ids.push('\n');
            if disputed.contains(&e.business)
                || (e.kind == "storage-proof" && custody.get(&e.business) != Some(&e.units))
            {
                continue;
            }
            *balances.entry(e.recipient.clone()).or_default() += e.units;
            if !e.sender.is_empty() {
                *balances.entry(e.sender.clone()).or_default() -= e.units;
            }
        }
        let deficits = balances.values().filter(|v| **v < 0).count();
        let net = *balances.get(account).unwrap_or(&0);
        let reserved: i64 = self.db.query_row(
            "SELECT COALESCE(sum(amount),0) FROM holds WHERE account=?1",
            [account],
            |r| r.get(0),
        )?;
        let status = if !disputed.is_empty() {
            "DISPUTED"
        } else if deficits > 0 {
            "MISSING_HISTORY_OR_OVERSPEND"
        } else {
            "PROVISIONAL"
        };
        Ok(Balance {
            network_policy: self.policy.id()?,
            pricing_version: 2,
            status: status.into(),
            provisional: true,
            account: account.into(),
            net,
            reserved,
            available: if status == "PROVISIONAL" {
                (net - reserved).max(0)
            } else {
                0
            },
            disputed_jobs: disputed.len(),
            deficit_accounts: deficits,
            objects: evidence.len(),
            digest: hex::encode(blake3::derive_key(
                "dainet/credit-evidence-set/v1",
                ids.as_bytes(),
            )),
        })
    }
    pub fn account_report(&self, account: &str) -> Result<AccountReport> {
        let key = hex::decode(
            account
                .strip_prefix("ed25519:")
                .context("invalid account")?,
        )?;
        if key.len() != 32 || node(&key) != account {
            bail!("invalid account");
        }
        let evidence = self.evidence()?;
        let conflicts = self.conflicts(&evidence)?;
        let included: BTreeSet<_> = self
            .reputation_evidence()?
            .into_iter()
            .map(|e| e.id)
            .collect();
        let mut report = AccountReport {
            balance: self.balance(account)?,
            received: 0,
            spent: 0,
            private_grants_received: 0,
            service_received: 0,
            evidence_count: 0,
            recent: vec![],
        };
        for e in evidence {
            if e.sender != account && e.recipient != account {
                continue;
            }
            let projection = if conflicts.contains(&e.business) {
                "disputed"
            } else if included.contains(&e.id) {
                "included"
            } else {
                "superseded"
            };
            if projection == "included" {
                if e.recipient == account {
                    report.received = report
                        .received
                        .checked_add(e.units)
                        .context("credit overflow")?;
                    let subtotal = if e.sender.is_empty() {
                        &mut report.private_grants_received
                    } else {
                        &mut report.service_received
                    };
                    *subtotal = subtotal.checked_add(e.units).context("credit overflow")?;
                }
                if e.sender == account {
                    report.spent = report
                        .spent
                        .checked_add(e.units)
                        .context("credit overflow")?;
                }
            }
            report.recent.push(ReceiptView {
                evidence: e,
                projection,
            });
        }
        if report.received.checked_sub(report.spent) != Some(report.balance.net) {
            bail!("credit report projection mismatch");
        }
        report.evidence_count = report.recent.len();
        report.recent.sort_by(|a, b| {
            b.evidence
                .at
                .cmp(&a.evidence.at)
                .then_with(|| a.evidence.id.cmp(&b.evidence.id))
        });
        report.recent.truncate(32);
        Ok(report)
    }
    pub fn reserve(&mut self, account: &str, id: &str, parent: &str, amount: u64) -> Result<()> {
        if !work::valid_id(id) || amount == 0 || amount > 1000000 {
            bail!("invalid credit reservation");
        }
        let balance = self.balance(account)?;
        if balance.status != "PROVISIONAL" {
            bail!("credit history divergent or disputed; reconcile before spending");
        }
        if parent.is_empty() {
            if balance.available < amount as i64 {
                bail!("insufficient provisional credits");
            }
        } else {
            if !work::valid_id(parent) || parent == id {
                bail!("invalid parent budget");
            }
            let available: i64 = self.db.query_row(
                "SELECT amount FROM holds WHERE id=?1 AND account=?2",
                params![parent, account],
                |r| r.get(0),
            )?;
            if available < amount as i64 {
                bail!("parent budget exhausted");
            }
        }
        let tx = self.db.transaction()?;
        if !parent.is_empty() {
            tx.execute(
                "UPDATE holds SET amount=amount-?1 WHERE id=?2",
                params![amount, parent],
            )?;
        }
        tx.execute(
            "INSERT INTO holds VALUES(?1,?2,?3,?4)",
            params![id, parent, account, amount],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn release(&mut self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM holds WHERE id=?1", [id])?;
        Ok(())
    }
    pub fn demand(&self, root: &str, at: u64) -> Result<usize> {
        let mut q = self
            .db
            .prepare("SELECT bytes FROM objects WHERE at>=?1 ORDER BY id LIMIT 4096")?;
        let mut requesters = BTreeSet::new();
        for bytes in q.query_map([at.saturating_sub(300)], |r| r.get::<_, Vec<u8>>(0))? {
            let o: Object = work::decode(&bytes?)?;
            if let Some(w) = o.work {
                let r = work::settlement(&w)?;
                if r.model == root {
                    requesters.insert(r.requester);
                }
            }
        }
        Ok(requesters.len().min(64))
    }
    pub fn page(&self, offset: u64) -> Result<(Page, u64)> {
        if offset > LIMIT as u64 {
            bail!("credit offset bound");
        }
        let total: u64 = self
            .db
            .query_row("SELECT count(*) FROM objects", [], |r| r.get(0))?;
        let mut q = self
            .db
            .prepare("SELECT bytes FROM objects ORDER BY id LIMIT 2 OFFSET ?1")?;
        let objects = q
            .query_map([offset], |r| r.get(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok((
            Page {
                version: 1,
                objects,
            },
            total,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dainet_identity::Identity;
    fn fixture() -> (Identity, Identity, Policy, Vec<Vec<u8>>) {
        use dainet_store::manifest::{hash, merkle, Artifact, Chunk, Manifest};
        let proposer = Identity::generate();
        let a = Identity::generate();
        let b = Identity::generate();
        let policy = Policy {
            network: "credit-unit".into(),
            proposers: vec![proposer.node_id()],
            validators: vec![a.node_id(), b.node_id()],
            quorum: 2,
            allow_validation: true,
        };
        let chunk = Chunk {
            hash: hash("dainet/chunk/v1", b"unit"),
            size: 4,
        };
        let model = Manifest {
            version: 1,
            name: "unit".into(),
            model_version: "1".into(),
            source: "unit".into(),
            author: "unit".into(),
            license: "Apache-2.0".into(),
            architecture: "gpt2".into(),
            task: "text-generation".into(),
            quantization: "float32".into(),
            runtime: "gpt2-reference-v1".into(),
            runtime_version: "1".into(),
            strategies: vec!["whole".into()],
            minimum_ram: 536870912,
            tested_compatibility: "unit evidence only".into(),
            validation_suite: "gpt2-reference-v1".into(),
            chunk_size: 4096,
            artifacts: vec![Artifact {
                path: "model.safetensors".into(),
                hash: hash("dainet/artifact/v1", b"unit"),
                size: 4,
                chunks: vec![chunk.clone()],
            }],
            merkle_root: merkle(&[chunk]).unwrap(),
            total_size: 4,
            weight_format: "safetensors".into(),
            ..Default::default()
        };
        let bytes = model.sign(&proposer).unwrap();
        let model = dainet_store::manifest::verify(&bytes).unwrap();
        let at = work::now().unwrap();
        let records = vec![
            dainet_registry::sign(&proposer, &policy, &model, 1, 1, at, "proposal-v1").unwrap(),
            dainet_registry::sign(&a, &policy, &model, 2, 1, at, "tiny-gpt2-greedy-v1:3,3,3,3")
                .unwrap(),
            dainet_registry::sign(&b, &policy, &model, 2, 1, at, "tiny-gpt2-greedy-v1:3,3,3,3")
                .unwrap(),
        ];
        let grants =
            validation_objects(&bytes, &Bundle { records }.encode_to_vec(), &policy).unwrap();
        (a, b, policy, grants)
    }
    fn transfer(a: &Identity, b: &Identity, policy: &Policy, job: &str, marker: u8) -> Vec<u8> {
        let mut journal = work::Journal::open(Path::new(":memory:")).unwrap();
        transfer_with_journal(&mut journal, a, b, policy, job, marker)
    }
    fn transfer_with_journal(
        journal: &mut work::Journal,
        a: &Identity,
        b: &Identity,
        policy: &Policy,
        job: &str,
        marker: u8,
    ) -> Vec<u8> {
        let r = work::Receipt {
            policy: policy.id().unwrap(),
            job: job.into(),
            model: format!("blake3:{}", "0".repeat(64)),
            requester: a.public_key().to_vec(),
            provider: b.public_key().to_vec(),
            input: vec![0; 32],
            output: vec![marker; 32],
            offer: vec![0; 32],
            units: 4,
            price: 4,
            work: "whole-inference".into(),
            pricing_version: 2,
        };
        let receipt = journal
            .sign(b, 6, work::now().unwrap() + 86400, &r)
            .unwrap();
        let ack = journal
            .sign(
                a,
                7,
                work::now().unwrap() + 86400,
                &work::Ack {
                    job: job.into(),
                    receipt: work::hash(&receipt),
                },
            )
            .unwrap();
        Object {
            custody: None,
            work: Some(Settlement { receipt, ack }),
            grant: None,
        }
        .encode_to_vec()
    }
    #[test]
    fn account_report_uses_full_history_and_excludes_conflicts_without_writing() {
        let (a, b, policy, grants) = fixture();
        let mut ledger = Ledger::open(Path::new(":memory:"), policy.clone()).unwrap();
        let empty = ledger.account_report(&a.node_id()).unwrap();
        assert_eq!(empty.received, 0);
        assert!(empty.recent.is_empty());
        assert!(ledger.account_report("arbitrary-account").is_err());
        for grant in grants {
            ledger.ingest(&grant).unwrap();
        }
        let mut journal = work::Journal::open(Path::new(":memory:")).unwrap();
        let mut first_job = String::new();
        for i in 0..40 {
            let job = work::id();
            if i == 0 {
                first_job = job.clone();
            }
            let (sender, recipient) = if i % 2 == 0 { (&a, &b) } else { (&b, &a) };
            let bytes = transfer_with_journal(&mut journal, sender, recipient, &policy, &job, 1);
            assert!(ledger.ingest(&bytes).unwrap());
            assert!(!ledger.ingest(&bytes).unwrap());
        }
        let hold = work::id();
        ledger.reserve(&a.node_id(), &hold, "", 3).unwrap();
        let before = ledger.balance(&a.node_id()).unwrap();
        let report = ledger.account_report(&a.node_id()).unwrap();
        assert_eq!(report.balance.status, "PROVISIONAL");
        assert_eq!(report.received, 88);
        assert_eq!(report.service_received, 80);
        assert_eq!(report.private_grants_received, 8);
        assert_eq!(report.spent, 80);
        assert_eq!(report.balance.reserved, 3);
        assert_eq!(report.balance.available, 5);
        assert_eq!(report.evidence_count, 41);
        assert_eq!(report.recent.len(), 32);
        assert!(
            report
                .recent
                .iter()
                .all(|row| row.evidence.sender == a.node_id()
                    || row.evidence.recipient == a.node_id())
        );
        assert_eq!(before.digest, ledger.balance(&a.node_id()).unwrap().digest);
        assert_eq!(
            before.reserved,
            ledger.balance(&a.node_id()).unwrap().reserved
        );
        // A second signed result for the same business job is retained as a
        // conflict, rather than counted as another earning/spend.
        ledger
            .ingest(&transfer_with_journal(
                &mut journal,
                &a,
                &b,
                &policy,
                &first_job,
                2,
            ))
            .unwrap();
        let report = ledger.account_report(&a.node_id()).unwrap();
        assert_eq!(report.balance.status, "DISPUTED");
        assert_eq!(report.balance.available, 0);
        assert_eq!(report.spent, 76);
        assert_eq!(report.received - report.spent, report.balance.net);
        assert_eq!(report.evidence_count, 42);
    }
    #[test]
    fn missing_evidence_converges_and_conflicts_freeze_without_overwrite() {
        let (a, b, policy, grants) = fixture();
        let mut left = Ledger::open(Path::new(":memory:"), policy.clone()).unwrap();
        let mut right = Ledger::open(Path::new(":memory:"), policy.clone()).unwrap();
        let (empty, total) = right.page(0).unwrap();
        assert_eq!(total, 0);
        assert!(empty.objects.is_empty());
        // The transport rejects zero-length frames, including an empty ledger response.
        assert!(!dainet_store::rpc::Response {
            data: empty.encode_to_vec(),
            ..Default::default()
        }
        .encode_to_vec()
        .is_empty());
        for g in &grants {
            assert!(left.ingest(g).unwrap());
            assert!(!left.ingest(g).unwrap());
        }
        assert_eq!(left.balance(&a.node_id()).unwrap().available, 8);
        assert!(left.reserve(&a.node_id(), &work::id(), "", 9).is_err());
        let parent = work::id();
        let child = work::id();
        left.reserve(&a.node_id(), &parent, "", 4).unwrap();
        left.reserve(&a.node_id(), &child, &parent, 2).unwrap();
        assert_eq!(left.balance(&a.node_id()).unwrap().reserved, 4);
        assert!(left.reserve(&a.node_id(), &work::id(), "", 5).is_err());
        left.release(&child).unwrap();
        left.release(&parent).unwrap();
        let job = work::id();
        let receipt = transfer(&a, &b, &policy, &job, 1);
        right.ingest(&receipt).unwrap();
        assert_eq!(
            right.balance(&b.node_id()).unwrap().status,
            "MISSING_HISTORY_OR_OVERSPEND"
        );
        assert_eq!(right.balance(&b.node_id()).unwrap().available, 0);
        for g in grants {
            right.ingest(&g).unwrap();
        }
        left.ingest(&receipt).unwrap();
        assert_eq!(left.balance(&a.node_id()).unwrap().net, 4);
        assert_eq!(right.balance(&b.node_id()).unwrap().net, 12);
        assert_eq!(
            left.balance(&a.node_id()).unwrap().digest,
            right.balance(&a.node_id()).unwrap().digest
        );
        let conflict = transfer(&a, &b, &policy, &job, 2);
        assert!(right.ingest(&conflict).unwrap());
        let state = right.balance(&a.node_id()).unwrap();
        assert_eq!(state.status, "DISPUTED");
        assert_eq!(state.disputed_jobs, 1);
        assert_eq!(state.available, 0);
        assert_eq!(right.evidence().unwrap().len(), 4);
        assert!(!right.ingest(&receipt).unwrap());
        assert!(right.reserve(&b.node_id(), &work::id(), "", 1).is_err());
    }
}
