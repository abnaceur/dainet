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
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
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
        matches!(spec.schema_version, 1..=8),
        "unsupported genesis specification"
    );
    spec.registry.validate()?;
    let registry = if spec.schema_version >= 3 {
        Some(dainet_registry::governed::GovernedPolicy::from_policy(
            &spec.registry,
        )?)
    } else {
        None
    };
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
        registry_policy: registry
            .as_ref()
            .map(|p| p.digest())
            .transpose()?
            .unwrap_or_default(),
    };
    let application_version = if spec.schema_version >= 7 {
        spec.schema_version + 2
    } else {
        spec.schema_version.min(5) + 3
    };
    let reservation_rules = (application_version - 1).min(8);
    let genesis = reference::Genesis {
        registry,
        version: application_version,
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
            version: reservation_rules,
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
            "application_version": application_version,
            "reservation_rules": reservation_rules,
            "profile_schema_version": if spec.schema_version>=6 {spec.schema_version+1} else {application_version - 2},
            "protocol": if spec.schema_version>=6 {"/dainet/identify/7"} else {"/dainet/identify/6"},
            "client_integration_available": true,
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
    replacement: Option<&Path>,
    enabled: bool,
    selected_policy: Option<&str>,
) -> Result<()> {
    let journal = journal(genesis, journal_path)?;
    let app = journal.state();
    let signer = Identity::load(signer_path)?;
    ensure!(
        selected_policy.is_none() || (replacement.is_none() && vote.is_none() && !enabled),
        "policy selector only for retirement"
    );
    let assignment = if let Some(policy) = selected_policy {
        ensure!(
            reference::Genesis::decode(fs::read(genesis)?.as_slice())?.version >= 9,
            "selected retirement requires catalog rules"
        );
        Some(
            app.reservations()
                .current_assignment_for(&hex32(policy, "retirement policy")?)?
                .clone(),
        )
    } else {
        replacement
            .map(|path| read_assignment(app, path))
            .transpose()?
    };
    let action = if let Some(proposal) = vote {
        g::command::Action::Vote(g::Vote {
            proposal_id: hex32(proposal, "proposal id")?,
            approve: true,
        })
    } else {
        g::command::Action::Propose(g::Proposal {
            change: Some(g::proposal::Change::WorkPolicy(g::WorkPolicyApproval {
                policy_id: assignment
                    .as_ref()
                    .unwrap_or(app.assignment())
                    .policy
                    .clone(),
                revision: app
                    .governance()
                    .work_policy(&assignment.as_ref().unwrap_or(app.assignment()).policy)
                    .map_or(0, |policy| policy.revision)
                    .checked_add(1)
                    .context("policy revision exhausted")?,
                specification_root: assignment.as_ref().unwrap_or(app.assignment()).id()?,
                enabled,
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

fn read_assignment(app: &reference::Application, path: &Path) -> Result<Assignment> {
    use std::io::Read;
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(2049).read_to_end(&mut bytes)?;
    ensure!(!bytes.is_empty() && bytes.len() <= 2048, "assignment size");
    let assignment = Assignment::decode(bytes.as_slice())?;
    ensure!(
        assignment.encode_to_vec() == bytes,
        "noncanonical assignment"
    );
    assignment.validate()?;
    ensure!(
        assignment.genesis == app.genesis_id(),
        "assignment network mismatch"
    );
    // A cloned reservation book validates that this opt-in genesis supports
    // replacement and has capacity; this never changes the journal.
    app.reservations()
        .clone()
        .activate_assignment(assignment.clone())?;
    Ok(assignment)
}
fn publish_assignment(genesis: &Path, journal_path: &Path, assignment_path: &Path) -> Result<()> {
    let journal = journal(genesis, journal_path)?;
    let app = journal.state();
    let assignment = read_assignment(app, assignment_path)?;
    let approval = app
        .governance()
        .work_policy(&assignment.policy)
        .context("governed approval absent")?;
    ensure!(
        approval.enabled && approval.specification_root == assignment.id()?,
        "replacement approval not active"
    );
    println!(
        "{}",
        json!({"tx":hex::encode(Transaction {kind:3, payload:assignment.encode_to_vec()}.encode_to_vec()),
        "assignment":hex::encode(assignment.id()?), "height":app.height()})
    );
    Ok(())
}

fn registry_description(input: &Path, output: &Path) -> Result<()> {
    use std::io::Read;
    let mut bytes = Vec::new();
    fs::File::open(input)?.take(8193).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 8192, "registry JSON size");
    let policy: RegistryPolicy = serde_json::from_slice(&bytes)?;
    let canonical = dainet_registry::governed::GovernedPolicy::from_policy(&policy)?;
    write_new(output, &canonical.encode_to_vec(), 0o644)?;
    println!(
        "{}",
        json!({"registry_policy":policy.id()?, "path":output, "local_validation_enabled":false})
    );
    Ok(())
}

fn publish_registry(genesis: &Path, journal_path: &Path, policy_path: &Path) -> Result<()> {
    use std::io::Read;
    let journal = journal(genesis, journal_path)?;
    let app = journal.state();
    let mut bytes = Vec::new();
    fs::File::open(policy_path)?
        .take(2049)
        .read_to_end(&mut bytes)?;
    let policy = dainet_registry::governed::GovernedPolicy::parse(&bytes)?;
    // The cloned application's exact current-slot approval and registry binding
    // below are authoritative, including a non-default catalog slot.
    let transaction = Transaction {
        kind: 4,
        payload: bytes,
    }
    .encode_to_vec();
    let mut candidate = app.clone();
    let outcomes = candidate.apply_ordered_block(
        &dainet_public_application::OrderedBlock {
            height: app.height().checked_add(1).context("height exhausted")?,
            transactions: vec![transaction.clone()],
        }
        .encode_to_vec(),
    )?;
    ensure!(
        outcomes == vec![dainet_public_application::Outcome::Accepted],
        "registry publication not admitted by current application"
    );
    println!(
        "{}",
        json!({"tx":hex::encode(transaction), "registry_policy":policy.policy()?.id()?, "height":app.height()})
    );
    Ok(())
}

/// Authenticate the initial paid service at the state height committed by the
/// operators' agreed checkpoint. A retired or replaced assignment cannot launch it.
fn verify_launch(genesis: &Path, checkpoint_height: u64, checkpoint_hash: &str) -> Result<()> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use reference::proof;
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Proofs {
        header: dainet_finality_verifier::ConsensusHeader,
        policy: String,
        assignment: String,
        registry: String,
    }

    let mut bytes = Vec::new();
    let limit = dainet_public_application::MAX_GENESIS_BYTES;
    fs::File::open(genesis)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "oversized genesis");
    let app = reference::Application::from_genesis(&bytes)?;
    ensure!(
        reference::Genesis::decode(bytes.as_slice())?.version == 10,
        "launch requires application 10"
    );
    bytes.clear();
    std::io::stdin().take(262145).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 262144 && checkpoint_height >= 2,
        "invalid proof bundle"
    );
    let proofs: Proofs = serde_json::from_slice(&bytes)?;
    let genesis_id: &[u8; 32] = app.genesis_id().try_into()?;
    ensure!(
        proofs.header.height.value() == checkpoint_height
            && proofs.header.chain_id.as_str()
                == format!("dainet-{}", hex::encode(&genesis_id[..20]))
            && proofs.header.hash().as_bytes() == hex32(checkpoint_hash, "checkpoint hash")?,
        "header does not match approved checkpoint"
    );
    let height = checkpoint_height - 1;
    let root: [u8; 32] = proofs.header.app_hash.as_bytes().try_into()?;
    let initial = app.assignment();
    let current = proof::verify_assignment_for_rules(
        &STANDARD.decode(proofs.assignment)?,
        genesis_id,
        height,
        &root,
        &initial.policy,
        8,
    )?;
    let approval = proof::verify_policy_for_rules(
        &STANDARD.decode(proofs.policy)?,
        genesis_id,
        height,
        &root,
        &initial.policy,
        8,
    )?;
    ensure!(
        current == *initial && approval.enabled && approval.specification_root == current.id()?,
        "initial work assignment is not active at checkpoint"
    );
    let registry = proof::verify_registry_for_rules(
        &STANDARD.decode(proofs.registry)?,
        genesis_id,
        height,
        &root,
        &current.registry_policy,
        8,
    )?;
    println!(
        "{}",
        json!({"genesis_hash":hex::encode(genesis_id),"reservation_genesis":hex::encode(app.reservations().genesis_id()),
                          "work_policy":hex::encode(&current.policy),"registry_policy":registry.policy()?.id()?})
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
            "oldest_retained_height": journal.oldest_retained_height(),
            "replay_checkpoint_height": journal.replay_checkpoint_height(),
            "retained_payload_bytes": journal.retained_payload_bytes(),
            "work_policy_enabled": app.policy_admits_new_work(),
            "current_assignments": app.reservations().current_assignments().map(|a| Ok(json!({
                "policy":hex::encode(&a.policy), "assignment":hex::encode(a.id()?), "epoch":a.epoch,
                "enabled":app.policy_admits_new_work_for(&a.policy),
            }))).collect::<Result<Vec<_>>>()?,
            "pending": pending,
        })
    );
    Ok(())
}

struct ArchiveTemporary(PathBuf);
impl Drop for ArchiveTemporary {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let mut name = self.0.as_os_str().to_owned();
            name.push(suffix);
            let _ = fs::remove_file(PathBuf::from(name));
        }
    }
}
fn archive_temporary(destination: &Path) -> Result<(ArchiveTemporary, fs::File)> {
    let parent = destination.parent().context("archive output parent")?;
    let metadata = fs::symlink_metadata(parent)?;
    ensure!(
        metadata.is_dir()
            && metadata.uid() == rustix::process::getuid().as_raw()
            && metadata.mode() & 0o077 == 0,
        "archive output directory must be private and owned by this user"
    );
    ensure!(
        fs::symlink_metadata(destination).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
        "archive output already exists or is inaccessible"
    );
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let path = parent.join(format!(".dainet-archive-{}-{nonce}", std::process::id()));
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    Ok((ArchiveTemporary(path), file))
}
fn publish_archive(temporary: &Path, destination: &Path) -> Result<()> {
    fs::File::open(temporary)?.sync_all()?;
    // Same-directory hard-link publication is atomic and never overwrites.
    fs::hard_link(temporary, destination)?;
    fs::File::open(destination.parent().context("archive output parent")?)?.sync_all()?;
    Ok(())
}
fn archive_result(summary: dainet_public_application::journal::archive::Summary) {
    println!(
        "{}",
        json!({"height":summary.height,"state_root":hex::encode(summary.root),
        "retained_from":summary.retained_from,"archive_digest":hex::encode(summary.digest),
        "scope":"local archive verified against supplied expected state; no client trust reset or public acceptance"})
    );
}
fn export_archive(genesis: &Path, database: &Path, output: &Path) -> Result<()> {
    let mut journal = journal(genesis, database)?;
    let (temporary, file) = archive_temporary(output)?;
    let mut stream = std::io::BufWriter::new(file);
    let summary = journal.export_archive(&mut stream)?;
    stream.flush()?;
    stream.get_ref().sync_all()?;
    publish_archive(&temporary.0, output)?;
    archive_result(summary);
    Ok(())
}
fn recover_archive(
    genesis: &Path,
    archive: &Path,
    height: u64,
    root: &[u8],
    output: Option<&Path>,
) -> Result<()> {
    let mut bytes = Vec::new();
    fs::File::open(genesis)?
        .take(dainet_public_application::MAX_GENESIS_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= dainet_public_application::MAX_GENESIS_BYTES,
        "archive genesis bounds"
    );
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(archive)?;
    ensure!(file.metadata()?.is_file(), "archive must be a regular file");
    let mut input = std::io::BufReader::new(file);
    let summary = if let Some(output) = output {
        let (temporary, file) = archive_temporary(output)?;
        drop(file);
        let mut journal = GovernedReferenceJournal::open(&temporary.0, &bytes, 1_073_741_824)?;
        let summary = journal.restore_archive(&mut input, height, root)?;
        journal.flush_archive_recovery()?;
        drop(journal);
        let reopened = GovernedReferenceJournal::open(&temporary.0, &bytes, 1_073_741_824)?;
        ensure!(
            reopened.state().height() == height && reopened.state().state_root() == root,
            "restored archive reopen mismatch"
        );
        reopened.flush_archive_recovery()?;
        drop(reopened);
        publish_archive(&temporary.0, output)?;
        summary
    } else {
        dainet_public_application::journal::archive::verify::<reference::Application>(
            &mut input,
            &bytes,
            height,
            root,
            1_073_741_824,
        )?
    };
    archive_result(summary);
    Ok(())
}

