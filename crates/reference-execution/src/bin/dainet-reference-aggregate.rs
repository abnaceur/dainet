//! Aggregate independently produced governed reference decision fragments.
//!
//! This checks committee eligibility, funded starts, decision agreement and quorum
//! for either initial review or adjudication. The authoritative settlement
//! transition re-verifies every Ed25519 vote signature before accepting the
//! certificate. This tool does not submit or claim public finality.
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
        "usage: dainet-reference-aggregate <assignment.pb> <reservation.pb> <output.pb> <fragment.pb>..."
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
            && funding.provider != funding.payer
            && reservation.remaining > 0
            && reservation.result_conflict.is_empty()
            && !reservation.result.is_empty(),
        "reservation is not decision-ready"
    );
    let provider = funding
        .lines
        .iter()
        .find(|entry| entry.role == 1)
        .and_then(|entry| entry.terms.as_ref())
        .context("missing funded provider line")?;

    let mut decision = None;
    let mut votes = Vec::<DecisionVote>::new();
    let mut seen = BTreeSet::<Vec<u8>>::new();
    for path in &args[4..] {
        let fragment: DecisionCertificate = canonical(path, "decision fragment")?;
        ensure!(
            fragment.votes.len() == 1,
            "decision fragment must contain one vote"
        );
        let candidate = fragment
            .decision
            .context("decision fragment missing decision")?;
        ensure!(
            candidate.version == 1
                && matches!(candidate.phase, 1 | 2)
                && candidate.genesis == funding.reservation_genesis
                && candidate.intent == funding.intent
                && candidate.assignment == funding.assignment
                && candidate.assignment_epoch == assignment.epoch
                && candidate.job == funding.job
                && candidate.suite == assignment.suite
                && candidate.provider_work_id == provider.work_id
                && candidate.provider_result == reservation.result,
            "decision fragment scope mismatch"
        );
        if candidate.accepted {
            ensure!(
                candidate.expected_result == reservation.result
                    && candidate.provider_units > 0
                    && candidate.provider_units <= provider.maximum_units,
                "invalid accepted decision"
            );
        } else {
            ensure!(
                candidate.expected_result.len() == 32
                    && candidate.expected_result != reservation.result
                    && candidate.provider_units == 0,
                "invalid rejected decision"
            );
        }
        let (committee, role, quorum) = match candidate.phase {
            1 => {
                ensure!(candidate.challenge.is_empty(), "review cannot bind challenge");
                (&assignment.reviewers, 2, assignment.review_quorum()?)
            }
            2 => {
                ensure!(
                    !reservation.challenge.is_empty()
                        && candidate.challenge == reservation.challenge,
                    "adjudication must bind active challenge"
                );
                (
                    &assignment.adjudicators,
                    3,
                    assignment.adjudication_quorum()?,
                )
            }
            _ => unreachable!("phase validated"),
        };
        if let Some(existing) = &decision {
            ensure!(
                existing == &candidate,
                "decision fragments disagree on verdict"
            );
        } else {
            decision = Some(candidate.clone());
        }

        let vote = fragment.votes.into_iter().next().expect("checked one vote");
        ensure!(seen.insert(vote.key.clone()), "duplicate decision voter");
        ensure!(
            committee.contains(&vote.key)
                && vote.key != funding.payer
                && vote.key != funding.provider,
            "vote signer is not an independent assigned committee member"
        );
        let line = funding
            .lines
            .iter()
            .find(|entry| {
                entry.role == role
                    && entry
                        .terms
                        .as_ref()
                        .is_some_and(|line| line.payee == vote.key && line.work_id == vote.work_id)
            })
            .and_then(|entry| entry.terms.as_ref())
            .context("decision vote is not funded")?;
        ensure!(
            line.maximum_units == 1
                && line.policy == assignment.policy
                && line.job_commitment == funding.job
                && reservation.starts.iter().any(|start| {
                    start.work_id == vote.work_id && start.nonce == vote.start_nonce
                }),
            "decision vote lacks exact funded finalized start"
        );
        ensure!(vote.signature.len() == 64, "decision vote signature length");
        votes.push(vote);
    }

    let decision = decision.context("no decision fragments")?;
    let (committee_len, quorum) = match decision.phase {
        1 => (assignment.reviewers.len(), assignment.review_quorum()?),
        2 => (
            assignment.adjudicators.len(),
            assignment.adjudication_quorum()?,
        ),
        _ => unreachable!("phase validated"),
    };
    votes.sort_by(|left, right| left.key.cmp(&right.key));
    ensure!(
        votes.len() >= quorum && votes.len() <= committee_len,
        "decision quorum not reached"
    );

    let certificate = DecisionCertificate {
        decision: Some(decision),
        votes,
    };
    let bytes = certificate.encode_to_vec();
    ensure!(bytes.len() <= 16_384, "quorum certificate exceeds bound");
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&args[3])?;
    output.write_all(&bytes)?;
    output.sync_all()?;
    Ok(())
}
