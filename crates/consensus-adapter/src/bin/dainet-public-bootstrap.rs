use anyhow::{bail, ensure, Context, Result};
use dainet_governance::{proposal_id, transaction_signing_bytes, wire as g};
use dainet_identity::Identity;
use dainet_public_application::{journal::GovernedReferenceJournal, reference, Transaction};
use dainet_registry::Policy as RegistryPolicy;
use dainet_settlement::{
    reference_funding::{Assignment, ReservationGenesis},
    wire::Allocation,
};
use prost::Message;
use serde::Deserialize;
use serde_json::json;
use std::{
    env, fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemberSpec {
    operator: String,
    key: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AllocationSpec {
    account: String,
    amount: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GovernanceSpec {
    review_blocks: u64,
    voting_blocks: u64,
    activation_delay_blocks: u64,
    min_members: u32,
    max_members: u32,
    members: Vec<MemberSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssignmentSpec {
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
#[serde(deny_unknown_fields)]
struct GenesisSpec {
    schema_version: u32,
    network_seed: String,
    governance: GovernanceSpec,
    assignment: AssignmentSpec,
    allocations: Vec<AllocationSpec>,
    registry: RegistryPolicy,
}

fn hex32(value: &str, label: &str) -> Result<Vec<u8>> {
    ensure!(value.len() == 64, "{label} must be lowercase hex32");
    let bytes = hex::decode(value).with_context(|| format!("invalid {label}"))?;
    ensure!(
        hex::encode(&bytes) == value && bytes.iter().any(|byte| *byte != 0),
        "{label} must be canonical nonzero lowercase hex32"
    );
    Ok(bytes)
}

fn node_key(value: &str, label: &str) -> Result<Vec<u8>> {
    hex32(
        value
            .strip_prefix("ed25519:")
            .with_context(|| format!("{label} must use ed25519: prefix"))?,
        label,
    )
}

fn write_new(path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    let parent = path.parent().context("output parent")?;
    ensure!(parent.is_dir(), "output parent does not exist");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)
        .with_context(|| format!("create {}", path.display()))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::File::open(parent)?.sync_all()?;
    Ok(())
}

fn generate(spec_path: &Path, output: &Path) -> Result<()> {
    let bytes = fs::read(spec_path)?;
    ensure!(bytes.len() <= 262_144, "genesis specification too large");
    let spec: GenesisSpec = serde_json::from_slice(&bytes)?;
    ensure!(
        spec.schema_version == 1,
        "unsupported genesis specification"
    );
    spec.registry.validate()?;
    let network = hex32(&spec.network_seed, "network seed")?;
    let mut members = spec
        .governance
        .members
        .into_iter()
        .map(|member| {
            Ok(g::Member {
                operator: hex32(&member.operator, "operator commitment")?,
                key: node_key(&member.key, "governance key")?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    members.sort_by(|left, right| left.key.cmp(&right.key));
    let mut reviewers = spec
        .assignment
        .reviewers
        .iter()
        .map(|key| node_key(key, "reviewer key"))
        .collect::<Result<Vec<_>>>()?;
    reviewers.sort();
    let mut adjudicators = spec
        .assignment
        .adjudicators
        .iter()
        .map(|key| node_key(key, "adjudicator key"))
        .collect::<Result<Vec<_>>>()?;
    adjudicators.sort();
    let mut allocations = spec
        .allocations
        .into_iter()
        .map(|allocation| {
            ensure!(allocation.amount > 0, "zero genesis allocation");
            Ok(Allocation {
                account: node_key(&allocation.account, "allocation account")?,
                amount: allocation.amount,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    allocations.sort_by(|left, right| left.account.cmp(&right.account));
    let assignment = Assignment {
        genesis: network.clone(),
        policy: hex32(&spec.assignment.policy, "work policy")?,
        epoch: spec.assignment.epoch,
        model: hex32(&spec.assignment.model, "model commitment")?,
        runtime: hex32(&spec.assignment.runtime, "runtime commitment")?,
        suite: hex32(&spec.assignment.suite, "suite commitment")?,
        reviewers,
        adjudicators,
        challenge_blocks: spec.assignment.challenge_blocks,
        maximum_lifetime_blocks: spec.assignment.maximum_lifetime_blocks,
    };
    let genesis = reference::Genesis {
        version: 4,
        network: network.clone(),
        governance: Some(g::Genesis {
            version: 2,
            network: network.clone(),
            policy: Some(g::Policy {
                review_blocks: spec.governance.review_blocks,
                voting_blocks: spec.governance.voting_blocks,
                activation_delay_blocks: spec.governance.activation_delay_blocks,
                min_members: spec.governance.min_members,
                max_members: spec.governance.max_members,
            }),
            members,
        }),
        reservations: Some(ReservationGenesis {
            version: 3,
            assignment: Some(assignment),
            allocations,
        }),
    }
    .encode_to_vec();
    let app = reference::Application::from_genesis(&genesis)?;
    ensure!(
        app.assignment().policy == hex32(&spec.assignment.policy, "work policy")?,
        "work policy mismatch"
    );
    write_new(output, &genesis, 0o644)?;
    println!(
        "{}",
        json!({
            "schema_version": 1,
            "application_version": 4,
            "reservation_rules": 3,
            "chain_id": format!("dainet-{}", hex::encode(&app.genesis_id()[..20])),
            "genesis_hash": hex::encode(app.genesis_id()),
            "reservation_genesis": hex::encode(app.reservations().genesis_id()),
            "work_policy": hex::encode(&app.assignment().policy),
            "assignment": hex::encode(app.assignment().id()?),
            "registry_policy": spec.registry.id()?,
            "initial_supply_accounts": app.reservations().accounts().count(),
        })
    );
    Ok(())
}

fn journal(genesis: &Path, path: &Path) -> Result<GovernedReferenceJournal> {
    let bytes = fs::read(genesis)?;
    GovernedReferenceJournal::open(path, &bytes, 1_073_741_824)
}

fn command(
    genesis: &Path,
    journal_path: &Path,
    signer_path: &Path,
    vote: Option<&str>,
) -> Result<()> {
    let journal = journal(genesis, journal_path)?;
    let app = journal.state();
    let signer = Identity::load(signer_path)?;
    let action = if let Some(proposal) = vote {
        g::command::Action::Vote(g::Vote {
            proposal_id: hex32(proposal, "proposal id")?,
            approve: true,
        })
    } else {
        g::command::Action::Propose(g::Proposal {
            change: Some(g::proposal::Change::WorkPolicy(g::WorkPolicyApproval {
                policy_id: app.assignment().policy.clone(),
                revision: app
                    .governance()
                    .work_policy(&app.assignment().policy)
                    .map_or(1, |policy| policy.revision + 1),
                specification_root: app.assignment().id()?,
                enabled: true,
            })),
        })
    };
    let command = g::Command {
        version: 2,
        genesis_id: app.governance().genesis_id().to_vec(),
        committee_id: app.governance().committee_id(),
        epoch: app.governance().epoch(),
        issuer: signer.public_key().to_vec(),
        sequence: app.governance().next_sequence(&signer.public_key())?,
        valid_from: app.height() + 1,
        valid_until: app.height() + 100,
        action: Some(action),
    };
    let id = proposal_id(&command);
    let transaction = g::Transaction {
        signature: signer.sign(&transaction_signing_bytes(&command)).to_vec(),
        command: Some(command),
        candidate_consent: Vec::new(),
    };
    println!(
        "{}",
        json!({
            "tx": hex::encode(Transaction {kind: 1, payload: transaction.encode_to_vec()}.encode_to_vec()),
            "proposal": hex::encode(id),
            "height": app.height(),
        })
    );
    Ok(())
}

fn status(genesis: &Path, journal_path: &Path) -> Result<()> {
    let journal = journal(genesis, journal_path)?;
    let app = journal.state();
    let pending = app
        .governance()
        .proposals()
        .map(|proposal| {
            json!({
                "id": hex::encode(&proposal.id),
                "vote_start": proposal.vote_start,
                "vote_end": proposal.vote_end,
                "activation": proposal.activation,
                "votes": proposal.votes.len(),
            })
        })
        .collect::<Vec<_>>();
    println!(
        "{}",
        json!({
            "height": app.height(),
            "state_root": hex::encode(app.state_root()),
            "work_policy_enabled": app.policy_admits_new_work(),
            "pending": pending,
        })
    );
    Ok(())
}

fn usage() -> ! {
    eprintln!("usage: dainet-public-bootstrap generate SPEC_JSON GENESIS_OUT | propose GENESIS JOURNAL SIGNER_KEY | vote GENESIS JOURNAL SIGNER_KEY PROPOSAL_ID | status GENESIS JOURNAL");
    std::process::exit(2)
}

fn main() -> Result<()> {
    let args = env::args_os().collect::<Vec<_>>();
    let string = |index: usize| -> Result<String> {
        Ok(args
            .get(index)
            .context("missing argument")?
            .to_str()
            .context("argument is not UTF-8")?
            .to_owned())
    };
    let Some(mode) = args.get(1).and_then(|value| value.to_str()) else {
        usage()
    };
    match (mode, args.len()) {
        ("generate", 4) => generate(&PathBuf::from(string(2)?), &PathBuf::from(string(3)?)),
        ("propose", 5) => command(
            &PathBuf::from(string(2)?),
            &PathBuf::from(string(3)?),
            &PathBuf::from(string(4)?),
            None,
        ),
        ("vote", 6) => command(
            &PathBuf::from(string(2)?),
            &PathBuf::from(string(3)?),
            &PathBuf::from(string(4)?),
            Some(&string(5)?),
        ),
        ("status", 4) => status(&PathBuf::from(string(2)?), &PathBuf::from(string(3)?)),
        _ => bail!("invalid public bootstrap command; run without arguments for usage"),
    }
}
