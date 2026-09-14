use dainet_governance::{transaction_signing_bytes as gov_bytes, wire as g};
use dainet_identity::Identity;
use dainet_public_application::{
    journal::Journal, Application, Genesis, OrderedBlock, Outcome, Transaction,
};
use dainet_settlement::{transaction_signing_bytes as credit_bytes, wire as s};
use prost::Message;
use std::{fs, os::unix::fs::PermissionsExt};
struct Fixture {
    keys: Vec<Identity>,
    genesis: Genesis,
}
impl Fixture {
    fn new() -> Self {
        let mut keys: Vec<_> = (0..6).map(|_| Identity::generate()).collect();
        keys.sort_by_key(Identity::public_key);
        let network = vec![7; 32];
        let governance = g::Genesis {
            version: 1,
            network: network.clone(),
            policy: Some(g::Policy {
                review_blocks: 1,
                voting_blocks: 1,
                activation_delay_blocks: 1,
                min_members: 4,
                max_members: 8,
            }),
            members: keys[..4]
                .iter()
                .enumerate()
                .map(|(i, k)| g::Member {
                    operator: vec![i as u8 + 1; 32],
                    key: k.public_key().to_vec(),
                })
                .collect(),
        };
        let settlement = s::Genesis {
            version: 1,
            network: network.clone(),
            allocations: vec![s::Allocation {
                account: keys[4].public_key().to_vec(),
                amount: 100,
            }],
            policies: vec![s::VerificationPolicy {
                id: vec![1; 32],
                work_class: 1,
                verifiers: keys[..4].iter().map(|k| k.public_key().to_vec()).collect(),
                suite: vec![2; 32],
            }],
            challenge_blocks: 2,
            maximum_hold_blocks: 100,
        };
        Self {
            keys,
            genesis: Genesis {
                version: 1,
                network,
                governance: Some(governance),
                settlement: Some(settlement),
            },
        }
    }
    fn state(&self) -> Application {
        Application::from_genesis(&self.genesis.encode_to_vec()).unwrap()
    }
    fn open(&self, app: &Application, identifier: u8, sequence: u64) -> Vec<u8> {
        let command = s::Command {
            genesis: app.settlement().genesis_id().to_vec(),
            issuer: self.keys[4].public_key().to_vec(),
            sequence,
            valid_until: 50,
            action: Some(s::command::Action::Open(s::OpenHold {
                intent: vec![identifier; 32],
                lines: vec![s::Line {
                    work_id: vec![identifier; 32],
                    payee: self.keys[5].public_key().to_vec(),
                    policy: vec![1; 32],
                    job_commitment: vec![3; 32],
                    maximum_units: 60,
                    price_numerator: 1,
                    price_denominator: 1,
                }],
                maximum_debit: 60,
                claim_deadline: 30,
                expiry: 40,
            })),
        };
        Transaction {
            kind: 2,
            payload: s::Transaction {
                signature: self.keys[4].sign(&credit_bytes(&command)).to_vec(),
                command: Some(command),
            }
            .encode_to_vec(),
        }
        .encode_to_vec()
    }
    fn gov(
        &self,
        app: &Application,
        index: usize,
        action: g::command::Action,
    ) -> (Vec<u8>, Vec<u8>) {
        let command = g::Command {
            version: 1,
            genesis_id: app.governance().genesis_id().to_vec(),
            committee_id: app.governance().committee_id(),
            epoch: app.governance().epoch(),
            issuer: self.keys[index].public_key().to_vec(),
            sequence: app
                .governance()
                .next_sequence(&self.keys[index].public_key())
                .unwrap(),
            valid_from: app.height() + 1,
            valid_until: 50,
            action: Some(action),
        };
        let id = dainet_governance::proposal_id(&command);
        (
            Transaction {
                kind: 1,
                payload: g::Transaction {
                    signature: self.keys[index].sign(&gov_bytes(&command)).to_vec(),
                    candidate_consent: vec![],
                    command: Some(command),
                }
                .encode_to_vec(),
            }
            .encode_to_vec(),
            id,
        )
    }
}
fn block(height: u64, transactions: Vec<Vec<u8>>) -> Vec<u8> {
    OrderedBlock {
        height,
        transactions,
    }
    .encode_to_vec()
}
#[test]
fn competing_spends_ordered_once_and_replay_same_atomic_root() {
    let f = Fixture::new();
    let mut app = f.state();
    let mut replay = f.state();
    let input = block(1, vec![f.open(&app, 4, 1), f.open(&app, 5, 1), vec![0]]);
    assert_eq!(
        app.apply_ordered_block(&input).unwrap(),
        vec![Outcome::Accepted, Outcome::Rejected, Outcome::Rejected]
    );
    replay.apply_ordered_block(&input).unwrap();
    assert_eq!(app.state_root(), replay.state_root());
    assert_eq!(app.governance().height(), app.settlement().height());
    assert_eq!(app.settlement().available(&f.keys[4].public_key()), 40);
    let input = block(2, vec![f.open(&app, 6, 2)]);
    assert_eq!(
        app.apply_ordered_block(&input).unwrap(),
        vec![Outcome::Rejected]
    );
    app.settlement().check_conservation().unwrap();
}
#[test]
fn complete_genesis_binds_both_component_signatures() {
    let f = Fixture::new();
    let app = f.state();
    let spend = f.open(&app, 4, 1);
    let (proposal, _) = f.gov(
        &app,
        0,
        g::command::Action::Propose(g::Proposal {
            change: Some(g::proposal::Change::Upgrade(g::Upgrade {
                release_sequence: 1,
                minimum_application_version: 1,
                artifact_root: vec![1; 32],
                specification_root: vec![2; 32],
            })),
        }),
    );
    let mut changed = f.genesis.clone();
    changed.settlement.as_mut().unwrap().allocations[0].amount = 101;
    let mut foreign = Application::from_genesis(&changed.encode_to_vec()).unwrap();
    assert_ne!(app.genesis_id(), foreign.genesis_id());
    assert_ne!(
        app.governance().genesis_id(),
        foreign.governance().genesis_id()
    );
    assert_eq!(
        foreign
            .apply_ordered_block(&block(1, vec![proposal, spend]))
            .unwrap(),
        vec![Outcome::Rejected, Outcome::Rejected]
    );
    changed.governance.as_mut().unwrap().network = vec![8; 32];
    assert!(Application::from_genesis(&changed.encode_to_vec()).is_err());
}
#[test]
fn unsupported_governed_upgrade_cannot_partially_advance_credit_state() {
    let f = Fixture::new();
    let mut app = f.state();
    let (proposal, id) = f.gov(
        &app,
        0,
        g::command::Action::Propose(g::Proposal {
            change: Some(g::proposal::Change::Upgrade(g::Upgrade {
                release_sequence: 1,
                minimum_application_version: 2,
                artifact_root: vec![1; 32],
                specification_root: vec![2; 32],
            })),
        }),
    );
    app.apply_ordered_block(&block(1, vec![proposal])).unwrap();
    let votes = (0..3)
        .map(|i| {
            f.gov(
                &app,
                i,
                g::command::Action::Vote(g::Vote {
                    proposal_id: id.clone(),
                    approve: true,
                }),
            )
            .0
        })
        .collect();
    app.apply_ordered_block(&block(2, votes)).unwrap();
    let spend = f.open(&app, 4, 1);
    app.apply_ordered_block(&block(3, vec![spend])).unwrap();
    let root = app.state_root();
    assert!(app.apply_ordered_block(&block(4, vec![])).is_err());
    assert_eq!(app.state_root(), root);
    assert_eq!(app.governance().height(), 3);
    assert_eq!(app.settlement().height(), 3);
    assert_eq!(app.settlement().available(&f.keys[4].public_key()), 40);
}
#[test]
fn separate_journal_replays_both_components_and_rejects_stale_writers() {
    let f = Fixture::new();
    let bytes = f.genesis.encode_to_vec();
    let path = std::env::temp_dir().join(format!("dainet-combined-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    let db = path.join("combined.sqlite");
    let mut journal = Journal::open(&db, &bytes, 1_048_576).unwrap();
    let mut stale = Journal::open(&db, &bytes, 1_048_576).unwrap();
    let input = block(1, vec![f.open(journal.state(), 4, 1)]);
    journal.append_ordered_block(&input).unwrap();
    let root = journal.state().state_root();
    assert!(stale.append_ordered_block(&input).is_err());
    drop(stale);
    drop(journal);
    let journal = Journal::open(&db, &bytes, 1_048_576).unwrap();
    assert_eq!(journal.state().state_root(), root);
    assert_eq!(
        journal
            .state()
            .settlement()
            .available(&f.keys[4].public_key()),
        40
    );
    assert!(dainet_governance::journal::Journal::open(
        &db,
        &f.genesis.governance.unwrap().encode_to_vec(),
        1_048_576
    )
    .is_err());
    drop(journal);
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn version_two_follows_governed_replacement_and_version_one_stays_static() {
    for version in [1, 2] {
        let mut f = Fixture::new();
        f.genesis.version = version;
        let mut app = f.state();
        let (encoded, id) = f.gov(
            &app,
            0,
            g::command::Action::Propose(g::Proposal {
                change: Some(g::proposal::Change::Membership(g::MembershipChange {
                    remove: f.keys[0].public_key().to_vec(),
                    add: Some(g::Member {
                        operator: vec![9; 32],
                        key: f.keys[5].public_key().to_vec(),
                    }),
                    evidence: vec![9; 32],
                })),
            }),
        );
        let mut outer = Transaction::decode(encoded.as_slice()).unwrap();
        let mut inner = g::Transaction::decode(outer.payload.as_slice()).unwrap();
        inner.candidate_consent = f.keys[5]
            .sign(&dainet_governance::candidate_signing_bytes(
                inner.command.as_ref().unwrap(),
            ))
            .to_vec();
        outer.payload = inner.encode_to_vec();
        assert_eq!(
            app.apply_ordered_block(&block(1, vec![outer.encode_to_vec()]))
                .unwrap(),
            vec![Outcome::Accepted]
        );
        let votes = (1..4)
            .map(|i| {
                f.gov(
                    &app,
                    i,
                    g::command::Action::Vote(g::Vote {
                        proposal_id: id.clone(),
                        approve: true,
                    }),
                )
                .0
            })
            .collect();
        assert_eq!(
            app.apply_ordered_block(&block(2, votes)).unwrap(),
            vec![Outcome::Accepted; 3]
        );
        app.apply_ordered_block(&block(3, vec![])).unwrap();
        // The payee becomes a validator at H4. Credit commands at H4 use that set.
        let spend = f.open(&app, 10, 1);
        assert_eq!(
            app.apply_ordered_block(&block(4, vec![spend])).unwrap(),
            vec![if version == 2 {
                Outcome::Rejected
            } else {
                Outcome::Accepted
            }]
        );
        assert_eq!(app.governance().epoch(), 1);
        assert_eq!(
            app.settlement().verification_epoch(),
            if version == 2 { 1 } else { 0 }
        );
    }
    let mut f = Fixture::new();
    f.genesis.version = 2;
    f.genesis.settlement.as_mut().unwrap().policies[0].verifiers = f.keys[1..5]
        .iter()
        .map(|k| k.public_key().to_vec())
        .collect();
    assert!(Application::from_genesis(&f.genesis.encode_to_vec()).is_err());
}

#[test]
fn account_and_hold_inclusion_binds_object_height_network_count_and_path() {
    use dainet_public_application::proof::{verify_account, verify_hold, Inclusion};
    let mut f = Fixture::new();
    f.genesis.version = 3;
    f.genesis.settlement.as_mut().unwrap().allocations[0].amount = 300;
    let mut app = f.state();
    for i in 1..=3 {
        let spend = f.open(&app, i as u8 + 10, i);
        assert_eq!(
            app.apply_ordered_block(&block(i, vec![spend])).unwrap(),
            vec![Outcome::Accepted]
        );
    }
    assert_eq!(app.commitment().proof_count, 5); // odd, non-power-of-two tree
    let genesis: [u8; 32] = app.genesis_id().try_into().unwrap();
    let root: [u8; 32] = app.state_root().try_into().unwrap();
    let key = f.keys[4].public_key();
    let proof = app.inclusion_proof(1, &key).unwrap();
    let account = verify_account(&proof, &genesis, 3, &root, &key).unwrap();
    assert_eq!(account.available, 120);
    assert_eq!(account.sequence, 3);
    let payee = f.keys[5].public_key();
    assert_eq!(
        verify_account(
            &app.inclusion_proof(1, &payee).unwrap(),
            &genesis,
            3,
            &root,
            &payee
        )
        .unwrap()
        .available,
        0
    );
    for id in 11..=13 {
        let bytes = app.inclusion_proof(2, &[id; 32]).unwrap();
        assert_eq!(
            verify_hold(&bytes, &genesis, 3, &root, &[id; 32])
                .unwrap()
                .remaining,
            60
        );
        assert!(verify_account(&bytes, &genesis, 3, &root, &[id; 32]).is_err());
    }
    assert!(verify_account(&proof, &genesis, 2, &root, &key).is_err());
    assert!(verify_account(&proof, &[9; 32], 3, &root, &key).is_err());
    assert!(verify_account(&proof, &genesis, 3, &root, &payee).is_err());
    let original = Inclusion::decode(proof.as_slice()).unwrap();
    for mutation in 0..6 {
        let mut p = original.clone();
        match mutation {
            0 => p.leaf.as_mut().unwrap().value.push(1),
            1 => p.siblings[0][0] ^= 1,
            2 => p.total += 1,
            3 => p.index = p.total,
            4 => {
                p.siblings.pop();
            }
            _ => p.siblings.push(vec![0; 32]),
        }
        assert!(verify_account(&p.encode_to_vec(), &genesis, 3, &root, &key).is_err());
    }
    assert!(app.inclusion_proof(1, &[99; 32]).is_err());
    let mut legacy = Fixture::new();
    for version in [1, 2] {
        legacy.genesis.version = version;
        assert!(legacy
            .state()
            .inclusion_proof(1, &legacy.keys[4].public_key())
            .is_err());
        assert!(legacy.state().commitment().proof_index.is_empty());
    }
}

#[test]
fn existing_combined_versions_reject_standalone_ordered_start_rules() {
    for version in 1..=3 {
        let mut fixture = Fixture::new();
        fixture.genesis.version = version;
        assert!(Application::from_genesis(&fixture.genesis.encode_to_vec()).is_ok());
        fixture.genesis.settlement.as_mut().unwrap().version = 2;
        assert!(Application::from_genesis(&fixture.genesis.encode_to_vec()).is_err());
    }
}

fn signed_credit(
    f: &Fixture,
    app: &Application,
    signer: usize,
    action: s::command::Action,
) -> Vec<u8> {
    let key = &f.keys[signer];
    let command = s::Command {
        genesis: app.settlement().genesis_id().to_vec(),
        issuer: key.public_key().to_vec(),
        sequence: app.settlement().next_sequence(&key.public_key()).unwrap(),
        valid_until: 50,
        action: Some(action),
    };
    Transaction {
        kind: 2,
        payload: s::Transaction {
            signature: key.sign(&credit_bytes(&command)).to_vec(),
            command: Some(command),
        }
        .encode_to_vec(),
    }
    .encode_to_vec()
}
#[test]
fn version_four_start_nonce_proof_is_exact_rule_bound_and_durable() {
    use dainet_public_application::proof::{verify_hold_for_rules, verify_started_hold, Inclusion};
    let mut f = Fixture::new();
    f.genesis.version = 4;
    assert!(Application::from_genesis(&f.genesis.encode_to_vec()).is_err());
    f.genesis.settlement.as_mut().unwrap().version = 2;
    let bytes = f.genesis.encode_to_vec();
    let path = std::env::temp_dir().join(format!("dainet-start-proof-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    let db = path.join("application.sqlite");
    let mut journal = Journal::open(&db, &bytes, 1_048_576).unwrap();
    journal
        .append_ordered_block(&block(1, vec![f.open(journal.state(), 11, 1)]))
        .unwrap();
    let hold = journal.state().settlement().hold(&[11; 32]).unwrap();
    let expected = s::Start {
        intent: vec![11; 32],
        line: hold.lines[0].terms.clone(),
        nonce: vec![44; 32],
        claim_deadline: 30,
    };
    let genesis: [u8; 32] = journal.state().genesis_id().try_into().unwrap();
    let provider = f.keys[5].public_key();
    let root: [u8; 32] = journal.state().state_root().try_into().unwrap();
    let before = journal.state().inclusion_proof(2, &[11; 32]).unwrap();
    assert!(verify_started_hold(&before, &genesis, 1, &root, &expected, &provider).is_err());
    assert!(verify_hold_for_rules(&before, &genesis, 1, &root, &[11; 32], 0).is_err());
    let start = signed_credit(
        &f,
        journal.state(),
        5,
        s::command::Action::Start(expected.clone()),
    );
    journal
        .append_ordered_block(&block(2, vec![start.clone()]))
        .unwrap();
    let root: [u8; 32] = journal.state().state_root().try_into().unwrap();
    let proof = journal.state().inclusion_proof(2, &[11; 32]).unwrap();
    assert_eq!(journal.state().commitment().settlement_rules, 2);
    assert_eq!(
        verify_started_hold(&proof, &genesis, 2, &root, &expected, &provider)
            .unwrap()
            .lines[0]
            .started
            .as_ref()
            .unwrap()
            .height,
        2
    );
    assert!(verify_started_hold(&before, &genesis, 2, &root, &expected, &provider).is_err());
    for change in 0..4 {
        let mut altered = expected.clone();
        match change {
            0 => altered.nonce[0] ^= 1,
            1 => altered.claim_deadline += 1,
            2 => altered.line.as_mut().unwrap().job_commitment[0] ^= 1,
            _ => altered.line.as_mut().unwrap().price_numerator += 1,
        }
        assert!(verify_started_hold(&proof, &genesis, 2, &root, &altered, &provider).is_err());
    }
    assert!(verify_started_hold(
        &proof,
        &genesis,
        2,
        &root,
        &expected,
        &f.keys[4].public_key()
    )
    .is_err());
    let mut altered = Inclusion::decode(proof.as_slice()).unwrap();
    altered.commitment.as_mut().unwrap().settlement_rules = 0;
    assert!(
        verify_hold_for_rules(&altered.encode_to_vec(), &genesis, 2, &root, &[11; 32], 0).is_err()
    );
    let mut altered = Inclusion::decode(proof.as_slice()).unwrap();
    let leaf = altered.leaf.as_mut().unwrap();
    let mut hold = s::HoldState::decode(leaf.value.as_slice()).unwrap();
    hold.lines[0].started.as_mut().unwrap().nonce[0] ^= 1;
    leaf.value = hold.encode_to_vec();
    assert!(verify_started_hold(
        &altered.encode_to_vec(),
        &genesis,
        2,
        &root,
        &expected,
        &provider
    )
    .is_err());
    drop(journal);
    let mut journal = Journal::open(&db, &bytes, 1_048_576).unwrap();
    assert_eq!(journal.state().state_root(), root);
    assert_eq!(
        journal
            .append_ordered_block(&block(3, vec![start]))
            .unwrap(),
        vec![Outcome::Rejected]
    );
    let cancel = signed_credit(
        &f,
        journal.state(),
        4,
        s::command::Action::Cancel(s::Cancel {
            intent: vec![11; 32],
        }),
    );
    journal
        .append_ordered_block(&block(4, vec![cancel]))
        .unwrap();
    let root: [u8; 32] = journal.state().state_root().try_into().unwrap();
    let proof = journal.state().inclusion_proof(2, &[11; 32]).unwrap();
    assert!(
        verify_started_hold(&proof, &genesis, 4, &root, &expected, &provider)
            .unwrap()
            .cancelled
    );
    for height in 5..=31 {
        journal
            .append_ordered_block(&block(height, vec![]))
            .unwrap();
    }
    let root: [u8; 32] = journal.state().state_root().try_into().unwrap();
    assert!(verify_started_hold(
        &journal.state().inclusion_proof(2, &[11; 32]).unwrap(),
        &genesis,
        31,
        &root,
        &expected,
        &provider
    )
    .is_err());
    assert_eq!(
        journal
            .state()
            .settlement()
            .available(&f.keys[4].public_key()),
        100
    );
    drop(journal);
    fs::remove_dir_all(path).unwrap();
}
