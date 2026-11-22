use dainet_governance::{proposal_id, transaction_signing_bytes, wire as g};
use dainet_identity::Identity;
use dainet_public_application::{reference, OrderedBlock, Outcome, Transaction};
use dainet_settlement::{
    reference_funding::*,
    wire::{Allocation, Line},
};
use prost::Message;

struct RecordedApplication {
    app: reference::Application,
    inputs: Vec<Vec<u8>>,
}
impl std::ops::Deref for RecordedApplication {
    type Target = reference::Application;
    fn deref(&self) -> &Self::Target {
        &self.app
    }
}
fn block(app: &mut RecordedApplication, transactions: Vec<Vec<u8>>) -> Vec<Outcome> {
    let bytes = OrderedBlock {
        height: app.height() + 1,
        transactions,
    }
    .encode_to_vec();
    let outcomes = app.app.apply_ordered_block(&bytes).unwrap();
    app.inputs.push(bytes);
    outcomes
}

fn governance_transaction(
    app: &reference::Application,
    voters: &[Identity],
    signer: usize,
    action: g::command::Action,
) -> Vec<u8> {
    let command = g::Command {
        version: 2,
        genesis_id: app.governance().genesis_id().to_vec(),
        committee_id: app.governance().committee_id(),
        epoch: app.governance().epoch(),
        issuer: voters[signer].public_key().to_vec(),
        sequence: app
            .governance()
            .next_sequence(&voters[signer].public_key())
            .unwrap(),
        valid_from: app.height() + 1,
        valid_until: app.height() + 20,
        action: Some(action),
    };
    Transaction {
        kind: 1,
        payload: g::Transaction {
            signature: voters[signer]
                .sign(&transaction_signing_bytes(&command))
                .to_vec(),
            command: Some(command),
            candidate_consent: vec![],
        }
        .encode_to_vec(),
    }
    .encode_to_vec()
}

fn set_policy(app: &mut RecordedApplication, voters: &[Identity], revision: u64, enabled: bool) {
    set_policy_root(
        app,
        voters,
        revision,
        enabled,
        app.assignment().id().unwrap(),
    );
    assert_eq!(app.policy_admits_new_work(), enabled);
}
fn set_policy_root(
    app: &mut RecordedApplication,
    voters: &[Identity],
    revision: u64,
    enabled: bool,
    specification_root: Vec<u8>,
) {
    set_slot_policy(
        app,
        voters,
        app.assignment().policy.clone(),
        revision,
        enabled,
        specification_root,
    );
}
fn set_slot_policy(
    app: &mut RecordedApplication,
    voters: &[Identity],
    policy: Vec<u8>,
    revision: u64,
    enabled: bool,
    specification_root: Vec<u8>,
) {
    let proposal = g::Command {
        version: 2,
        genesis_id: app.governance().genesis_id().to_vec(),
        committee_id: app.governance().committee_id(),
        epoch: app.governance().epoch(),
        issuer: voters[0].public_key().to_vec(),
        sequence: app
            .governance()
            .next_sequence(&voters[0].public_key())
            .unwrap(),
        valid_from: app.height() + 1,
        valid_until: app.height() + 20,
        action: Some(g::command::Action::Propose(g::Proposal {
            change: Some(g::proposal::Change::WorkPolicy(g::WorkPolicyApproval {
                policy_id: policy,
                revision,
                specification_root,
                enabled,
            })),
        })),
    };
    let id = proposal_id(&proposal);
    let first = Transaction {
        kind: 1,
        payload: g::Transaction {
            signature: voters[0]
                .sign(&transaction_signing_bytes(&proposal))
                .to_vec(),
            command: Some(proposal),
            candidate_consent: vec![],
        }
        .encode_to_vec(),
    }
    .encode_to_vec();
    assert_eq!(block(app, vec![first]), vec![Outcome::Accepted]);
    let activation = app
        .governance()
        .proposals()
        .find(|pending| pending.id == id)
        .unwrap()
        .activation;
    let votes: Vec<_> = (0..3)
        .map(|i| {
            governance_transaction(
                app,
                voters,
                i,
                g::command::Action::Vote(g::Vote {
                    proposal_id: id.clone(),
                    approve: true,
                }),
            )
        })
        .collect();
    assert_eq!(block(app, votes), vec![Outcome::Accepted; 3]);
    while app.height() < activation {
        block(app, vec![]);
    }
}

fn funding_transaction(payer: &Identity, funding: &Funding) -> Vec<u8> {
    let signed = SignedFunding {
        funding: Some(funding.clone()),
        signature: payer.sign(&signing_bytes(funding)).to_vec(),
    }
    .encode_to_vec();
    Transaction {
        kind: 2,
        payload: Operation {
            action: Some(operation::Action::Fund(signed)),
        }
        .encode_to_vec(),
    }
    .encode_to_vec()
}

