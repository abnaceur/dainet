use dainet_identity::Identity;
use dainet_public_application::journal::ReferenceReservationJournal;
use dainet_settlement::{
    reference_funding::*,
    wire::{Allocation, Line, OrderedBlock},
};
use prost::Message;
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

struct Fixture {
    root: PathBuf,
    genesis: Vec<u8>,
    payer: Identity,
    provider: Vec<u8>,
    provider_key: Identity,
    funding: Funding,
}
impl Fixture {
    fn new() -> Self {
        let payer = Identity::generate();
        let provider_key = Identity::generate();
        let provider = provider_key.public_key().to_vec();
        let mut reviewers: Vec<_> = (0..4)
            .map(|_| Identity::generate().public_key().to_vec())
            .collect();
        let mut adjudicators: Vec<_> = (0..4)
            .map(|_| Identity::generate().public_key().to_vec())
            .collect();
        reviewers.sort();
        adjudicators.sort();
        let a = Assignment {
            genesis: vec![1; 32],
            policy: vec![2; 32],
            epoch: 1,
            model: vec![3; 32],
            runtime: vec![4; 32],
            suite: vec![5; 32],
            reviewers,
            adjudicators,
            challenge_blocks: 2,
            maximum_lifetime_blocks: 100,
            registry_policy: vec![],
        };
        let genesis = ReservationGenesis {
            version: 1,
            assignment: Some(a.clone()),
            allocations: vec![Allocation {
                account: payer.public_key().to_vec(),
                amount: 100,
            }],
        }
        .encode_to_vec();
        let state = ReservationBook::from_genesis(&genesis).unwrap();
        let mut lines = Vec::new();
        for (role, keys) in [
            (1, vec![provider.clone()]),
            (2, a.reviewers.clone()),
            (3, a.adjudicators.clone()),
        ] {
            for payee in keys {
                lines.push(RoleLine {
                    role,
                    terms: Some(Line {
                        work_id: vec![(lines.len() + 1) as u8; 32],
                        payee,
                        policy: a.policy.clone(),
                        job_commitment: vec![6; 32],
                        maximum_units: 1,
                        price_numerator: 2,
                        price_denominator: 1,
                    }),
                });
            }
        }
        let funding = Funding {
            version: 1,
            genesis: a.genesis.clone(),
            payer: payer.public_key().to_vec(),
            sequence: 1,
            intent: vec![7; 32],
            assignment: a.id().unwrap(),
            job: vec![6; 32],
            provider: provider.clone(),
            lines,
            maximum_debit: 18,
            provider_deadline: 4,
            review_deadline: 6,
            final_deadline: 10,
            reservation_genesis: state.genesis_id().to_vec(),
        };
        let name = blake3::hash(&payer.public_key()).to_hex();
        let root = std::env::temp_dir().join(format!("dainet-reference-journal-{name}"));
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        Self {
            root,
            genesis,
            payer,
            provider,
            provider_key,
            funding,
        }
    }
    fn signed(&self) -> Vec<u8> {
        SignedFunding {
            funding: Some(self.funding.clone()),
            signature: self.payer.sign(&signing_bytes(&self.funding)).to_vec(),
        }
        .encode_to_vec()
    }
    fn path(&self) -> PathBuf {
        self.root.join("reservations.sqlite")
    }
    fn block(&self, height: u64, funded: bool) -> Vec<u8> {
        OrderedBlock {
            height,
            transactions: if funded { vec![self.signed()] } else { vec![] },
        }
        .encode_to_vec()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

#[test]
fn durable_reservations_survive_restart_reject_stale_writers_and_refund_once() {
    let f = Fixture::new();
    let mut j = ReferenceReservationJournal::open(&f.path(), &f.genesis, 1_048_576).unwrap();
    let mut stale = ReferenceReservationJournal::open(&f.path(), &f.genesis, 1_048_576).unwrap();
    assert!(j.append_ordered_block(&f.block(1, true)).unwrap()[0].is_ok());
    let root = j.state().state_root();
    assert!(stale.append_ordered_block(&f.block(1, true)).is_err());
    assert_eq!(stale.state().height(), 0);
    drop(stale);
    drop(j);
    let mut j = ReferenceReservationJournal::open(&f.path(), &f.genesis, 1_048_576).unwrap();
    assert_eq!(j.state().state_root(), root);
    assert_eq!(
        j.state().account(&f.payer.public_key()).unwrap().available,
        82
    );
    assert_eq!(j.state().account(&f.provider).unwrap().available, 0);
    assert!(j.append_ordered_block(&f.block(2, true)).unwrap()[0].is_err());
    for height in 3..=10 {
        j.append_ordered_block(&f.block(height, false)).unwrap();
    }
    assert_eq!(
        j.state().account(&f.payer.public_key()).unwrap().available,
        100
    );
    j.state().check_conservation().unwrap();
    let root = j.state().state_root();
    drop(j);
    let mut j = ReferenceReservationJournal::open(&f.path(), &f.genesis, 1_048_576).unwrap();
    assert_eq!(j.state().state_root(), root);
    j.append_ordered_block(&f.block(11, false)).unwrap();
    assert_eq!(
        j.state().account(&f.payer.public_key()).unwrap().available,
        100
    );
}

#[test]
fn foreign_genesis_and_corrupted_replay_fail_closed() {
    let f = Fixture::new();
    let mut j = ReferenceReservationJournal::open(&f.path(), &f.genesis, 1_048_576).unwrap();
    j.append_ordered_block(&f.block(1, true)).unwrap();
    drop(j);
    let mut foreign = ReservationGenesis::decode(f.genesis.as_slice()).unwrap();
    foreign.allocations[0].amount += 1;
    assert!(
        ReferenceReservationJournal::open(&f.path(), &foreign.encode_to_vec(), 1_048_576).is_err()
    );
    let db = rusqlite::Connection::open(f.path()).unwrap();
    assert!(db
        .execute("UPDATE blocks SET root=zeroblob(32)", [])
        .is_err());
    // Simulate storage corruption explicitly, not an accepted application action.
    db.execute_batch("DROP TRIGGER blocks_no_update; UPDATE blocks SET root=zeroblob(32)")
        .unwrap();
    drop(db);
    assert!(ReferenceReservationJournal::open(&f.path(), &f.genesis, 1_048_576).is_err());
}

#[test]
fn rejected_disk_append_preserves_memory_and_symlinks_are_refused() {
    let f = Fixture::new();
    let mut j = ReferenceReservationJournal::open(&f.path(), &f.genesis, 1_048_576).unwrap();
    let db = rusqlite::Connection::open(f.path()).unwrap();
    db.execute_batch("CREATE TRIGGER test_disk_failure BEFORE INSERT ON blocks BEGIN SELECT RAISE(ABORT,'simulated write failure'); END;").unwrap();
    let root = j.state().state_root();
    assert!(j.append_ordered_block(&f.block(1, true)).is_err());
    assert_eq!(j.state().state_root(), root);
    db.execute_batch("DROP TRIGGER test_disk_failure").unwrap();
    drop(db);
    assert!(j.append_ordered_block(&f.block(1, true)).unwrap()[0].is_ok());
    drop(j);
    let link = f.root.join("link.sqlite");
    std::os::unix::fs::symlink(f.path(), &link).unwrap();
    assert!(ReferenceReservationJournal::open(&link, &f.genesis, 1_048_576).is_err());
}

fn governed_case(version: u32) {
    use dainet_governance::{proposal_id, transaction_signing_bytes, wire as g};
    use dainet_public_application::{
        journal::GovernedReferenceJournal, reference, Outcome, Transaction,
    };
    let mut f = Fixture::new();
    let mut voters: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
    voters.sort_by_key(Identity::public_key);
    let genesis = reference::Genesis {
        registry: None,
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
                .map(|(i, k)| g::Member {
                    operator: vec![i as u8 + 1; 32],
                    key: k.public_key().to_vec(),
                })
                .collect(),
        }),
        reservations: Some({
            let mut r = ReservationGenesis::decode(f.genesis.as_slice()).unwrap();
            r.version = if version == 3 { 2 } else { 1 };
            r
        }),
    }
    .encode_to_vec();
    assert!(dainet_public_application::Application::from_genesis(&genesis).is_err());
    let mut j = GovernedReferenceJournal::open(&f.path(), &genesis, 1_048_576).unwrap();
    f.funding.genesis = j.state().assignment().genesis.clone();
    f.funding.assignment = j.state().assignment().id().unwrap();
    f.funding.reservation_genesis = j.state().reservations().genesis_id().to_vec();
    f.funding.provider_deadline = 20;
    f.funding.review_deadline = 30;
    f.funding.final_deadline = 40;
    let append = |j: &mut GovernedReferenceJournal, transactions: Vec<Vec<u8>>| {
        j.append_ordered_block(
            &dainet_public_application::OrderedBlock {
                height: j.state().height() + 1,
                transactions,
            }
            .encode_to_vec(),
        )
        .unwrap()
    };
    let funding = |f: &Fixture| {
        Transaction {
            kind: 2,
            payload: if version == 3 {
                Operation {
                    action: Some(operation::Action::Fund(f.signed())),
                }
                .encode_to_vec()
            } else {
                f.signed()
            },
        }
        .encode_to_vec()
    };
    let command =
        |j: &GovernedReferenceJournal, signer: usize, action: g::command::Action| g::Command {
            version: 2,
            genesis_id: j.state().governance().genesis_id().to_vec(),
            committee_id: j.state().governance().committee_id(),
            epoch: j.state().governance().epoch(),
            issuer: voters[signer].public_key().to_vec(),
            sequence: j
                .state()
                .governance()
                .next_sequence(&voters[signer].public_key())
                .unwrap(),
            valid_from: j.state().height() + 1,
            valid_until: j.state().height() + 20,
            action: Some(action),
        };
    let signed = |cmd: g::Command, signer: usize| {
        Transaction {
            kind: 1,
            payload: g::Transaction {
                signature: voters[signer]
                    .sign(&transaction_signing_bytes(&cmd))
                    .to_vec(),
                command: Some(cmd),
                candidate_consent: vec![],
            }
            .encode_to_vec(),
        }
        .encode_to_vec()
    };
    assert_eq!(append(&mut j, vec![funding(&f)]), vec![Outcome::Rejected]);
    assert_eq!(
        j.state()
            .reservations()
            .account(&f.payer.public_key())
            .unwrap()
            .sequence,
        0
    );
    let control = |key: &Identity, sequence, action, genesis: Vec<u8>| {
        let c = Control {
            genesis,
            issuer: key.public_key().to_vec(),
            sequence,
            intent: vec![7; 32],
            action,
            work_id: if action == 2 { vec![] } else { vec![1; 32] },
            nonce: if action == 2 { vec![] } else { vec![55; 32] },
            result: if action == 3 { vec![66; 32] } else { vec![] },
        };
        Transaction {
            kind: 2,
            payload: Operation {
                action: Some(operation::Action::Control(SignedControl {
                    signature: key.sign(&control_signing_bytes(&c)).to_vec(),
                    command: Some(c),
                })),
            }
            .encode_to_vec(),
        }
        .encode_to_vec()
    };
    for (revision, enabled) in [(1, true), (2, false)] {
        let proposal = command(
            &j,
            0,
            g::command::Action::Propose(g::Proposal {
                change: Some(g::proposal::Change::WorkPolicy(g::WorkPolicyApproval {
                    policy_id: j.state().assignment().policy.clone(),
                    revision,
                    specification_root: j.state().assignment().id().unwrap(),
                    enabled,
                })),
            }),
        );
        let id = proposal_id(&proposal);
        assert_eq!(
            append(&mut j, vec![signed(proposal, 0)]),
            vec![Outcome::Accepted]
        );
        let votes = (0..3)
            .map(|i| {
                signed(
                    command(
                        &j,
                        i,
                        g::command::Action::Vote(g::Vote {
                            proposal_id: id.clone(),
                            approve: true,
                        }),
                    ),
                    i,
                )
            })
            .collect();
        assert_eq!(append(&mut j, votes), vec![Outcome::Accepted; 3]);
        append(&mut j, vec![]);
        append(&mut j, vec![]);
        let mut transactions = vec![funding(&f)];
        let mut expected = vec![if enabled {
            Outcome::Accepted
        } else {
            Outcome::Rejected
        }];
        if version == 3 && !enabled {
            let context = j.state().reservations().genesis_id().to_vec();
            // The first transaction is retired funding. Existing funded work
            // still starts, commits its result, and cancels in exact order.
            transactions.extend([
                control(&f.provider_key, 1, 1, context.clone()),
                control(&f.provider_key, 2, 3, context.clone()),
                funding(&f),
                control(&f.payer, 2, 2, context.clone()),
                control(&f.provider_key, 1, 1, context),
            ]);
            expected.extend([
                Outcome::Accepted,
                Outcome::Accepted,
                Outcome::Rejected,
                Outcome::Accepted,
                Outcome::Rejected,
            ]);
        }
        assert_eq!(append(&mut j, transactions), expected);
        assert_eq!(j.state().policy_admits_new_work(), enabled);
        if enabled {
            f.funding.sequence = 2;
            f.funding.intent = vec![22; 32];
            for role in &mut f.funding.lines {
                role.terms.as_mut().unwrap().work_id[0] += 40;
            }
        }
    }
    assert_eq!(
        j.state()
            .reservations()
            .account(&f.payer.public_key())
            .unwrap()
            .available,
        82
    );
    if version == 2 {
        use dainet_public_application::reference::proof as proofs;
        let a = j.state();
        let genesis: [u8; 32] = a.genesis_id().try_into().unwrap();
        let root: [u8; 32] = a.state_root().try_into().unwrap();
        let key = f.payer.public_key();
        let bytes = a.inclusion_proof(1, &key).unwrap();
        assert_eq!(
            proofs::verify_account(&bytes, &genesis, a.height(), &root, &key)
                .unwrap()
                .available,
            82
        );
        assert!(proofs::verify_account(&bytes, &genesis, a.height() + 1, &root, &key).is_err());
        assert!(proofs::verify_account(&bytes, &[99; 32], a.height(), &root, &key).is_err());
        assert!(proofs::verify_account(&bytes, &genesis, a.height(), &[99; 32], &key).is_err());
        assert!(proofs::verify_account(&bytes, &genesis, a.height(), &root, &[99; 32]).is_err());
        assert!(dainet_public_application::proof::verify_account(
            &bytes,
            &genesis,
            a.height(),
            &root,
            &key
        )
        .is_err());
        let mut altered = bytes;
        *altered.last_mut().unwrap() ^= 1;
        assert!(proofs::verify_account(&altered, &genesis, a.height(), &root, &key).is_err());
        assert!(proofs::verify_account(
            &vec![0; proofs::MAX_PROOF + 1],
            &genesis,
            a.height(),
            &root,
            &key
        )
        .is_err());
        let intent = [7; 32];
        let bytes = a.inclusion_proof(2, &intent).unwrap();
        assert_eq!(
            proofs::verify_reservation(&bytes, &genesis, a.height(), &root, &intent)
                .unwrap()
                .remaining,
            18
        );
        let policy = &a.assignment().policy;
        let bytes = a.inclusion_proof(3, policy).unwrap();
        assert!(
            !proofs::verify_policy(&bytes, &genesis, a.height(), &root, policy)
                .unwrap()
                .enabled
        );
        let bytes = a.inclusion_proof(4, policy).unwrap();
        assert_eq!(
            proofs::verify_assignment(&bytes, &genesis, a.height(), &root, policy).unwrap(),
            *a.assignment()
        );
        assert!(a.inclusion_proof(2, &[99; 32]).is_err());
    } else if version == 3 {
        let a = j.state();
        let reservation = a
            .reservations()
            .reservations()
            .find(|(id, _)| id.as_slice() == [7; 32])
            .unwrap()
            .1;
        assert!(reservation.cancelled);
        assert_eq!(reservation.starts.len(), 1);
        assert_eq!(reservation.result, vec![66; 32]);
        // Rules-1 clients must not reinterpret the new execution controls.
        let proof = a.inclusion_proof(1, &f.payer.public_key()).unwrap();
        assert!(dainet_public_application::reference::proof::verify_account(
            &proof,
            &a.genesis_id().try_into().unwrap(),
            a.height(),
            &a.state_root().try_into().unwrap(),
            &f.payer.public_key()
        )
        .is_err());
    } else {
        assert!(j.state().inclusion_proof(1, &f.payer.public_key()).is_err());
    }
    let root = j.state().state_root();
    drop(j);
    let mut j = GovernedReferenceJournal::open(&f.path(), &genesis, 1_048_576).unwrap();
    assert_eq!(root, j.state().state_root());
    assert!(!j.state().policy_admits_new_work());
    while j.state().height() < 40 {
        append(&mut j, vec![]);
    }
    assert_eq!(
        j.state()
            .reservations()
            .account(&f.payer.public_key())
            .unwrap()
            .available,
        100
    );
    j.state().reservations().check_conservation().unwrap();
}

#[test]
fn governed_policy_gates_funding_and_retirement_survives_replay() {
    governed_case(1);
}
#[test]
fn reference_v2_proofs_bind_objects_state_and_rules() {
    governed_case(2);
}

#[test]
fn reference_v3_retirement_drains_funded_controls_and_preserves_replay() {
    governed_case(3);
}
