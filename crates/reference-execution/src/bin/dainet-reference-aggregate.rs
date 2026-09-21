//! Aggregate independently produced governed decision fragments through the
//! authoritative settlement-library validator used by the daemon.
mod decision_aggregate_common;

fn main() -> anyhow::Result<()> {
    decision_aggregate_common::run(
        None,
        "usage: dainet-reference-aggregate <assignment.pb> <reservation.pb> \
<state-height> <output.pb> <fragment.pb>...",
    )
}
