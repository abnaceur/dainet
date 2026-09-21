//! Aggregate phase-2 fragments through the authoritative settlement validator.
mod decision_aggregate_common;

fn main() -> anyhow::Result<()> {
    decision_aggregate_common::run(
        Some(2),
        "usage: dainet-reference-adjudicate-aggregate <assignment.pb> \
<reservation.pb> <state-height> <output.pb> <fragment.pb>...",
    )
}
