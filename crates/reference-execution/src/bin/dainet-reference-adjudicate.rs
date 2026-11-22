//! Operator-side adjudication vote builder for an active governed dispute.
//!
//! The signer must be an independently funded adjudicator with an exact finalized
//! role start. The verdict is derived only from an independent pinned-runtime run.
use anyhow::{ensure, Context, Result};
use dainet_finality_verifier::work::{ReferenceJob, WorkPolicy};
use dainet_identity::Identity;
use dainet_protocol::{reference_result::Collector, runtime::Event};
use dainet_reference_execution::recompute_result;
use dainet_settlement::reference_funding::{
    decision_vote_signing_bytes, Assignment, Decision, DecisionCertificate, DecisionVote,
    Reservation,
};
use prost::Message;
use std::{env, fs, io::Write, os::unix::fs::OpenOptionsExt, path::Path};

fn hex_array<const N: usize>(value: &str, label: &str) -> Result<[u8; N]> {
    let bytes = hex::decode(value).with_context(|| format!("invalid {label} hex"))?;
    bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("invalid {label} length"))
}

fn usage() -> anyhow::Error {
    anyhow::anyhow!(
        "usage: dainet-reference-adjudicate [--rules VERSION] <identity.key> <policy.pb> <assignment.pb> \
<reservation.pb> <prompt.txt> <max_tokens> <provider-events.pbld> \
<adjudicator-work-id-hex32> <adjudicator-start-nonce-hex32> <attempt-hex16> <output.pb>"
    )
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut args: Vec<String> = env::args().collect();
    let rules: u32 = if args.get(1).is_some_and(|arg| arg == "--rules") {
        let value = args.get(2).context("--rules requires a version")?.parse()?;
        args.drain(1..3);
        value
    } else {
        3
    };
    ensure!(matches!(rules, 3..=8), "unsupported funded rules");
    ensure!(args.len() == 12, usage());

    let signer = Identity::load(Path::new(&args[1]))?;
    let policy = WorkPolicy::decode(fs::read(&args[2])?.as_slice())?;
    let assignment = Assignment::decode(fs::read(&args[3])?.as_slice())?;
    let reservation = Reservation::decode(fs::read(&args[4])?.as_slice())?;
    let prompt = fs::read_to_string(&args[5])?;
    let max_tokens: u32 = args[6].parse().context("invalid max_tokens")?;
    let job = ReferenceJob::new(&policy, prompt, max_tokens)?;

    let event_bytes = fs::read(&args[7])?;
    ensure!(
        !event_bytes.is_empty(),
        "provider event transcript is empty"
    );
    let mut remaining = event_bytes.as_slice();
    let first = Event::decode_length_delimited(&mut remaining)
        .context("invalid provider event transcript")?;
    ensure!(!first.job_id.is_empty(), "provider event job id missing");
    let mut collector = Collector::new(&first.job_id, job.commitment(), max_tokens, 65_536)?;
    collector.push(&first)?;
    while !remaining.is_empty() {
        let event = Event::decode_length_delimited(&mut remaining)
            .context("invalid provider event transcript")?;
        collector.push(&event)?;
    }
    let provider_result = collector.finish()?;

    let work_id = hex_array::<32>(&args[8], "adjudicator work id")?;
    let start_nonce = hex_array::<32>(&args[9], "adjudicator start nonce")?;
    let attempt = hex_array::<16>(&args[10], "recompute attempt")?;

    assignment.validate()?;
    let funding = reservation
        .funding
        .as_ref()
        .context("missing funded reservation")?;
    let assignment_id = assignment.id()?;
    ensure!(
        funding.version == if rules >= 7 { 3 } else { 2 }
            && funding.assignment == assignment_id
            && funding.job == job.commitment()
            && funding.provider == policy.provider
            && assignment.genesis == policy.application_genesis
            && assignment.policy == policy.policy
            && assignment.model == policy.model
            && assignment.runtime == policy.runtime
            && assignment.suite == policy.suite,
        "adjudication funding/execution scope mismatch"
    );
    ensure!(
        reservation.remaining > 0
            && reservation.result_conflict.is_empty()
            && reservation.result == provider_result.commitment()
            && !reservation.challenge.is_empty()
            && reservation.adjudication.is_none()
            && reservation.adjudication_conflict.is_empty(),
        "reservation is not in an adjudicable dispute state"
    );

    let provider_line = funding
        .lines
        .iter()
        .find(|entry| entry.role == 1)
        .and_then(|entry| entry.terms.as_ref())
        .context("missing funded provider line")?;
    ensure!(
        provider_line.payee == funding.provider
            && provider_line.job_commitment == funding.job
            && provider_line.policy == assignment.policy,
        "provider line scope mismatch"
    );
    let provider_start = reservation
        .starts
        .iter()
        .find(|start| start.work_id == provider_line.work_id)
        .context("provider result lacks finalized provider start")?;

    let key = signer.public_key();
    ensure!(
        assignment.adjudicators.contains(&key.to_vec())
            && key.as_slice() != funding.payer
            && key.as_slice() != funding.provider,
        "signer is not an independent assigned adjudicator"
    );
    let line = funding
        .lines
        .iter()
        .find(|entry| {
            entry.role == 3
                && entry
                    .terms
                    .as_ref()
                    .is_some_and(|line| line.payee == key && line.work_id == work_id)
        })
        .and_then(|entry| entry.terms.as_ref())
        .context("adjudicator work is not funded by this reservation")?;
    ensure!(
        line.maximum_units == 1
            && line.job_commitment == funding.job
            && line.policy == assignment.policy
            && reservation
                .starts
                .iter()
                .any(|start| start.work_id == work_id && start.nonce == start_nonce),
        "adjudicator vote lacks exact finalized funded start"
    );

    let actual = recompute_result(&policy, &job, attempt).await?;
    let accepted = actual.matches(&provider_result);
    let provider_units = if accepted {
        let units = u64::from(provider_result.generated_tokens());
        ensure!(
            units > 0 && units <= provider_line.maximum_units,
            "provider units exceed funded line"
        );
        units
    } else {
        ensure!(
            actual.commitment() != provider_result.commitment(),
            "rejection must bind a distinct independently recomputed result"
        );
        0
    };

    let decision = Decision {
        version: 1,
        phase: 2,
        genesis: funding.reservation_genesis.clone(),
        intent: funding.intent.clone(),
        assignment: assignment_id,
        assignment_epoch: assignment.epoch,
        job: funding.job.clone(),
        suite: assignment.suite.clone(),
        provider_work_id: provider_line.work_id.clone(),
        provider_start_nonce: provider_start.nonce.clone(),
        provider_result: provider_result.commitment().to_vec(),
        expected_result: actual.commitment().to_vec(),
        accepted,
        provider_units,
        challenge: reservation.challenge.clone(),
    };
    let vote = DecisionVote {
        key: key.to_vec(),
        work_id: work_id.to_vec(),
        start_nonce: start_nonce.to_vec(),
        signature: signer
            .sign(&decision_vote_signing_bytes(
                &decision,
                &work_id,
                &start_nonce,
            ))
            .to_vec(),
    };
    let certificate = DecisionCertificate {
        decision: Some(decision),
        votes: vec![vote],
    };
    let bytes = certificate.encode_to_vec();
    ensure!(
        bytes.len() <= 16_384,
        "adjudication certificate fragment exceeds bound"
    );
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&args[11])?;
    output.write_all(&bytes)?;
    output.sync_all()?;
    Ok(())
}
