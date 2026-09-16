//! Aggregate independently produced phase-2 adjudicator fragments.
//! The ordered settlement transition remains the authoritative signature verifier.
use anyhow::{ensure, Context, Result};
use dainet_settlement::reference_funding::{
    Assignment, DecisionCertificate, DecisionVote, Reservation,
};
use prost::Message;
use std::{collections::BTreeSet, env, fs, io::Write, os::unix::fs::OpenOptionsExt};

fn canonical<M: Message + Default>(path: &str, label: &str) -> Result<M> {
    let bytes = fs::read(path)?;
    ensure!(!bytes.is_empty(), "empty {label}");
    let value = M::decode(bytes.as_slice()).with_context(|| format!("invalid {label}"))?;
    ensure!(value.encode_to_vec() == bytes, "noncanonical {label}");
    Ok(value)
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    ensure!(
        args.len() >= 5,
        "usage: dainet-reference-adjudication-aggregate <assignment.pb> <reservation.pb> <output.pb> <fragment.pb>..."
    );
    let assignment: Assignment = canonical(&args[1], "assignment")?;
    assignment.validate()?;
    let reservation: Reservation = canonical(&args[2], "reservation")?;
    let funding = reservation
        .funding
        .as_ref()
        .context("missing funded reservation")?;
    ensure!(
        funding.version == 2
            && funding.assignment == assignment.id()?
            && reservation.remaining > 0
            && reservation.result_conflict.is_empty()
            && !reservation.result.is_empty()
            && !reservation.challenge.is_empty()
            && reservation.adjudication.is_none()
            && reservation.adjudication_conflict.is_empty(),
        "reservation is not adjudicable"
    );
    let provider = funding
        .lines
        .iter()
        .find(|entry| entry.role == 1)
        .and_then(|entry| entry.terms.as_ref())
        .context("missing funded provider line")?;
    let provider_start = reservation
        .starts
        .iter()
        .find(|start| start.work_id == provider.work_id)
        .context("provider result lacks finalized provider start")?;

    let mut decision = None;
    let mut votes = Vec::<DecisionVote>::new();
    let mut seen = BTreeSet::<Vec<u8>>::new();
    for path in &args[4..] {
        let fragment: DecisionCertificate = canonical(path, "adjudication fragment")?;
        ensure!(
            fragment.votes.len() == 1,
            "adjudication fragment must contain one vote"
        );
        let candidate = fragment
            .decision
            .context("adjudication fragment missing decision")?;
        let verdict_valid = if candidate.accepted {
            candidate.expected_result == reservation.result
                && candidate.provider_units > 0
                && candidate.provider_units <= provider.maximum_units
        } else {
            candidate.expected_result != reservation.result && candidate.provider_units == 0
        };
        ensure!(
            candidate.version == 1
                && candidate.phase == 2
                && candidate.genesis == funding.reservation_genesis
                && candidate.intent == funding.intent
                && candidate.assignment == funding.assignment
                && candidate.assignment_epoch == assignment.epoch
                && candidate.job == funding.job
                && candidate.suite == assignment.suite
                && candidate.provider_work_id == provider.work_id
                && candidate.provider_start_nonce == provider_start.nonce
                && candidate.provider_result == reservation.result
                && candidate.expected_result.len() == 32
                && candidate.challenge == reservation.challenge
                && verdict_valid,
            "adjudication fragment decision scope mismatch"
        );
        if let Some(existing) = &decision {
            ensure!(
                existing == &candidate,
                "adjudication fragments disagree on decision"
            );
        } else {
            decision = Some(candidate.clone());
        }

        let vote = fragment.votes.into_iter().next().expect("checked one vote");
        ensure!(seen.insert(vote.key.clone()), "duplicate adjudicator vote");
        ensure!(
            assignment.adjudicators.contains(&vote.key)
                && vote.key != funding.payer
                && vote.key != funding.provider,
            "vote signer is not an independent assigned adjudicator"
        );
        let line = funding
            .lines
            .iter()
            .find(|entry| {
                entry.role == 3
                    && entry
                        .terms
                        .as_ref()
                        .is_some_and(|line| line.payee == vote.key && line.work_id == vote.work_id)
            })
            .and_then(|entry| entry.terms.as_ref())
            .context("adjudication vote is not funded")?;
        ensure!(
            line.maximum_units == 1
                && line.policy == assignment.policy
                && line.job_commitment == funding.job
                && reservation.starts.iter().any(|start| {
                    start.work_id == vote.work_id && start.nonce == vote.start_nonce
                }),
            "adjudication vote lacks exact funded finalized start"
        );
        ensure!(
            vote.signature.len() == 64,
            "adjudication vote signature length"
        );
        votes.push(vote);
    }

    let decision = decision.context("no adjudication fragments")?;
    votes.sort_by(|left, right| left.key.cmp(&right.key));
    let quorum = assignment.adjudication_quorum()?;
    ensure!(
        votes.len() >= quorum && votes.len() <= assignment.adjudicators.len(),
        "adjudication quorum not reached"
    );
    let certificate = DecisionCertificate {
        decision: Some(decision),
        votes,
    };
    let bytes = certificate.encode_to_vec();
    ensure!(
        bytes.len() <= 16_384,
        "adjudication certificate exceeds bound"
    );
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&args[3])?;
    output.write_all(&bytes)?;
    output.sync_all()?;
    Ok(())
}
