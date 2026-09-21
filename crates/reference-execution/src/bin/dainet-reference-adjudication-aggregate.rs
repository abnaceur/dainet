//! Compatibility entry point for phase-2 aggregation. Uses the same
//! cryptographic/deadline validator as the daemon and primary operator tool.
mod decision_aggregate_common;

fn main() -> anyhow::Result<()> {
    decision_aggregate_common::run(
        Some(2),
        "usage: dainet-reference-adjudication-aggregate <assignment.pb> \
<reservation.pb> <state-height> <output.pb> <fragment.pb>...",
    )
}