fn control_transaction(
    app: &reference::Application,
    signer: &Identity,
    funding: &Funding,
    action: u32,
    sequence: u64,
    result: Vec<u8>,
) -> Vec<u8> {
    let provider = funding
        .lines
        .iter()
        .find(|line| line.role == 1)
        .and_then(|line| line.terms.as_ref())
        .unwrap();
    let command = Control {
        genesis: app.reservations().genesis_id().to_vec(),
        issuer: signer.public_key().to_vec(),
        sequence,
        intent: funding.intent.clone(),
        action,
        work_id: provider.work_id.clone(),
        nonce: vec![55; 32],
        result,
    };
    Transaction {
        kind: 2,
        payload: Operation {
            action: Some(operation::Action::Control(SignedControl {
                signature: signer.sign(&control_signing_bytes(&command)).to_vec(),
                command: Some(command),
            })),
        }
        .encode_to_vec(),
    }
    .encode_to_vec()
}

struct Fixture {
    genesis: Vec<u8>,
    app: RecordedApplication,
    payer: Identity,
    provider: Identity,
    voters: Vec<Identity>,
    funding: Funding,
}
fn fixture(version: u32) -> Fixture {
    let payer = Identity::generate();
    let provider = Identity::generate();
    let mut reviewers: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
    let mut adjudicators: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
    reviewers.sort_by_key(Identity::public_key);
    adjudicators.sort_by_key(Identity::public_key);
    let mut voters: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
    voters.sort_by_key(Identity::public_key);
    let registry = (version >= 6).then(|| {
        dainet_registry::governed::GovernedPolicy::from_policy(&dainet_registry::Policy {
            network: "registry-rotation-test".into(),
            proposers: vec![payer.node_id()],
            validators: voters.iter().map(Identity::node_id).collect(),
            quorum: 3,
            allow_validation: true,
        })
        .unwrap()
    });
    let assignment = Assignment {
        genesis: vec![1; 32],
        policy: vec![2; 32],
        epoch: 1,
        model: vec![3; 32],
        runtime: vec![4; 32],
        suite: vec![5; 32],
        reviewers: reviewers.iter().map(|v| v.public_key().to_vec()).collect(),
        adjudicators: adjudicators
            .iter()
            .map(|v| v.public_key().to_vec())
            .collect(),
        challenge_blocks: 2,
        maximum_lifetime_blocks: 100,
        registry_policy: registry
            .as_ref()
            .map(|p| p.digest().unwrap())
            .unwrap_or_default(),
    };
    let genesis = reference::Genesis {
        registry,
        version,
        network: vec![1; 32],
        governance: Some(g::Genesis {
            version: 2,
            network: vec![1; 32],
            policy: Some(g::Policy {
                review_blocks: 1,
                voting_blocks: 2,
                activation_delay_blocks: 1,
                min_members: 4,
                max_members: 8,
            }),
            members: voters
                .iter()
                .enumerate()
                .map(|(i, voter)| g::Member {
                    operator: vec![i as u8 + 1; 32],
                    key: voter.public_key().to_vec(),
                })
                .collect(),
        }),
        reservations: Some(ReservationGenesis {
            version: (version - 1).min(8),
            assignment: Some(assignment),
            allocations: vec![Allocation {
                account: payer.public_key().to_vec(),
                amount: if version >= 5 { 1000 } else { 120 },
            }],
        }),
    }
    .encode_to_vec();
    let mut app = RecordedApplication {
        app: reference::Application::from_genesis(&genesis).unwrap(),
        inputs: vec![],
    };
    set_policy(&mut app, &voters, 1, true);

    let mut lines = Vec::new();
    for (role, payees) in [
        (1, vec![provider.public_key().to_vec()]),
        (2, app.assignment().reviewers.clone()),
        (3, app.assignment().adjudicators.clone()),
    ] {
        for payee in payees {
            lines.push(RoleLine {
                role,
                terms: Some(Line {
                    work_id: vec![(lines.len() + 1) as u8; 32],
                    payee,
                    policy: app.assignment().policy.clone(),
                    job_commitment: vec![8; 32],
                    maximum_units: if role == 1 { 32 } else { 1 },
                    price_numerator: if role == 1 { 3 } else { 2 },
                    price_denominator: 1,
                }),
            });
        }
    }
    let mut funding = Funding {
        version: 2,
        genesis: app.assignment().genesis.clone(),
        payer: payer.public_key().to_vec(),
        sequence: 1,
        intent: vec![9; 32],
        assignment: app.assignment().id().unwrap(),
        job: vec![8; 32],
        provider: provider.public_key().to_vec(),
        lines,
        maximum_debit: 112,
        provider_deadline: 20,
        review_deadline: 30,
        final_deadline: 40,
        reservation_genesis: app.reservations().genesis_id().to_vec(),
    };
    if version >= 8 {
        funding.version = 3;
        funding.intent = scoped_intent(&funding).unwrap();
        for role in &mut funding.lines {
            let line = role.terms.as_mut().unwrap();
            line.work_id = scoped_work_id(&funding.intent, role.role, &line.payee).unwrap();
        }
    }
    assert_eq!(
        block(&mut app, vec![funding_transaction(&payer, &funding)]),
        vec![Outcome::Accepted]
    );
    assert_eq!(app.reservations().reserved(&funding.intent), Some(112));

    Fixture {
        genesis,
        app,
        payer,
        provider,
        voters,
        funding,
    }
}