fn usage() -> ! {
    eprintln!("usage: dainet-public-bootstrap generate SPEC_JSON GENESIS_OUT | verify-launch GENESIS CHECKPOINT_HEIGHT CHECKPOINT_HASH < PROOFS_JSON | registry-description POLICY_JSON POLICY_PROTO | propose GENESIS JOURNAL SIGNER_KEY | vote GENESIS JOURNAL SIGNER_KEY PROPOSAL_ID | propose-assignment GENESIS JOURNAL SIGNER_KEY ASSIGNMENT_PROTO | retire GENESIS JOURNAL SIGNER_KEY | retire-policy GENESIS JOURNAL SIGNER_KEY POLICY | publish-assignment GENESIS JOURNAL ASSIGNMENT_PROTO | publish-registry GENESIS JOURNAL POLICY_PROTO | status GENESIS JOURNAL | archive-export GENESIS JOURNAL OUTPUT | archive-verify GENESIS ARCHIVE EXPECTED_HEIGHT EXPECTED_ROOT | archive-restore GENESIS ARCHIVE EXPECTED_HEIGHT EXPECTED_ROOT NEW_JOURNAL");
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
        ("verify-launch", 5) => {
            verify_launch(&PathBuf::from(string(2)?), string(3)?.parse()?, &string(4)?)
        }
        ("archive-export", 5) => export_archive(
            &PathBuf::from(string(2)?),
            &PathBuf::from(string(3)?),
            &PathBuf::from(string(4)?),
        ),
        ("archive-verify", 6) | ("archive-restore", 7) => {
            let root = hex32(
                &string(5)?,
                "independently authenticated expected state root",
            )?;
            let output = if mode == "archive-restore" {
                Some(PathBuf::from(string(6)?))
            } else {
                None
            };
            recover_archive(
                &PathBuf::from(string(2)?),
                &PathBuf::from(string(3)?),
                string(4)?.parse()?,
                &root,
                output.as_deref(),
            )
        }
        ("registry-description", 4) => {
            registry_description(&PathBuf::from(string(2)?), &PathBuf::from(string(3)?))
        }
        ("publish-registry", 5) => publish_registry(
            &PathBuf::from(string(2)?),
            &PathBuf::from(string(3)?),
            &PathBuf::from(string(4)?),
        ),
        ("generate", 4) => generate(&PathBuf::from(string(2)?), &PathBuf::from(string(3)?)),
        ("propose", 5) => command(
            &PathBuf::from(string(2)?),
            &PathBuf::from(string(3)?),
            &PathBuf::from(string(4)?),
            None,
            None,
            true,
            None,
        ),
        ("vote", 6) => command(
            &PathBuf::from(string(2)?),
            &PathBuf::from(string(3)?),
            &PathBuf::from(string(4)?),
            Some(&string(5)?),
            None,
            true,
            None,
        ),
        ("propose-assignment", 6) => command(
            &PathBuf::from(string(2)?),
            &PathBuf::from(string(3)?),
            &PathBuf::from(string(4)?),
            None,
            Some(&PathBuf::from(string(5)?)),
            true,
            None,
        ),
        ("retire", 5) => command(
            &PathBuf::from(string(2)?),
            &PathBuf::from(string(3)?),
            &PathBuf::from(string(4)?),
            None,
            None,
            false,
            None,
        ),
        ("retire-policy", 6) => command(
            &PathBuf::from(string(2)?),
            &PathBuf::from(string(3)?),
            &PathBuf::from(string(4)?),
            None,
            None,
            false,
            Some(&string(5)?),
        ),
        ("publish-assignment", 5) => publish_assignment(
            &PathBuf::from(string(2)?),
            &PathBuf::from(string(3)?),
            &PathBuf::from(string(4)?),
        ),
        ("status", 4) => status(&PathBuf::from(string(2)?), &PathBuf::from(string(3)?)),
        _ => bail!("invalid public bootstrap command; run without arguments for usage"),
    }
}
