//! Read-only inspection of public signed custody evidence; never an execution grant.
use anyhow::{ensure, Context, Result};
use dainet_settlement::custody_work::{ReviewEvidence, MAX_REVIEW_EVIDENCE_BYTES};
use std::io::Read;
fn main() -> Result<()> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .take((MAX_REVIEW_EVIDENCE_BYTES * 2 + 1) as u64)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= MAX_REVIEW_EVIDENCE_BYTES * 2, "review size");
    let evidence = ReviewEvidence::decode_canonical(&hex::decode(bytes)?)?;
    let c = evidence.validate()?;
    let job = evidence.job.as_ref().context("job")?;
    let observation = evidence.observation.as_ref().context("observation")?;
    println!(
        "{}",
        serde_json::json!({"intent":hex::encode(&c.offer.as_ref().context("offer")?.intent),
        "witness":hex::encode(&c.witness),"work_id":hex::encode(&c.work_id),"bytes":job.bytes()?,
        "lease_seconds":job.lease_seconds,"byte_seconds":job.units()?,"rounds":observation.rounds.len(),
        "started_at":c.started_at,"last_acknowledged_at":observation.rounds.last().context("last round")?.acknowledged_at})
    );
    Ok(())
}