#[test]
fn reference_v4_commits_rules3_and_retirement_drains_existing_funded_work() {
    let Fixture {
        mut app,
        payer,
        provider,
        voters,
        mut funding,
        ..
    } = fixture(4);
    let account_proof = app.inclusion_proof(1, &payer.public_key()).unwrap();
    let genesis_id: [u8; 32] = app.genesis_id().try_into().unwrap();
    let root: [u8; 32] = app.state_root().try_into().unwrap();
    let account = reference::proof::verify_account_for_rules(
        &account_proof,
        &genesis_id,
        app.height(),
        &root,
        &payer.public_key(),
        3,
    )
    .unwrap();
    assert_eq!(account.available, 8);
    assert!(reference::proof::verify_account_for_rules(
        &account_proof,
        &genesis_id,
        app.height(),
        &root,
        &payer.public_key(),
        2,
    )
    .is_err());

    set_policy(&mut app, &voters, 2, false);
    let start = control_transaction(&app, &provider, &funding, 1, 1, vec![]);
    let result = control_transaction(&app, &provider, &funding, 3, 2, vec![41; 32]);
    assert_eq!(
        block(&mut app, vec![start, result]),
        vec![Outcome::Accepted, Outcome::Accepted]
    );
    let reservation = app
        .reservations()
        .reservations()
        .find(|(intent, _)| intent.as_slice() == funding.intent)
        .unwrap()
        .1;
    assert_eq!(reservation.starts.len(), 1);
    assert_eq!(reservation.result, vec![41; 32]);

    funding.sequence = 2;
    funding.intent = vec![10; 32];
    for role in &mut funding.lines {
        role.terms.as_mut().unwrap().work_id[0] ^= 0x40;
    }
    assert_eq!(
        block(&mut app, vec![funding_transaction(&payer, &funding)]),
        vec![Outcome::Rejected]
    );
}

fn publish(assignment: &Assignment) -> Vec<u8> {
    Transaction {
        kind: 3,
        payload: assignment.encode_to_vec(),
    }
    .encode_to_vec()
}

#[test]
fn scoped_application_retires_only_terminal_authority_and_restores_exact_roots() {
    let Fixture {
        genesis,
        mut app,
        payer,
        provider: _,
        voters,
        funding,
    } = fixture(8);
    let old = app.assignment().clone();
    let mut policy = app.registry().unwrap().clone();
    policy.quorum = 2;
    let mut next = old.clone();
    next.epoch += 1;
    next.registry_policy = policy.digest().unwrap();
    set_policy_root(&mut app, &voters, 2, true, next.id().unwrap());
    assert_eq!(
        block(&mut app, vec![publish(&next), publish_registry(&policy)]),
        vec![Outcome::Accepted; 2]
    );
    assert_eq!(app.reservations().assignments().count(), 2);
    assert_eq!(app.registries().count(), 2);
    while app.height() <= funding.final_deadline + RETIRED_HOLD_GRACE_BLOCKS {
        block(&mut app, vec![]);
    }
    assert_eq!(app.reservations().assignments().count(), 1);
    assert_eq!(app.registries().count(), 1);
    assert_eq!(app.reservations().reserved(&funding.intent), None);
    assert_eq!(
        app.reservations()
            .account(&payer.public_key())
            .unwrap()
            .available,
        1000
    );
    let root: [u8; 32] = app.state_root().try_into().unwrap();
    let id: [u8; 32] = app.genesis_id().try_into().unwrap();
    let absent = app.absence_proof(2, &funding.intent).unwrap();
    reference::proof::verify_absence_for_rules(
        &absent,
        &id,
        app.height(),
        &root,
        2,
        &funding.intent,
        7,
    )
    .unwrap();
    assert!(reference::proof::verify_absence_for_rules(
        &absent,
        &id,
        app.height(),
        &root,
        2,
        &funding.intent,
        6
    )
    .is_err());
    let restored =
        reference::Application::restore_local_checkpoint(&genesis, &app.local_checkpoint(), &root)
            .unwrap();
    assert_eq!(restored.state_root(), root);
    // A subsequent assignment can retire the last stored registry before its
    // replacement description arrives. Network scope remains pinned by genesis.
    let mut newer_policy = policy.clone();
    newer_policy.quorum = 3;
    next.epoch += 1;
    next.registry_policy = newer_policy.digest().unwrap();
    set_policy_root(&mut app, &voters, 3, true, next.id().unwrap());
    assert_eq!(
        block(&mut app, vec![publish(&next)]),
        vec![Outcome::Accepted]
    );
    assert_eq!(app.registries().count(), 0);
    let restored = reference::Application::restore_local_checkpoint(
        &genesis,
        &app.local_checkpoint(),
        &app.state_root(),
    )
    .unwrap();
    app.app = restored;
    assert_eq!(
        block(&mut app, vec![publish_registry(&newer_policy)]),
        vec![Outcome::Accepted]
    );
    assert!(app.policy_admits_new_work());
    assert_eq!(
        block(&mut app, vec![funding_transaction(&payer, &funding)]),
        vec![Outcome::Rejected]
    );
}

