//! Create one unsigned governed reference-funding request for operator review.
//! This tool holds no payer key and grants no authority; `dainet public fund`
//! independently validates, signs and submits the exact protobuf bytes.
use anyhow::{ensure, Context, Result};
use dainet_finality_verifier::work::{ReferenceJob, WorkPolicy};
use dainet_settlement::{
    reference_funding::{Assignment, Funding, RoleLine, ValidatedFunding},
    wire::Line,
};
use prost::Message;
use serde::Deserialize;
use std::{fs, os::unix::fs::OpenOptionsExt, path::Path};

#[derive(Deserialize)]
struct Specification {
    assignment: AssignmentSpecification,
}

#[derive(Deserialize)]
struct AssignmentSpecification {
    policy: String,
    epoch: u64,
    model: String,
    runtime: String,
    suite: String,
    reviewers: Vec<String>,
    adjudicators: Vec<String>,
    challenge_blocks: u64,
    maximum_lifetime_blocks: u64,
}

#[derive(Deserialize)]
struct Profile {
    #[serde(default = "legacy_profile_version")]
    schema_version: u32,
    genesis_hash: String,
    reservation_genesis: String,
    maximum_header_age_seconds: u64,
    #[serde(default)]
    registry_policy: Option<String>,
}
fn legacy_profile_version() -> u32 {
    1
}
impl Profile {
    fn reference_rules(&self) -> Result<u32> {
        match self.schema_version {
            1 | 2 => Ok(3),
            3..=6 => Ok(self.schema_version + 1),
            _ => anyhow::bail!("unsupported profile version"),
        }
    }
}

fn key(value: &str) -> Result<Vec<u8>> {
    let value = value.strip_prefix("ed25519:").unwrap_or(value);
    let bytes = hex::decode(value)?;
    ensure!(bytes.len() == 32, "expected 32-byte key or commitment");
    Ok(bytes)
}

