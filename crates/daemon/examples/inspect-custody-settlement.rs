//! Read-only fixture inspection; these bytes do not establish finality authority.
use anyhow::{ensure, Context, Result};
use dainet_settlement::reference_funding::Reservation;
use prost::Message;
use std::io::Read;
fn main() -> Result<()> {
    let mut input = String::new();
    std::io::stdin().take(98305).read_to_string(&mut input)?;
    ensure!(input.len() <= 98304, "reservation bound");
    let bytes = hex::decode(input)?;
    let r = Reservation::decode(bytes.as_slice())?;
    ensure!(
        r.encode_to_vec() == bytes && r.remaining == 0 && r.adjudication.is_none(),
        "canonical closed initial-review fixture required"
    );
    let funding = r.funding.as_ref().context("funding")?;
    let certificate = r.review.as_ref().context("review")?;
    let decision = certificate.decision.as_ref().context("decision")?;
    ensure!(
        decision.accepted && r.result_conflict.is_empty() && r.conflicting_review.is_none(),
        "accepted unconflicted fixture required"
    );
    let mut charged = 0u64;
    let mut reserved = 0u64;
    let mut lines = vec![];
    for entry in &funding.lines {
        let terms = entry.terms.as_ref().context("terms")?;
        ensure!(terms.price_denominator > 0, "price denominator");
        let units = if entry.role == 1 {
            decision.provider_units
        } else if entry.role == 2
            && certificate
                .votes
                .iter()
                .any(|v| v.key == terms.payee && v.work_id == terms.work_id)
        {
            1
        } else {
            0
        };
        let charge = u64::try_from(
            u128::from(units) * u128::from(terms.price_numerator)
                / u128::from(terms.price_denominator),
        )?;
        reserved = reserved
            .checked_add(u64::try_from(
                u128::from(terms.maximum_units) * u128::from(terms.price_numerator)
                    / u128::from(terms.price_denominator),
            )?)
            .context("reserve overflow")?;
        charged = charged.checked_add(charge).context("charge overflow")?;
        lines.push(serde_json::json!({"role":entry.role,"payee":hex::encode(&terms.payee),"units":units,"charged":charge}));
    }
    println!(
        "{}",
        serde_json::json!({"intent":hex::encode(&funding.intent),"provider_units":decision.provider_units,"paid_reviewers":certificate.votes.len(),"charged":charged,"refunded":reserved.checked_sub(charged).context("charge exceeds reservation")?,"lines":lines})
    );
    Ok(())
}