#[test]
fn governed_rotation_requires_exact_delayed_approval_and_preserves_old_hold_proofs() {
    let Fixture {
        mut app,
        payer,
        provider,
        voters,
        funding,
        genesis: genesis_bytes,
    } = fixture(5);
    let original = app.assignment().clone();
    let mut replacement = original.clone();
    replacement.epoch += 1;
    replacement.model = vec![81; 32];
    replacement.runtime = vec![82; 32];
    replacement.suite = vec![83; 32];
    replacement.reviewers = (0..4)
        .map(|_| Identity::generate().public_key().to_vec())
        .collect();
    replacement.adjudicators = (0..4)
        .map(|_| Identity::generate().public_key().to_vec())
        .collect();
    replacement.reviewers.sort();
    replacement.adjudicators.sort();
    replacement.challenge_blocks = 20;
    assert_eq!(
        block(&mut app, vec![publish(&replacement)]),
        vec![Outcome::Rejected]
    );
    assert_eq!(app.assignment(), &original);
    set_policy_root(&mut app, &voters, 2, true, replacement.id().unwrap());
    assert!(!app.policy_admits_new_work());
    let mut wrong = replacement.clone();
    wrong.runtime[0] ^= 1;
    assert_eq!(
        block(&mut app, vec![publish(&wrong)]),
        vec![Outcome::Rejected]
    );
    let start = control_transaction(&app, &provider, &funding, 1, 1, vec![]);
    let result = control_transaction(&app, &provider, &funding, 3, 2, vec![41; 32]);
    let mut second = funding.clone();
    second.sequence = 2;
    second.intent = vec![10; 32];
    for line in &mut second.lines {
        line.terms.as_mut().unwrap().work_id[0] ^= 0x40;
    }
    // This is independently valid unused funding, not a duplicate-sequence test.
    ValidatedFunding::verify_unsigned_decision(second.clone(), &original, app.height() + 1)
        .unwrap();
    // Funding cannot use old authority even if it precedes publication in the block.
    assert_eq!(
        block(
            &mut app,
            vec![
                funding_transaction(&payer, &second),
                start,
                publish(&replacement),
                result
            ]
        ),
        vec![
            Outcome::Rejected,
            Outcome::Accepted,
            Outcome::Accepted,
            Outcome::Accepted
        ]
    );
    assert!(app.policy_admits_new_work());
    assert_eq!(app.assignment(), &replacement);
    assert_eq!(
        app.reservations()
            .assignment_for(&original.id().unwrap())
            .unwrap(),
        &original
    );
    assert_eq!(
        block(&mut app, vec![publish(&original), publish(&replacement)]),
        vec![Outcome::Rejected; 2]
    );
    let genesis = app.genesis_id().try_into().unwrap();
    let root = app.state_root().try_into().unwrap();
    let old_proof = app.inclusion_proof(5, &original.id().unwrap()).unwrap();
    assert_eq!(
        reference::proof::verify_funded_assignment_for_rules(
            &old_proof,
            &genesis,
            app.height(),
            &root,
            &funding,
            4
        )
        .unwrap(),
        original
    );
    assert!(reference::proof::verify_assignment_for_rules(
        &old_proof,
        &genesis,
        app.height(),
        &root,
        &original.policy,
        4
    )
    .is_err());
    assert!(reference::proof::verify_funded_assignment_for_rules(
        &old_proof,
        &genesis,
        app.height(),
        &root,
        &Funding {
            assignment: replacement.id().unwrap(),
            ..funding.clone()
        },
        4
    )
    .is_err());
    assert!(reference::proof::verify_funded_assignment_for_rules(
        &old_proof,
        &genesis,
        app.height(),
        &root,
        &funding,
        3
    )
    .is_err());
    // Deadline refunds use the original funded terms after replacement.
    while app.height() < funding.final_deadline {
        block(&mut app, vec![]);
    }
    assert_eq!(app.reservations().reserved(&funding.intent), Some(0));
    assert_eq!(
        app.reservations()
            .account(&payer.public_key())
            .unwrap()
            .available,
        1000
    );
    second.provider_deadline = 60;
    second.review_deadline = 70;
    second.final_deadline = 95;
    assert_eq!(
        block(&mut app, vec![funding_transaction(&payer, &second)]),
        vec![Outcome::Rejected]
    );
    second.assignment = replacement.id().unwrap();
    let mut reviewers = replacement.reviewers.iter();
    let mut adjudicators = replacement.adjudicators.iter();
    for role in &mut second.lines {
        if role.role == 2 {
            role.terms.as_mut().unwrap().payee = reviewers.next().unwrap().clone();
        }
        if role.role == 3 {
            role.terms.as_mut().unwrap().payee = adjudicators.next().unwrap().clone();
        }
    }
    assert_eq!(
        block(&mut app, vec![funding_transaction(&payer, &second)]),
        vec![Outcome::Accepted]
    );
    assert_eq!(
        app.reservations()
            .account(&payer.public_key())
            .unwrap()
            .sequence,
        2
    );
    app.reservations().check_conservation().unwrap();
    replay(&genesis_bytes, &payer, &app);
}