fn read(path: &Path, maximum: u64) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() <= maximum,
        "invalid input"
    );
    let mut bytes = Vec::new();
    file.by_ref().take(maximum + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= maximum, "input exceeds bound");
    Ok(bytes)
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 10,
        "usage: prepare-public-funding GENESIS_SPEC.json PROFILE.json PAYER PROVIDER PROMPT.txt MAX_TOKENS SEQUENCE STATE_HEIGHT OUTPUT.pb"
    );
    let specification: Specification =
        serde_json::from_slice(&read(Path::new(&args[1]), 64 * 1024)?)?;
    let profile: Profile = serde_json::from_slice(&read(Path::new(&args[2]), 32 * 1024)?)?;
    let payer = key(&args[3])?;
    let provider = key(&args[4])?;
    ensure!(payer != provider, "payer and provider must differ");
    let prompt = String::from_utf8(read(Path::new(&args[5]), 4096)?)?;
    let maximum_output_tokens: u32 = args[6].parse()?;
    let sequence: u64 = args[7].parse()?;
    let height: u64 = args[8].parse()?;
    let assignment_spec = specification.assignment;
    let mut reviewers = assignment_spec
        .reviewers
        .iter()
        .map(|value| key(value))
        .collect::<Result<Vec<_>>>()?;
    reviewers.sort();
    let mut adjudicators = assignment_spec
        .adjudicators
        .iter()
        .map(|value| key(value))
        .collect::<Result<Vec<_>>>()?;
    adjudicators.sort();
    let assignment = Assignment {
        genesis: key(&profile.genesis_hash)?,
        policy: key(&assignment_spec.policy)?,
        epoch: assignment_spec.epoch,
        model: key(&assignment_spec.model)?,
        runtime: key(&assignment_spec.runtime)?,
        suite: key(&assignment_spec.suite)?,
        reviewers,
        adjudicators,
        challenge_blocks: assignment_spec.challenge_blocks,
        maximum_lifetime_blocks: assignment_spec.maximum_lifetime_blocks,
        registry_policy: if profile.reference_rules()? >= 5 {
            key(profile
                .registry_policy
                .as_deref()
                .context("registry pin missing")?
                .strip_prefix("blake3:")
                .context("registry pin format")?)?
        } else {
            vec![]
        },
    };
    assignment.validate()?;
    let policy = WorkPolicy {
        application_genesis: key(&profile.genesis_hash)?,
        provider: provider.clone(),
        policy: assignment.policy.clone(),
        suite: assignment.suite.clone(),
        model: assignment.model.clone(),
        runtime: assignment.runtime.clone(),
        maximum_header_age_seconds: profile.maximum_header_age_seconds,
        minimum_claim_lead_blocks: 2,
    };
    let job = ReferenceJob::new(&policy, prompt, maximum_output_tokens)?;
    let nonce = format!(
        "{}:{}:{}:{}",
        std::process::id(),
        height,
        args[3],
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    );
    let intent = blake3::derive_key("dainet/public-funding-intent/v1", nonce.as_bytes()).to_vec();
    let mut lines = Vec::new();
    for (role, payees) in [
        (1_u32, vec![provider.clone()]),
        (2_u32, assignment.reviewers.clone()),
        (3_u32, assignment.adjudicators.clone()),
    ] {
        for payee in payees {
            let mut material = intent.clone();
            material.extend_from_slice(&role.to_be_bytes());
            material.extend_from_slice(&payee);
            lines.push(RoleLine {
                role,
                terms: Some(Line {
                    work_id: blake3::derive_key("dainet/public-funding-work/v1", &material)
                        .to_vec(),
                    payee,
                    policy: assignment.policy.clone(),
                    job_commitment: job.commitment().to_vec(),
                    maximum_units: if role == 1 {
                        u64::from(maximum_output_tokens)
                    } else {
                        1
                    },
                    price_numerator: 1,
                    price_denominator: 1,
                }),
            });
        }
    }
    lines.sort_by(|left, right| {
        let left_terms = left.terms.as_ref().expect("constructed line");
        let right_terms = right.terms.as_ref().expect("constructed line");
        (left.role, left_terms.payee.as_slice()).cmp(&(right.role, right_terms.payee.as_slice()))
    });
    let maximum_debit = u64::from(maximum_output_tokens)
        .checked_add(assignment.reviewers.len() as u64)
        .and_then(|value| value.checked_add(assignment.adjudicators.len() as u64))
        .context("maximum debit overflow")?;
    let mut funding = Funding {
        version: 2,
        genesis: assignment.genesis.clone(),
        payer,
        sequence,
        intent: intent.clone(),
        assignment: assignment.id()?,
        job: job.commitment().to_vec(),
        provider,
        lines,
        maximum_debit,
        provider_deadline: height.checked_add(6_000).context("deadline overflow")?,
        review_deadline: height.checked_add(7_500).context("deadline overflow")?,
        final_deadline: height.checked_add(9_500).context("deadline overflow")?,
        reservation_genesis: key(&profile.reservation_genesis)?,
    };
    if profile.reference_rules()? >= 7 {
        funding.version = 3;
        funding.intent = dainet_settlement::reference_funding::scoped_intent(&funding)?;
        for role in &mut funding.lines {
            let line = role.terms.as_mut().context("funded line")?;
            line.work_id = dainet_settlement::reference_funding::scoped_work_id(
                &funding.intent,
                role.role,
                &line.payee,
            )?;
        }
    }
    ValidatedFunding::verify_unsigned_decision_for_rules(
        profile.reference_rules()?,
        funding.clone(),
        &assignment,
        height,
    )?;
    let encoded = funding.encode_to_vec();
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&args[9])?;
    use std::io::Write;
    output.write_all(&encoded)?;
    output.sync_all()?;
    println!(
        "{}",
        serde_json::json!({
            "intent": hex::encode(&funding.intent),
            "job": hex::encode(job.commitment()),
            "maximum_debit": maximum_debit,
            "provider_deadline": funding.provider_deadline,
            "review_deadline": funding.review_deadline,
            "final_deadline": funding.final_deadline
        })
    );
    Ok(())
}
