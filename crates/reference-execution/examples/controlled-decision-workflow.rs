//! Controlled cryptographic settlement workflow. This deliberately separates
//! process/authorization/restart coverage from installed ML-runtime coverage and
//! is not independent-operator, Internet, or production evidence.
use anyhow::{ensure, Context, Result};
use dainet_identity::Identity;
use dainet_public_application::{journal::ReferenceReservationJournal, Transaction};
use dainet_settlement::{
    reference_funding::{
        control_signing_bytes, decision_vote_signing_bytes, operation, signing_bytes,
        validate_decision_fragment, Assignment, Control, Decision, DecisionCertificate,
        DecisionVote, Funding, Operation, Reservation, ReservationGenesis, RoleLine, SignedControl,
        SignedFunding,
    },
    wire::{Allocation, Line, OrderedBlock},
};
use prost::Message;
use std::{
    env, fs,
    io::{Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
};

struct Key {
    path: PathBuf,
    public: Vec<u8>,
}

struct Fixture {
    directory: PathBuf,
    genesis: Vec<u8>,
    journal: ReferenceReservationJournal,
    assignment: Assignment,
    funding: Funding,
    payer: Key,
    provider: Key,
    reviewers: Vec<Key>,
    adjudicators: Vec<Key>,
}

fn read_canonical<M: Message + Default>(path: &Path, maximum: usize, label: &str) -> Result<M> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() <= maximum as u64,
        "invalid {label} file"
    );
    let mut bytes = Vec::new();
    Read::by_ref(&mut file)
        .take(maximum as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(!bytes.is_empty() && bytes.len() <= maximum, "{label} size");
    let value = M::decode(bytes.as_slice()).with_context(|| format!("decode {label}"))?;
    ensure!(value.encode_to_vec() == bytes, "noncanonical {label}");
    Ok(value)
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

fn actor(args: &[String]) -> Result<()> {
    ensure!(
        args.len() == 11,
        "actor KEY ASSIGNMENT RESERVATION PHASE HEIGHT WORK_ID START_NONCE DECISION OUTPUT"
    );
    let signer = Identity::load(Path::new(&args[2]))?;
    let assignment: Assignment = read_canonical(Path::new(&args[3]), 48_000, "assignment")?;
    let reservation: Reservation = read_canonical(Path::new(&args[4]), 131_072, "reservation")?;
    let phase: u32 = args[5].parse()?;
    let height: u64 = args[6].parse()?;
    let work_id = hex::decode(&args[7])?;
    let start_nonce = hex::decode(&args[8])?;
    let decision: Decision = read_canonical(Path::new(&args[9]), 8192, "decision")?;
    ensure!(
        work_id.len() == 32 && start_nonce.len() == 32,
        "actor scope"
    );
    let fragment = DecisionCertificate {
        votes: vec![DecisionVote {
            key: signer.public_key().to_vec(),
            work_id: work_id.clone(),
            start_nonce: start_nonce.clone(),
            signature: signer
                .sign(&decision_vote_signing_bytes(
                    &decision,
                    &work_id,
                    &start_nonce,
                ))
                .to_vec(),
        }],
        decision: Some(decision),
    };
    validate_decision_fragment(&assignment, &reservation, phase, height, &fragment)?;
    write_new(Path::new(&args[10]), &fragment.encode_to_vec())
}

fn create_key(directory: &Path, name: &str) -> Result<Key> {
    let path = directory.join(format!("{name}.key"));
    let identity = Identity::load_or_create(&path)?;
    Ok(Key {
        path,
        public: identity.public_key().to_vec(),
    })
}

fn private_directory(label: &str) -> Result<PathBuf> {
    let suffix = hex::encode(&Identity::generate().public_key()[..8]);
    let path = env::temp_dir().join(format!("dainet-{label}-{suffix}"));
    fs::create_dir(&path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
    Ok(path)
}

fn fixture(label: &str) -> Result<Fixture> {
    let directory = private_directory(label)?;
    let payer = create_key(&directory, "payer")?;
    let provider = create_key(&directory, "provider")?;
    let mut reviewers = (0..4)
        .map(|index| create_key(&directory, &format!("reviewer-{index}")))
        .collect::<Result<Vec<_>>>()?;
    let mut adjudicators = (0..4)
        .map(|index| create_key(&directory, &format!("adjudicator-{index}")))
        .collect::<Result<Vec<_>>>()?;
    reviewers.sort_by(|left, right| left.public.cmp(&right.public));
    adjudicators.sort_by(|left, right| left.public.cmp(&right.public));
    let assignment = Assignment {
        genesis: vec![1; 32],
        policy: vec![2; 32],
        epoch: 1,
        model: vec![3; 32],
        runtime: vec![4; 32],
        suite: vec![5; 32],
        reviewers: reviewers.iter().map(|key| key.public.clone()).collect(),
        adjudicators: adjudicators.iter().map(|key| key.public.clone()).collect(),
        challenge_blocks: 2,
        maximum_lifetime_blocks: 100,
        registry_policy: vec![],
    };
    let genesis = ReservationGenesis {
        version: 3,
        assignment: Some(assignment.clone()),
        allocations: vec![Allocation {
            account: payer.public.clone(),
            amount: 120,
        }],
    }
    .encode_to_vec();
    let journal_path = directory.join("reservations.sqlite");
    let journal = ReferenceReservationJournal::open(&journal_path, &genesis, 8 * 1024 * 1024)?;
    let mut lines = Vec::new();
    for (role, members) in [
        (1, vec![provider.public.clone()]),
        (2, reviewers.iter().map(|key| key.public.clone()).collect()),
        (
            3,
            adjudicators.iter().map(|key| key.public.clone()).collect(),
        ),
    ] {
        for payee in members {
            let mut work_id = vec![(lines.len() + 1) as u8; 32];
            work_id[0] = role as u8;
            lines.push(RoleLine {
                role,
                terms: Some(Line {
                    work_id,
                    payee,
                    policy: assignment.policy.clone(),
                    job_commitment: vec![8; 32],
                    maximum_units: if role == 1 { 32 } else { 1 },
                    price_numerator: if role == 1 { 3 } else { 2 },
                    price_denominator: 1,
                }),
            });
        }
    }
    lines.sort_by(|left, right| {
        let left_terms = left.terms.as_ref().expect("constructed");
        let right_terms = right.terms.as_ref().expect("constructed");
        (left.role, &left_terms.payee).cmp(&(right.role, &right_terms.payee))
    });
    let funding = Funding {
        version: 2,
        genesis: assignment.genesis.clone(),
        payer: payer.public.clone(),
        sequence: 1,
        intent: blake3::derive_key("dainet/controlled-decision-intent/v1", label.as_bytes())
            .to_vec(),
        assignment: assignment.id()?,
        job: vec![8; 32],
        provider: provider.public.clone(),
        lines,
        maximum_debit: 112,
        provider_deadline: 20,
        review_deadline: 30,
        final_deadline: 40,
        reservation_genesis: journal.state().genesis_id().to_vec(),
    };
    Ok(Fixture {
        directory,
        genesis,
        journal,
        assignment,
        funding,
        payer,
        provider,
        reviewers,
        adjudicators,
    })
}

fn append(fixture: &mut Fixture, transactions: Vec<Vec<u8>>) -> Result<Vec<Result<()>>> {
    let block = OrderedBlock {
        height: fixture.journal.state().height() + 1,
        transactions,
    }
    .encode_to_vec();
    fixture.journal.append_ordered_block(&block)
}

fn accepted(results: Vec<Result<()>>) -> Result<()> {
    for result in results {
        result?;
    }
    Ok(())
}

fn fund(fixture: &mut Fixture) -> Result<()> {
    let payer = Identity::load(&fixture.payer.path)?;
    let signed = SignedFunding {
        funding: Some(fixture.funding.clone()),
        signature: payer.sign(&signing_bytes(&fixture.funding)).to_vec(),
    };
    accepted(append(
        fixture,
        vec![Operation {
            action: Some(operation::Action::Fund(signed.encode_to_vec())),
        }
        .encode_to_vec()],
    )?)
}

fn line_for(fixture: &Fixture, key: &[u8], role: u32) -> Result<Line> {
    fixture
        .funding
        .lines
        .iter()
        .find(|entry| {
            entry.role == role && entry.terms.as_ref().is_some_and(|line| line.payee == key)
        })
        .and_then(|entry| entry.terms.clone())
        .context("missing funded role line")
}

fn nonce(work_id: &[u8]) -> Vec<u8> {
    blake3::derive_key("dainet/controlled-role-start/v1", work_id).to_vec()
}

fn control(
    fixture: &Fixture,
    key: &Key,
    role: u32,
    action: u32,
    result: Vec<u8>,
) -> Result<Vec<u8>> {
    let identity = Identity::load(&key.path)?;
    let (work_id, start_nonce) = if matches!(action, 2 | 4) {
        (Vec::new(), Vec::new())
    } else {
        let line = line_for(fixture, &key.public, role)?;
        (line.work_id.clone(), nonce(&line.work_id))
    };
    let command = Control {
        genesis: fixture.journal.state().genesis_id().to_vec(),
        issuer: key.public.clone(),
        sequence: fixture
            .journal
            .state()
            .account(&key.public)
            .context("missing participant account")?
            .sequence
            + 1,
        intent: fixture.funding.intent.clone(),
        action,
        work_id,
        nonce: start_nonce,
        result,
    };
    Ok(Operation {
        action: Some(operation::Action::Control(SignedControl {
            signature: identity.sign(&control_signing_bytes(&command)).to_vec(),
            command: Some(command),
        })),
    }
    .encode_to_vec())
}

fn reservation(fixture: &Fixture) -> Result<Reservation> {
    fixture
        .journal
        .state()
        .reservations()
        .find(|(intent, _)| *intent == &fixture.funding.intent)
        .map(|(_, reservation)| reservation.clone())
        .context("missing reservation")
}

fn prepare_review(fixture: &mut Fixture, provider_result: Vec<u8>) -> Result<()> {
    fund(fixture)?;
    accepted(append(
        fixture,
        vec![control(fixture, &fixture.provider, 1, 1, Vec::new())?],
    )?)?;
    accepted(append(
        fixture,
        vec![control(fixture, &fixture.provider, 1, 3, provider_result)?],
    )?)?;
    let starts = fixture
        .reviewers
        .iter()
        .take(4)
        .map(|key| control(fixture, key, 2, 1, Vec::new()))
        .collect::<Result<Vec<_>>>()?;
    accepted(append(fixture, starts)?)
}

fn decision(fixture: &Fixture, phase: u32, accepted: bool) -> Result<Decision> {
    let reservation = reservation(fixture)?;
    let provider = line_for(fixture, &fixture.provider.public, 1)?;
    let provider_start = reservation
        .starts
        .iter()
        .find(|start| start.work_id == provider.work_id)
        .context("missing provider start")?;
    let expected_result = if accepted {
        reservation.result.clone()
    } else {
        blake3::derive_key(
            "dainet/controlled-independent-result/v1",
            &reservation.result,
        )
        .to_vec()
    };
    Ok(Decision {
        version: 1,
        phase,
        genesis: fixture.journal.state().genesis_id().to_vec(),
        intent: fixture.funding.intent.clone(),
        assignment: fixture.funding.assignment.clone(),
        assignment_epoch: fixture.assignment.epoch,
        job: fixture.funding.job.clone(),
        suite: fixture.assignment.suite.clone(),
        provider_work_id: provider.work_id,
        provider_start_nonce: provider_start.nonce.clone(),
        provider_result: reservation.result,
        expected_result,
        accepted,
        provider_units: if accepted { 32 } else { 0 },
        challenge: if phase == 2 {
            reservation.challenge
        } else {
            Vec::new()
        },
    })
}

fn tool(name: &str) -> Result<PathBuf> {
    if let Some(directory) = env::var_os("DAINET_OPERATOR_DIR") {
        let path = PathBuf::from(directory).join(name);
        let metadata = fs::symlink_metadata(&path)?;
        ensure!(
            metadata.is_file()
                && metadata.permissions().mode() & 0o111 != 0
                && !metadata.file_type().is_symlink(),
            "invalid packaged operator tool {}",
            path.display()
        );
        return Ok(path);
    }
    let current = env::current_exe()?;
    let debug = current
        .parent()
        .and_then(Path::parent)
        .context("example executable directory")?;
    let path = debug.join(name);
    ensure!(
        path.is_file(),
        "missing tool {}; build --bins first",
        path.display()
    );
    Ok(path)
}

fn run_status(command: &mut Command, expect_success: bool, label: &str) -> Result<()> {
    let output = command.output()?;
    ensure!(
        output.stdout.len() + output.stderr.len() <= 65_536,
        "oversized {label} output"
    );
    ensure!(
        output.status.success() == expect_success,
        "unexpected {label} status {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    ensure!(
        expect_success || !output.stderr.is_empty(),
        "silent {label} rejection"
    );
    Ok(())
}

fn fragments(
    fixture: &Fixture,
    phase: u32,
    decision: &Decision,
    count: usize,
) -> Result<Vec<PathBuf>> {
    let assignment_path = fixture
        .directory
        .join(format!("assignment-{phase}-{}.pb", decision.accepted));
    let reservation_path = fixture
        .directory
        .join(format!("reservation-{phase}-{}.pb", decision.accepted));
    let decision_path = fixture
        .directory
        .join(format!("decision-{phase}-{}.pb", decision.accepted));
    write_new(&assignment_path, &fixture.assignment.encode_to_vec())?;
    write_new(&reservation_path, &reservation(fixture)?.encode_to_vec())?;
    write_new(&decision_path, &decision.encode_to_vec())?;
    let members = if phase == 1 {
        &fixture.reviewers
    } else {
        &fixture.adjudicators
    };
    let role = if phase == 1 { 2 } else { 3 };
    let current = env::current_exe()?;
    let mut outputs = Vec::new();
    for (index, key) in members.iter().take(count).enumerate() {
        let line = line_for(fixture, &key.public, role)?;
        let output = fixture
            .directory
            .join(format!("fragment-{phase}-{}-{index}.pb", decision.accepted));
        run_status(
            Command::new(&current).args([
                "actor",
                key.path.to_str().context("key path")?,
                assignment_path.to_str().context("assignment path")?,
                reservation_path.to_str().context("reservation path")?,
                &phase.to_string(),
                &fixture.journal.state().height().to_string(),
                &hex::encode(&line.work_id),
                &hex::encode(nonce(&line.work_id)),
                decision_path.to_str().context("decision path")?,
                output.to_str().context("output path")?,
            ]),
            true,
            "decision actor",
        )?;
        outputs.push(output);
    }
    Ok(outputs)
}

fn aggregate(
    fixture: &Fixture,
    phase: u32,
    fragments: &[PathBuf],
    suffix: &str,
    expect_success: bool,
) -> Result<PathBuf> {
    let assignment = fixture
        .directory
        .join(format!("aggregate-assignment-{suffix}.pb"));
    let reservation_path = fixture
        .directory
        .join(format!("aggregate-reservation-{suffix}.pb"));
    let output = fixture.directory.join(format!("certificate-{suffix}.pb"));
    write_new(&assignment, &fixture.assignment.encode_to_vec())?;
    write_new(&reservation_path, &reservation(fixture)?.encode_to_vec())?;
    let binary = tool(if phase == 1 {
        "dainet-reference-aggregate"
    } else {
        "dainet-reference-adjudicate-aggregate"
    })?;
    let mut command = Command::new(binary);
    command
        .arg(&assignment)
        .arg(&reservation_path)
        .arg(fixture.journal.state().height().to_string())
        .arg(&output)
        .args(fragments);
    run_status(&mut command, expect_success, "aggregation")?;
    ensure!(
        output.exists() == expect_success,
        "aggregation output policy"
    );
    Ok(output)
}

fn submit_certificate(
    fixture: &mut Fixture,
    phase: u32,
    certificate: &Path,
    suffix: &str,
) -> Result<()> {
    let transaction = fixture.directory.join(format!("transaction-{suffix}.pb"));
    let binary = tool(if phase == 1 {
        "dainet-reference-review-transaction"
    } else {
        "dainet-reference-adjudicate-transaction"
    })?;
    run_status(
        Command::new(binary).arg(certificate).arg(&transaction),
        true,
        "transaction build",
    )?;
    let application: Transaction = read_canonical(&transaction, 16_400, "application transaction")?;
    ensure!(application.kind == 2, "unexpected transaction kind");
    accepted(append(fixture, vec![application.payload])?)
}

fn restart(fixture: &mut Fixture) -> Result<()> {
    let path = fixture.directory.join("reservations.sqlite");
    let reopened = ReferenceReservationJournal::open(&path, &fixture.genesis, 8 * 1024 * 1024)?;
    fixture.journal = reopened;
    fixture.journal.state().check_conservation()
}

fn advance_to(fixture: &mut Fixture, height: u64) -> Result<()> {
    while fixture.journal.state().height() < height {
        accepted(append(fixture, Vec::new())?)?;
    }
    Ok(())
}

fn accepted_review() -> Result<()> {
    let mut fixture = fixture("decision-accept")?;
    prepare_review(&mut fixture, vec![41; 32])?;
    restart(&mut fixture)?;
    let accepted_decision = decision(&fixture, 1, true)?;
    let mut votes = fragments(&fixture, 1, &accepted_decision, 4)?;
    aggregate(&fixture, 1, &votes[..2], "minority", false)?;
    let conflicting = decision(&fixture, 1, false)?;
    let conflicting_vote = fragments(&fixture, 1, &conflicting, 4)?;
    let mut disagreement = votes[..3].to_vec();
    disagreement.push(conflicting_vote[3].clone());
    aggregate(&fixture, 1, &disagreement, "disagreement", false)?;
    let malformed = fixture.directory.join("fragment-malformed.pb");
    let mut bytes = fs::read(&votes[3])?;
    *bytes.last_mut().context("empty fragment")? ^= 1;
    write_new(&malformed, &bytes)?;
    let noisy = vec![votes[0].clone(), votes[1].clone(), malformed];
    aggregate(&fixture, 1, &noisy, "malformed", false)?;
    votes.truncate(3);
    let certificate = aggregate(&fixture, 1, &votes, "accept", true)?;
    submit_certificate(&mut fixture, 1, &certificate, "accept")?;
    restart(&mut fixture)?;
    advance_to(&mut fixture, 8)?;
    ensure!(
        fixture.journal.state().reserved(&fixture.funding.intent) == Some(0),
        "accept not settled"
    );
    ensure!(
        fixture
            .journal
            .state()
            .account(&fixture.provider.public)
            .context("provider")?
            .available
            == 96,
        "provider payout"
    );
    fs::remove_dir_all(&fixture.directory)?;
    Ok(())
}

fn rejected_review() -> Result<()> {
    let mut fixture = fixture("decision-reject")?;
    prepare_review(&mut fixture, vec![41; 32])?;
    let decision = decision(&fixture, 1, false)?;
    let votes = fragments(&fixture, 1, &decision, 3)?;
    let certificate = aggregate(&fixture, 1, &votes, "reject", true)?;
    submit_certificate(&mut fixture, 1, &certificate, "reject")?;
    restart(&mut fixture)?;
    advance_to(&mut fixture, 8)?;
    ensure!(
        fixture.journal.state().reserved(&fixture.funding.intent) == Some(0),
        "reject not settled"
    );
    ensure!(
        fixture
            .journal
            .state()
            .account(&fixture.provider.public)
            .context("provider")?
            .available
            == 0,
        "rejected provider paid"
    );
    fs::remove_dir_all(&fixture.directory)?;
    Ok(())
}

fn adjudication() -> Result<()> {
    let mut fixture = fixture("decision-adjudicate")?;
    prepare_review(&mut fixture, vec![41; 32])?;
    let review = decision(&fixture, 1, true)?;
    let review_votes = fragments(&fixture, 1, &review, 3)?;
    let review_certificate = aggregate(&fixture, 1, &review_votes, "challenge-review", true)?;
    submit_certificate(&mut fixture, 1, &review_certificate, "challenge-review")?;
    let challenge = control(
        &fixture,
        &fixture.payer,
        0,
        4,
        blake3::derive_key("dainet/controlled-challenge/v1", b"challenge").to_vec(),
    )?;
    accepted(append(&mut fixture, vec![challenge])?)?;
    let starts = fixture
        .adjudicators
        .iter()
        .take(3)
        .map(|key| control(&fixture, key, 3, 1, Vec::new()))
        .collect::<Result<Vec<_>>>()?;
    accepted(append(&mut fixture, starts)?)?;
    restart(&mut fixture)?;
    let adjudication = decision(&fixture, 2, false)?;
    let votes = fragments(&fixture, 2, &adjudication, 3)?;
    let certificate = aggregate(&fixture, 2, &votes, "adjudication", true)?;
    submit_certificate(&mut fixture, 2, &certificate, "adjudication")?;
    restart(&mut fixture)?;
    let settle = reservation(&fixture)?.settle_at;
    advance_to(&mut fixture, settle)?;
    ensure!(
        fixture.journal.state().reserved(&fixture.funding.intent) == Some(0),
        "adjudication not settled"
    );
    ensure!(
        fixture
            .journal
            .state()
            .account(&fixture.provider.public)
            .context("provider")?
            .available
            == 0,
        "adjudication paid rejected provider"
    );
    fs::remove_dir_all(&fixture.directory)?;
    Ok(())
}

fn provider_equivocation() -> Result<()> {
    let mut fixture = fixture("decision-equivocation")?;
    fund(&mut fixture)?;
    let start = control(&fixture, &fixture.provider, 1, 1, Vec::new())?;
    accepted(append(&mut fixture, vec![start])?)?;
    let result = control(&fixture, &fixture.provider, 1, 3, vec![41; 32])?;
    accepted(append(&mut fixture, vec![result])?)?;
    let conflict = control(&fixture, &fixture.provider, 1, 3, vec![42; 32])?;
    accepted(append(&mut fixture, vec![conflict])?)?;
    restart(&mut fixture)?;
    let attempted = control(&fixture, &fixture.reviewers[0], 2, 1, Vec::new())?;
    let results = append(&mut fixture, vec![attempted])?;
    ensure!(
        results.len() == 1 && results[0].is_err(),
        "equivocation allowed review start"
    );
    let final_deadline = fixture.funding.final_deadline;
    advance_to(&mut fixture, final_deadline)?;
    restart(&mut fixture)?;
    ensure!(
        fixture.journal.state().reserved(&fixture.funding.intent) == Some(0),
        "equivocation did not refund"
    );
    ensure!(
        fixture
            .journal
            .state()
            .account(&fixture.payer.public)
            .context("payer")?
            .available
            == 120,
        "equivocation refund mismatch"
    );
    fs::remove_dir_all(&fixture.directory)?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    if args.get(1).is_some_and(|argument| argument == "actor") {
        return actor(&args);
    }
    ensure!(args.len() == 1, "usage: controlled-decision-workflow");
    for binary in [
        "dainet-reference-aggregate",
        "dainet-reference-review-transaction",
        "dainet-reference-adjudicate-aggregate",
        "dainet-reference-adjudicate-transaction",
    ] {
        tool(binary)?;
    }
    accepted_review()?;
    rejected_review()?;
    adjudication()?;
    provider_equivocation()?;
    println!("CONTROLLED_MULTIPROCESS_ACCEPT_REJECT_ADJUDICATION_RESTART_EQUIVOCATION_PASS");
    println!("scope=local cryptographic/application workflow; no ML execution, independent operators, Internet, production, or external acceptance");
    Ok(())
}