#[test]
fn legacy_application_rejects_assignment_publication() {
    let mut old = fixture(4);
    let tx = publish(old.app.assignment());
    assert_eq!(block(&mut old.app, vec![tx]), vec![Outcome::Rejected]);
}

fn replay(genesis: &[u8], payer: &Identity, app: &RecordedApplication) {
    let checkpoint = app.local_checkpoint();
    let restored =
        reference::Application::restore_local_checkpoint(genesis, &checkpoint, &app.state_root())
            .unwrap();
    assert_eq!(restored.state_root(), app.state_root());
    assert_eq!(restored.local_checkpoint(), checkpoint);
    use dainet_public_application::journal::GovernedReferenceJournal;
    use std::os::unix::fs::PermissionsExt;
    let root = std::env::temp_dir().join(format!(
        "dainet-rotation-{}",
        blake3::hash(&payer.public_key()).to_hex()
    ));
    std::fs::create_dir(&root).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = root.join("application.sqlite");
    let mut journal = GovernedReferenceJournal::open(&path, genesis, 1_048_576).unwrap();
    let mut stale = GovernedReferenceJournal::open(&path, genesis, 1_048_576).unwrap();
    for input in &app.inputs {
        journal.append_ordered_block(input).unwrap();
    }
    assert!(stale.append_ordered_block(&app.inputs[0]).is_err());
    assert_eq!(journal.state().state_root(), app.state_root());
    drop(journal);
    let reopened = GovernedReferenceJournal::open(&path, genesis, 1_048_576).unwrap();
    assert_eq!(reopened.state().state_root(), app.state_root());
    assert_eq!(reopened.state().assignment(), app.assignment());
    assert_eq!(reopened.state().reservations().assignments().count(), 2);
    drop(reopened);
    drop(stale);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn checkpoint_compaction_preserves_funding_replay_sequences_and_detects_corruption() {
    use dainet_public_application::journal::GovernedReferenceJournal;
    use std::os::unix::fs::PermissionsExt;
    let Fixture {
        genesis,
        mut app,
        payer,
        funding,
        ..
    } = fixture(7);
    let folder = std::env::temp_dir().join(format!(
        "dainet-checkpoint-{}",
        blake3::hash(&payer.public_key()).to_hex()
    ));
    std::fs::create_dir(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = folder.join("journal.sqlite");
    let mut journal = GovernedReferenceJournal::open(&path, &genesis, 1_048_576).unwrap();
    for input in &app.inputs {
        journal.append_ordered_block(input).unwrap();
    }
    let mut stale = GovernedReferenceJournal::open(&path, &genesis, 1_048_576).unwrap();
    let mut floors = Vec::new();
    for _ in 0..18 {
        // Valid ordered framing with rejected transactions consumes real replay
        // storage, exercising multiple byte-boundary compactions cheaply.
        let txs = vec![vec![0; 16_000]; 8];
        assert_eq!(block(&mut app, txs), vec![Outcome::Rejected; 8]);
        let input = app.inputs.last().unwrap();
        assert_eq!(
            journal.append_ordered_block(input).unwrap(),
            vec![Outcome::Rejected; 8]
        );
        assert_eq!(journal.state().state_root(), app.state_root());
        assert!(journal.retained_payload_bytes() <= 1_048_576);
        if floors.last() != Some(&journal.oldest_retained_height()) {
            floors.push(journal.oldest_retained_height());
        }
    }
    assert!(floors.len() >= 3, "multiple real compactions required");
    assert!(stale.append_ordered_block(&app.inputs[5]).is_err());
    let floor = journal.oldest_retained_height();
    // Reopen to remove the in-memory historical-state cache.
    drop(journal);
    let mut journal = GovernedReferenceJournal::open(&path, &genesis, 1_048_576).unwrap();
    assert_eq!(journal.state().state_root(), app.state_root());
    assert_eq!(
        journal.state().reservations().reserved(&funding.intent),
        Some(112)
    );
    assert!(journal.state_at(floor - 1).is_err());
    assert_eq!(journal.state_at(floor).unwrap().height(), floor);
    let repeated = funding_transaction(&payer, &funding);
    assert_eq!(block(&mut app, vec![repeated]), vec![Outcome::Rejected]);
    assert_eq!(
        journal
            .append_ordered_block(app.inputs.last().unwrap())
            .unwrap(),
        vec![Outcome::Rejected]
    );
    assert_eq!(journal.state().state_root(), app.state_root());
    while app.height() < funding.final_deadline {
        block(&mut app, vec![]);
        journal
            .append_ordered_block(app.inputs.last().unwrap())
            .unwrap();
    }
    assert_eq!(
        journal
            .state()
            .reservations()
            .account(&payer.public_key())
            .unwrap()
            .available,
        1000
    );
    journal.state().reservations().check_conservation().unwrap();
    let mut archive = Vec::new();
    let summary = journal.export_archive(&mut archive).unwrap();
    let checked = dainet_public_application::journal::archive::verify::<reference::Application>(
        &mut archive.as_slice(),
        &genesis,
        summary.height,
        &summary.root,
        1_048_576,
    )
    .unwrap();
    assert_eq!(summary.digest, checked.digest);
    assert!(stale.export_archive(&mut Vec::new()).is_err());
    assert!(
        dainet_public_application::journal::archive::verify::<reference::Application>(
            &mut archive.as_slice(),
            &genesis,
            summary.height,
            &[99; 32],
            1_048_576
        )
        .is_err()
    );
    let restored_path = folder.join("recovered.sqlite");
    let mut recovered =
        GovernedReferenceJournal::open(&restored_path, &genesis, 1_048_576).unwrap();
    let mut corrupt = archive.clone();
    *corrupt.last_mut().unwrap() ^= 1;
    // Late checksum failure rolls back every imported row and in-memory state.
    assert!(recovered
        .restore_archive(&mut corrupt.as_slice(), summary.height, &summary.root)
        .is_err());
    assert_eq!(recovered.state().height(), 0);
    recovered
        .restore_archive(&mut archive.as_slice(), summary.height, &summary.root)
        .unwrap();
    assert_eq!(recovered.state().state_root(), summary.root);
    assert!(recovered
        .restore_archive(&mut archive.as_slice(), summary.height, &summary.root)
        .is_err());
    drop(recovered);
    let mut recovered =
        GovernedReferenceJournal::open(&restored_path, &genesis, 1_048_576).unwrap();
    assert_eq!(recovered.state().state_root(), summary.root);
    assert_eq!(
        recovered.state_at(summary.retained_from).unwrap().height(),
        summary.retained_from
    );
    let replay = OrderedBlock {
        height: summary.height + 1,
        transactions: vec![funding_transaction(&payer, &funding)],
    }
    .encode_to_vec();
    assert_eq!(
        recovered.append_ordered_block(&replay).unwrap(),
        vec![Outcome::Rejected]
    );
    drop(recovered);
    drop(journal);
    drop(stale);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute(
        "UPDATE checkpoint SET payload=zeroblob(length(payload))",
        [],
    )
    .unwrap();
    drop(db);
    assert!(GovernedReferenceJournal::open(&path, &genesis, 1_048_576).is_err());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn legacy_journal_migration_and_repeated_block_window_restart_preserve_roots() {
    use dainet_public_application::journal::GovernedReferenceJournal;
    use std::os::unix::fs::PermissionsExt;
    let Fixture {
        genesis,
        mut app,
        payer,
        ..
    } = fixture(7);
    let folder = std::env::temp_dir().join(format!(
        "dainet-checkpoint-migration-{}",
        blake3::hash(&payer.public_key()).to_hex()
    ));
    std::fs::create_dir(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = folder.join("journal.sqlite");
    let mut journal = GovernedReferenceJournal::open(&path, &genesis, 1_048_576).unwrap();
    for input in &app.inputs {
        journal.append_ordered_block(input).unwrap();
    }
    drop(journal);
    // Construct the exact legacy schema around genuinely replayed input rows.
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("DROP TABLE checkpoint; DROP TABLE archive_base; DROP TABLE archived_blocks; PRAGMA user_version=1;
        CREATE TRIGGER blocks_no_delete BEFORE DELETE ON blocks BEGIN SELECT RAISE(ABORT,'append only'); END;").unwrap();
    drop(db);
    let mut journal =
        GovernedReferenceJournal::open_retained(&path, &genesis, 1_048_576, 64).unwrap();
    assert_eq!(journal.state().state_root(), app.state_root());
    for _ in 0..160 {
        block(&mut app, vec![]);
        journal
            .append_ordered_block(app.inputs.last().unwrap())
            .unwrap();
        if app.height() % 17 == 0 {
            drop(journal);
            journal =
                GovernedReferenceJournal::open_retained(&path, &genesis, 1_048_576, 64).unwrap();
            assert_eq!(journal.state().state_root(), app.state_root());
        }
        assert!(journal.state().height() - journal.replay_checkpoint_height() <= 64);
        assert!(journal.state_at(journal.oldest_retained_height()).is_ok());
    }
    assert!(journal.oldest_retained_height() > 64);
    assert_eq!(
        journal
            .state()
            .reservations()
            .account(&payer.public_key())
            .unwrap()
            .available,
        1000
    );
    assert!(GovernedReferenceJournal::open(&path, &fixture(7).genesis, 1_048_576).is_err());
    drop(journal);
    std::fs::remove_dir_all(folder).unwrap();
}

fn publish_registry(policy: &dainet_registry::governed::GovernedPolicy) -> Vec<u8> {
    Transaction {
        kind: 4,
        payload: policy.encode_to_vec(),
    }
    .encode_to_vec()
}

fn governed_registry_rotation_case(version: u32) {
    let Fixture {
        genesis,
        mut app,
        payer,
        provider,
        voters,
        funding,
    } = fixture(version);
    let rules = version - 1;
    let old_policy = app.registry().unwrap().clone();
    let old_assignment = app.assignment().clone();
    let mut replacement_policy = old_policy.clone();
    replacement_policy.validators = (0..4)
        .map(|_| Identity::generate().public_key().to_vec())
        .collect();
    replacement_policy.validators.sort();
    replacement_policy.quorum = 2;
    let mut replacement = old_assignment.clone();
    replacement.epoch += 1;
    replacement.registry_policy = replacement_policy.digest().unwrap();
    assert_eq!(
        block(
            &mut app,
            vec![publish_registry(&replacement_policy), publish(&replacement)]
        ),
        vec![Outcome::Rejected; 2]
    );
    set_policy_root(&mut app, &voters, 2, true, replacement.id().unwrap());
    assert_eq!(
        block(&mut app, vec![publish(&replacement)]),
        vec![Outcome::Accepted]
    );
    assert!(!app.policy_admits_new_work());
    assert!(app.registry().is_none());
    let mut second = funding.clone();
    second.sequence += 1;
    second.intent = vec![71; 32];
    second.assignment = replacement.id().unwrap();
    second.provider_deadline = 40;
    second.review_deadline = 50;
    second.final_deadline = 60;
    for line in &mut second.lines {
        line.terms.as_mut().unwrap().work_id[0] += 60;
    }
    let start = control_transaction(&app, &provider, &funding, 1, 1, vec![]);
    assert_eq!(
        block(
            &mut app,
            vec![
                funding_transaction(&payer, &second),
                start,
                publish_registry(&old_policy)
            ]
        ),
        vec![Outcome::Rejected, Outcome::Accepted, Outcome::Rejected]
    );
    // Publication is applied before funding even when the payer appears first.
    assert_eq!(
        block(
            &mut app,
            vec![
                funding_transaction(&payer, &second),
                publish_registry(&replacement_policy)
            ]
        ),
        vec![Outcome::Accepted; 2]
    );
    assert!(app.policy_admits_new_work());
    assert_eq!(app.registry(), Some(&replacement_policy));
    assert!(!app.registry().unwrap().policy().unwrap().allow_validation);
    assert_eq!(
        block(&mut app, vec![publish_registry(&replacement_policy)]),
        vec![Outcome::Accepted]
    );
    assert_eq!(app.registries().count(), 2);
    let g = app.genesis_id().try_into().unwrap();
    let h = app.height();
    let root = app.state_root().try_into().unwrap();
    for policy in [&old_policy, &replacement_policy] {
        let id = policy.digest().unwrap();
        let proof = app.inclusion_proof(6, &id).unwrap();
        assert_eq!(
            reference::proof::verify_registry_for_rules(&proof, &g, h, &root, &id, rules).unwrap(),
            *policy
        );
        assert!(reference::proof::verify_registry_for_rules(&proof, &g, h, &root, &id, 4).is_err());
        let other = if policy == &old_policy {
            replacement_policy.digest().unwrap()
        } else {
            old_policy.digest().unwrap()
        };
        assert!(
            reference::proof::verify_registry_for_rules(&proof, &g, h, &root, &other, rules)
                .is_err()
        );
    }
    let historical = app.funded_assignment_proof(&funding.intent).unwrap();
    assert_eq!(
        reference::proof::verify_funded_assignment_for_rules(
            &historical,
            &g,
            h,
            &root,
            &funding,
            rules
        )
        .unwrap(),
        old_assignment
    );
    let absent = app.state_proof(1, &[123; 32]).unwrap();
    assert_eq!(
        reference::proof::verify_account_for_rules(&absent, &g, h, &root, &[123; 32], rules)
            .unwrap()
            .available,
        0
    );
    while app.height() < second.final_deadline {
        block(&mut app, vec![]);
    }
    app.reservations().check_conservation().unwrap();
    assert_eq!(
        app.reservations()
            .account(&payer.public_key())
            .unwrap()
            .available,
        1000
    );
    replay(&genesis, &payer, &app);
}

#[test]
fn registry_authority_is_versioned_and_network_scoped() {
    let mut f = fixture(6);
    let mut genesis = reference::Genesis::decode(f.genesis.as_slice()).unwrap();
    genesis.version = 5;
    genesis.reservations.as_mut().unwrap().version = 4;
    assert!(reference::Application::from_genesis(&genesis.encode_to_vec()).is_err());
    genesis.registry = None;
    assert!(reference::Application::from_genesis(&genesis.encode_to_vec()).is_err());
    genesis
        .reservations
        .as_mut()
        .unwrap()
        .assignment
        .as_mut()
        .unwrap()
        .registry_policy
        .clear();
    assert!(reference::Application::from_genesis(&genesis.encode_to_vec()).is_ok());
    let mut wrong_network = f.app.registry().unwrap().clone();
    wrong_network.network = "unrelated-network".into();
    let mut assignment = f.app.assignment().clone();
    assignment.epoch += 1;
    assignment.registry_policy = wrong_network.digest().unwrap();
    set_policy_root(&mut f.app, &f.voters, 2, true, assignment.id().unwrap());
    assert_eq!(
        block(
            &mut f.app,
            vec![publish_registry(&wrong_network), publish(&assignment)]
        ),
        vec![Outcome::Rejected, Outcome::Accepted]
    );
    assert!(!f.app.policy_admits_new_work());
    assert_eq!(f.app.registries().count(), 1);
}

#[test]
fn governed_registry_requires_current_assignment_and_preserves_policy_history() {
    governed_registry_rotation_case(6);
    governed_registry_rotation_case(7);
}

#[path = "support/catalog.rs"]
mod catalog;

#[test]
fn lifetime_totals_are_proven_at_the_exact_root_and_survive_refund_retirement_restart() {
    let Fixture {
        genesis,
        mut app,
        payer,
        funding,
        ..
    } = fixture(10);
    let key = payer.public_key();
    let proof = app.inclusion_proof(1, &key).unwrap();
    let root: [u8; 32] = app.state_root().try_into().unwrap();
    let network: [u8; 32] = app.genesis_id().try_into().unwrap();
    let proven =
        reference::proof::verify_account_for_rules(&proof, &network, app.height(), &root, &key, 8)
            .unwrap();
    let report = proven.totals.unwrap().report(proven.available).unwrap();
    assert_eq!(report.allocated, "1000");
    assert_eq!(report.reserved, "112");
    assert_eq!(report.spent, "0");
    assert!(reference::proof::verify_account_for_rules(
        &proof,
        &network,
        app.height() + 1,
        &root,
        &key,
        8
    )
    .is_err());
    assert!(reference::proof::verify_account_for_rules(
        &proof,
        &network,
        app.height(),
        &[1; 32],
        &key,
        8
    )
    .is_err());
    while app.height() <= funding.final_deadline + RETIRED_HOLD_GRACE_BLOCKS {
        block(&mut app, vec![]);
    }
    let current = app.reservations().account(&key).unwrap();
    let report = current
        .totals
        .as_ref()
        .unwrap()
        .report(current.available)
        .unwrap();
    assert_eq!(current.available, 1000);
    assert_eq!(report.refunded, "112");
    assert_eq!(report.reserved, "0");
    assert_eq!(app.reservations().reservations().count(), 0);
    let restored = reference::Application::restore_local_checkpoint(
        &genesis,
        &app.local_checkpoint(),
        &app.state_root(),
    )
    .unwrap();
    assert_eq!(restored.local_checkpoint(), app.local_checkpoint());
    let legacy = fixture(9);
    assert!(legacy
        .app
        .reservations()
        .accounts()
        .all(|a| a.totals.is_none()));
    assert!(reference::Application::restore_local_checkpoint(
        &legacy.genesis,
        &app.local_checkpoint(),
        &app.state_root()
    )
    .is_err());
}

#[test]
fn totals_application_routes_funded_starts_and_results_after_policy_retirement() {
    let Fixture {
        genesis,
        mut app,
        payer,
        provider,
        voters,
        funding,
    } = fixture(10);
    let sequence = app
        .reservations()
        .account(&provider.public_key())
        .unwrap()
        .sequence
        + 1;
    let start = control_transaction(&app, &provider, &funding, 1, sequence, vec![]);
    assert_eq!(
        block(&mut app, vec![start.clone()]),
        vec![Outcome::Accepted]
    );
    assert_eq!(block(&mut app, vec![start]), vec![Outcome::Rejected]);
    set_policy(&mut app, &voters, 2, false);
    let result = control_transaction(&app, &provider, &funding, 3, sequence + 1, vec![41; 32]);
    assert_eq!(block(&mut app, vec![result]), vec![Outcome::Accepted]);
    let account = app.reservations().account(&payer.public_key()).unwrap();
    let totals = account
        .totals
        .as_ref()
        .unwrap()
        .report(account.available)
        .unwrap();
    assert_eq!(totals.spent, "0", "a provider result alone cannot pay");
    assert_eq!(totals.reserved, "112");
    while app.height() <= funding.final_deadline + RETIRED_HOLD_GRACE_BLOCKS {
        block(&mut app, vec![]);
    }
    let account = app.reservations().account(&payer.public_key()).unwrap();
    let totals = account
        .totals
        .as_ref()
        .unwrap()
        .report(account.available)
        .unwrap();
    assert_eq!(totals.refunded, "112");
    assert_eq!(totals.spent, "0");
    assert_eq!(totals.reserved, "0");
    let mut replayed = reference::Application::from_genesis(&genesis).unwrap();
    for input in &app.inputs {
        replayed.apply_ordered_block(input).unwrap();
    }
    assert_eq!(replayed.state_root(), app.state_root());
    let restored = reference::Application::restore_local_checkpoint(
        &genesis,
        &app.local_checkpoint(),
        &app.state_root(),
    )
    .unwrap();
    assert_eq!(restored.local_checkpoint(), app.local_checkpoint());
}
