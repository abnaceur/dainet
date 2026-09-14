use dainet_governance::{
    candidate_signing_bytes,
    journal::Journal,
    proposal_id, transaction_signing_bytes,
    wire::{command::Action, proposal::Change, *},
    Event, Governance,
};
use dainet_identity::Identity;
use prost::Message;
use std::{fs, os::unix::fs::PermissionsExt};

struct Fixture {
    keys: Vec<Identity>,
    genesis: Vec<u8>,
    state: Governance,
}
impl Fixture {
    fn new() -> Self {
        let mut keys: Vec<_> = (0..6).map(|_| Identity::generate()).collect();
        keys.sort_by_key(Identity::public_key);
        let genesis = Genesis {
            version: 1,
            network: vec![7; 32],
            policy: Some(Policy {
                review_blocks: 2,
                voting_blocks: 3,
                activation_delay_blocks: 2,
                min_members: 4,
                max_members: 8,
            }),
            members: keys[..4]
                .iter()
                .enumerate()
                .map(|(i, key)| Member {
                    operator: vec![i as u8 + 1; 32],
                    key: key.public_key().to_vec(),
                })
                .collect(),
        }
        .encode_to_vec();
        let state = Governance::from_genesis(&genesis).unwrap();
        Self {
            keys,
            genesis,
            state,
        }
    }
    fn command(&self, signer: usize, action: Action) -> Command {
        Command {
            version: Genesis::decode(self.genesis.as_slice()).unwrap().version,
            genesis_id: self.state.genesis_id().to_vec(),
            committee_id: self.state.committee_id(),
            epoch: self.state.epoch(),
            issuer: self.keys[signer].public_key().to_vec(),
            sequence: self
                .state
                .next_sequence(&self.keys[signer].public_key())
                .unwrap_or(1),
            valid_from: self.state.height() + 1,
            valid_until: self.state.height() + 30,
            action: Some(action),
        }
    }
    fn signed(&self, command: Command, signer: usize, candidate: Option<usize>) -> Vec<u8> {
        Transaction {
            signature: self.keys[signer]
                .sign(&transaction_signing_bytes(&command))
                .to_vec(),
            candidate_consent: candidate
                .map(|i| {
                    self.keys[i]
                        .sign(&candidate_signing_bytes(&command))
                        .to_vec()
                })
                .unwrap_or_default(),
            command: Some(command),
        }
        .encode_to_vec()
    }
    fn proposal(&self, signer: usize, remove: Option<usize>, add: Option<usize>) -> Command {
        self.command(
            signer,
            Action::Propose(Proposal {
                change: Some(Change::Membership(MembershipChange {
                    remove: remove
                        .map(|i| self.keys[i].public_key().to_vec())
                        .unwrap_or_default(),
                    add: add.map(|i| Member {
                        operator: vec![i as u8 + 1; 32],
                        key: self.keys[i].public_key().to_vec(),
                    }),
                    evidence: vec![1; 32],
                })),
            }),
        )
    }
    fn block(&mut self, transactions: Vec<Vec<u8>>) -> Vec<Event> {
        self.state
            .apply_ordered_block(
                &OrderedBlock {
                    height: self.state.height() + 1,
                    transactions,
                }
                .encode_to_vec(),
            )
            .unwrap()
    }
    fn advance(&mut self, height: u64) {
        while self.state.height() < height {
            self.block(vec![]);
        }
    }
    fn vote(&mut self, id: &[u8], signer: usize, approve: bool) -> Vec<Event> {
        let command = self.command(
            signer,
            Action::Vote(Vote {
                proposal_id: id.to_vec(),
                approve,
            }),
        );
        self.block(vec![self.signed(command, signer, None)])
    }
}
fn rejected(events: &[Event]) {
    assert!(matches!(events, [Event::Rejected(_)]), "{events:?}");
}

#[test]
fn admission_requires_independent_votes_review_and_delayed_activation() {
    let mut f = Fixture::new();
    let command = f.proposal(0, None, Some(4));
    let id = proposal_id(&command);
    assert_eq!(
        f.block(vec![f.signed(command, 0, Some(4))]),
        vec![Event::Proposed(id.clone())]
    );
    rejected(&f.vote(&id, 0, true)); // height 2: review still open.
    f.vote(&id, 0, true); // height 3
    f.vote(&id, 1, true);
    f.vote(&id, 2, true);
    f.advance(7);
    assert_eq!(f.state.members().len(), 4);
    f.advance(8);
    assert_eq!(f.state.members().len(), 5);
    assert_eq!(f.state.quorum(), 4);
    assert_eq!(f.state.epoch(), 1);
    assert_eq!(f.state.next_sequence(&f.keys[4].public_key()).unwrap(), 1);
}

#[test]
fn single_operator_cannot_approve_or_reset_its_vote() {
    let mut f = Fixture::new();
    let command = f.proposal(0, None, Some(4));
    let id = proposal_id(&command);
    f.block(vec![f.signed(command, 0, Some(4))]);
    f.advance(2);
    f.vote(&id, 0, true);
    rejected(&f.vote(&id, 0, true));
    rejected(&f.vote(&id, 0, false));
    let events = f.block(vec![]);
    assert_eq!(events, vec![Event::Expired(id)]);
    f.advance(9);
    assert_eq!(f.state.epoch(), 0);
    assert_eq!(f.state.members().len(), 4);
}

#[test]
fn signed_inputs_are_canonical_network_bound_and_replay_resistant() {
    let mut f = Fixture::new();
    let valid = f.proposal(0, None, Some(4));
    let original = f.signed(valid.clone(), 0, Some(4));
    let mut wrong = valid.clone();
    wrong.genesis_id[0] ^= 1;
    rejected(&f.block(vec![f.signed(wrong, 0, Some(4))]));
    rejected(&f.block(vec![f.signed(valid.clone(), 1, Some(4))]));
    rejected(&f.block(vec![f.signed(valid.clone(), 0, None)]));
    let mut noncanonical = original.clone();
    noncanonical.extend([0x20, 0x01]);
    rejected(&f.block(vec![noncanonical]));
    let mut consent = Transaction::decode(original.as_slice()).unwrap();
    consent.candidate_consent = f.keys[4].sign(&transaction_signing_bytes(&valid)).to_vec();
    rejected(&f.block(vec![consent.encode_to_vec()]));
    assert_eq!(f.state.next_sequence(&f.keys[0].public_key()).unwrap(), 1);
    assert!(matches!(
        f.block(vec![original.clone()]).as_slice(),
        [Event::Proposed(_)]
    ));
    rejected(&f.block(vec![original]));
    let outsider = f.proposal(5, None, Some(4));
    rejected(&f.block(vec![f.signed(outsider, 5, Some(4))]));
}

#[test]
fn replacement_invalidates_old_epoch_and_target_cannot_vote() {
    let mut f = Fixture::new();
    let command = f.proposal(0, Some(3), Some(4));
    let id = proposal_id(&command);
    let old = f.proposal(2, None, Some(5));
    f.block(vec![f.signed(command, 0, Some(4))]);
    f.advance(2);
    let commands = [3, 0, 1, 2]
        .into_iter()
        .map(|i| {
            f.signed(
                f.command(
                    i,
                    Action::Vote(Vote {
                        proposal_id: id.clone(),
                        approve: true,
                    }),
                ),
                i,
                None,
            )
        })
        .collect();
    let events = f.block(commands);
    assert!(matches!(&events[0], Event::Rejected(_)));
    assert_eq!(events.len(), 4);
    f.advance(8);
    assert!(!f
        .state
        .members()
        .iter()
        .any(|m| m.key == f.keys[3].public_key()));
    rejected(&f.block(vec![f.signed(old, 2, Some(5))]));
    let removed = f.command(
        3,
        Action::Vote(Vote {
            proposal_id: id,
            approve: true,
        }),
    );
    rejected(&f.block(vec![f.signed(removed, 3, None)]));
    assert!(f.state.next_sequence(&f.keys[3].public_key()).is_err());
}

#[test]
fn membership_changes_preserve_minimum_and_operator_uniqueness() {
    let mut f = Fixture::new();
    let removal = f.proposal(0, Some(3), None);
    rejected(&f.block(vec![f.signed(removal, 0, None)]));
    let mut duplicate = f.proposal(0, None, Some(4));
    if let Some(Action::Propose(Proposal {
        change: Some(Change::Membership(change)),
    })) = &mut duplicate.action
    {
        change.add.as_mut().unwrap().operator = f.state.members()[0].operator.clone();
    }
    rejected(&f.block(vec![f.signed(duplicate, 0, Some(4))]));
    let mut genesis = Genesis::decode(f.genesis.as_slice()).unwrap();
    genesis.members[1].operator = genesis.members[0].operator.clone();
    assert!(Governance::from_genesis(&genesis.encode_to_vec()).is_err());
}

#[test]
fn simultaneous_membership_proposals_cannot_merge_old_votes() {
    let mut f = Fixture::new();
    let a = f.proposal(0, None, Some(4));
    let b = f.proposal(1, None, Some(5));
    let ids = [proposal_id(&a), proposal_id(&b)];
    f.block(vec![f.signed(a, 0, Some(4)), f.signed(b, 1, Some(5))]);
    f.advance(2);
    for id in &ids {
        let commands = (0..3)
            .map(|i| {
                f.signed(
                    f.command(
                        i,
                        Action::Vote(Vote {
                            proposal_id: id.clone(),
                            approve: true,
                        }),
                    ),
                    i,
                    None,
                )
            })
            .collect();
        f.block(commands);
    }
    f.advance(7);
    let events = f.block(vec![]);
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::CommitteeChanged { .. }))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Invalidated(_)))
            .count(),
        1
    );
    assert_eq!(f.state.members().len(), 5);
    assert_eq!(f.state.proposals().count(), 0);
}

#[test]
fn upgrade_commitments_activate_with_delay_and_unsupported_version_halts() {
    for minimum_application_version in [1, 2] {
        let mut f = Fixture::new();
        let command = f.command(
            0,
            Action::Propose(Proposal {
                change: Some(Change::Upgrade(Upgrade {
                    release_sequence: 1,
                    minimum_application_version,
                    artifact_root: vec![8; 32],
                    specification_root: vec![9; 32],
                })),
            }),
        );
        let id = proposal_id(&command);
        f.block(vec![f.signed(command, 0, None)]);
        f.advance(2);
        for i in 0..3 {
            f.vote(&id, i, true);
        }
        f.advance(7);
        let root = f.state.state_root();
        let result = f.state.apply_ordered_block(
            &OrderedBlock {
                height: 8,
                transactions: vec![],
            }
            .encode_to_vec(),
        );
        if minimum_application_version == 1 {
            assert_eq!(result.unwrap(), vec![Event::UpgradeActivated(id)]);
            assert_eq!(f.state.upgrade().unwrap().release_sequence, 1);
        } else {
            assert!(result.unwrap_err().to_string().contains("upgrade required"));
            assert_eq!(f.state.height(), 7);
            assert_eq!(f.state.state_root(), root);
        }
    }
}

#[test]
fn malformed_and_oversized_blocks_are_atomic_and_bad_transactions_are_bounded() {
    let mut f = Fixture::new();
    let root = f.state.state_root();
    for block in [
        OrderedBlock {
            height: 2,
            transactions: vec![],
        },
        OrderedBlock {
            height: 1,
            transactions: vec![vec![]; 65],
        },
    ] {
        assert!(f.state.apply_ordered_block(&block.encode_to_vec()).is_err());
        assert_eq!(f.state.state_root(), root);
    }
    rejected(&f.block(vec![vec![42; 4097]]));
    assert_eq!(f.state.proposals().count(), 0);
    let mut expired = f.proposal(0, None, Some(4));
    expired.valid_until = 1;
    rejected(&f.block(vec![f.signed(expired, 0, Some(4))]));
}

#[test]
fn exactly_two_thirds_is_insufficient_and_quorum_removal_succeeds() {
    let mut f = Fixture::new();
    let mut genesis = Genesis::decode(f.genesis.as_slice()).unwrap();
    genesis.members = f
        .keys
        .iter()
        .enumerate()
        .map(|(i, key)| Member {
            operator: vec![i as u8 + 1; 32],
            key: key.public_key().to_vec(),
        })
        .collect();
    f.state = Governance::from_genesis(&genesis.encode_to_vec()).unwrap();
    assert_eq!(f.state.quorum(), 5);
    let command = f.proposal(0, Some(5), None);
    let id = proposal_id(&command);
    f.block(vec![f.signed(command, 0, None)]);
    f.advance(2);
    let commands = (0..4)
        .map(|i| {
            f.signed(
                f.command(
                    i,
                    Action::Vote(Vote {
                        proposal_id: id.clone(),
                        approve: true,
                    }),
                ),
                i,
                None,
            )
        })
        .collect();
    f.block(commands);
    f.advance(8);
    assert_eq!(f.state.members().len(), 6); // Four of six is insufficient.
    let command = f.proposal(0, Some(5), None);
    let id = proposal_id(&command);
    f.block(vec![f.signed(command, 0, None)]);
    f.advance(10);
    let commands = (0..5)
        .map(|i| {
            f.signed(
                f.command(
                    i,
                    Action::Vote(Vote {
                        proposal_id: id.clone(),
                        approve: true,
                    }),
                ),
                i,
                None,
            )
        })
        .collect();
    f.block(commands);
    f.advance(16);
    assert_eq!(f.state.members().len(), 5);
    assert_eq!(f.state.epoch(), 1);
}

#[test]
fn journal_budget_failure_does_not_advance_state_or_erase_evidence() {
    let f = Fixture::new();
    let mut journal =
        Journal::open(std::path::Path::new(":memory:"), &f.genesis, 1_048_576).unwrap();
    // Oversized transactions are rejected individually but retained as ordered
    // input. Their bytes must still count toward the journal's storage budget.
    for height in 1..=3 {
        journal
            .append_ordered_block(
                &OrderedBlock {
                    height,
                    transactions: vec![vec![42; 4096]; 64],
                }
                .encode_to_vec(),
            )
            .unwrap();
    }
    let root = journal.state().state_root();
    assert!(journal
        .append_ordered_block(
            &OrderedBlock {
                height: 4,
                transactions: vec![vec![42; 4096]; 64]
            }
            .encode_to_vec()
        )
        .is_err());
    assert_eq!(journal.state().height(), 3);
    assert_eq!(journal.state().state_root(), root);
}

#[test]
fn durable_replay_matches_and_concurrent_writers_cannot_replace_history() {
    let mut f = Fixture::new();
    let directory = std::env::temp_dir().join(format!("dainet-governance-{}", f.keys[0].node_id()));
    fs::create_dir(&directory).unwrap();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    let path = directory.join("governance.sqlite");
    let mut journal = Journal::open(&path, &f.genesis, 1_048_576).unwrap();
    let mut stale = Journal::open(&path, &f.genesis, 1_048_576).unwrap();
    let command = f.proposal(0, None, Some(4));
    let id = proposal_id(&command);
    let signed_proposal = f.signed(command, 0, Some(4));
    for index in 0..5 {
        let transactions = if index >= 2 {
            let i = index - 2;
            vec![f.signed(
                f.command(
                    i,
                    Action::Vote(Vote {
                        proposal_id: id.clone(),
                        approve: true,
                    }),
                ),
                i,
                None,
            )]
        } else if index == 0 {
            vec![signed_proposal.clone()]
        } else {
            vec![]
        };
        let bytes = OrderedBlock {
            height: f.state.height() + 1,
            transactions,
        }
        .encode_to_vec();
        let expected = f.state.apply_ordered_block(&bytes).unwrap();
        assert_eq!(journal.append_ordered_block(&bytes).unwrap(), expected);
    }
    assert!(stale
        .append_ordered_block(
            &OrderedBlock {
                height: 1,
                transactions: vec![]
            }
            .encode_to_vec()
        )
        .is_err());
    assert_eq!(stale.state().height(), 0);
    for height in 6..=8 {
        let bytes = OrderedBlock {
            height,
            transactions: vec![],
        }
        .encode_to_vec();
        f.state.apply_ordered_block(&bytes).unwrap();
        journal.append_ordered_block(&bytes).unwrap();
    }
    assert_eq!(f.state.epoch(), 1);
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    drop(stale);
    drop(journal);
    let replayed = Journal::open(&path, &f.genesis, 1_048_576).unwrap();
    assert_eq!(replayed.state().state_root(), f.state.state_root());
    assert_eq!(replayed.state().members(), f.state.members());
    drop(replayed);
    let other = Fixture::new();
    assert!(Journal::open(&path, &other.genesis, 1_048_576).is_err());
    let db = rusqlite::Connection::open(&path).unwrap();
    assert!(db.execute("DELETE FROM blocks", []).is_err());
    db.execute_batch(
        "DROP TRIGGER blocks_no_update; UPDATE blocks SET root=zeroblob(32) WHERE height=2;",
    )
    .unwrap();
    drop(db);
    assert!(Journal::open(&path, &f.genesis, 1_048_576).is_err());
    fs::remove_dir_all(directory).unwrap();
}

fn policy_fixture() -> Fixture {
    let mut f = Fixture::new();
    let mut genesis = Genesis::decode(f.genesis.as_slice()).unwrap();
    genesis.version = 2;
    f.genesis = genesis.encode_to_vec();
    f.state = Governance::from_genesis(&f.genesis).unwrap();
    f
}
fn work_policy(revision: u64, enabled: bool) -> WorkPolicyApproval {
    WorkPolicyApproval {
        policy_id: vec![18; 32],
        revision,
        specification_root: vec![19; 32],
        enabled,
    }
}
fn propose_policy(f: &Fixture, approval: WorkPolicyApproval) -> Command {
    f.command(
        0,
        Action::Propose(Proposal {
            change: Some(Change::WorkPolicy(approval)),
        }),
    )
}
fn approve_policy(f: &mut Fixture, approval: WorkPolicyApproval) {
    let start = f.state.height();
    let command = propose_policy(f, approval.clone());
    let id = proposal_id(&command);
    assert_eq!(
        f.block(vec![f.signed(command, 0, None)]),
        vec![Event::Proposed(id.clone())]
    );
    f.advance(start + 2);
    for signer in 0..3 {
        f.vote(&id, signer, true);
    }
    f.advance(start + 7);
    assert_ne!(f.state.work_policy(&approval.policy_id), Some(&approval));
    assert_eq!(f.block(vec![]), vec![Event::WorkPolicyActivated(id)]);
    assert_eq!(f.state.work_policy(&approval.policy_id), Some(&approval));
}
#[test]
fn work_policy_requires_quorum_and_retirement_preserves_specification() {
    let mut f = policy_fixture();
    approve_policy(&mut f, work_policy(1, true));
    let mut wrong = work_policy(2, false);
    wrong.specification_root[0] ^= 1;
    let command = propose_policy(&f, wrong);
    rejected(&f.block(vec![f.signed(command, 0, None)]));
    approve_policy(&mut f, work_policy(2, false));
    assert!(!f.state.work_policy(&[18; 32]).unwrap().enabled);
    let stale = propose_policy(&f, work_policy(2, true));
    rejected(&f.block(vec![f.signed(stale, 0, None)]));
    approve_policy(&mut f, work_policy(3, true));
}
#[test]
fn legacy_single_voter_and_foreign_version_cannot_enable_policy() {
    let mut legacy = Fixture::new();
    let command = propose_policy(&legacy, work_policy(1, true));
    rejected(&legacy.block(vec![legacy.signed(command, 0, None)]));
    let mut f = policy_fixture();
    let mut wrong_version = propose_policy(&f, work_policy(1, true));
    wrong_version.version = 1;
    rejected(&f.block(vec![f.signed(wrong_version, 0, None)]));
    let command = propose_policy(&f, work_policy(1, true));
    let id = proposal_id(&command);
    f.block(vec![f.signed(command, 0, None)]);
    f.advance(3);
    f.vote(&id, 0, true);
    f.advance(10);
    assert!(f.state.work_policy(&[18; 32]).is_none());
}
#[test]
fn policy_race_revalidates_revision_at_activation() {
    let mut f = policy_fixture();
    let first = propose_policy(&f, work_policy(1, true));
    let first_id = proposal_id(&first);
    let mut altered = work_policy(1, true);
    altered.specification_root = vec![20; 32];
    let second = f.command(
        1,
        Action::Propose(Proposal {
            change: Some(Change::WorkPolicy(altered)),
        }),
    );
    let second_id = proposal_id(&second);
    f.block(vec![f.signed(first, 0, None), f.signed(second, 1, None)]);
    f.advance(2);
    for id in [&first_id, &second_id] {
        let txs = (0..3)
            .map(|i| {
                let cmd = f.command(
                    i,
                    Action::Vote(Vote {
                        proposal_id: id.clone(),
                        approve: true,
                    }),
                );
                f.signed(cmd, i, None)
            })
            .collect();
        f.block(txs);
    }
    f.advance(7);
    let events = f.block(vec![]);
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::WorkPolicyActivated(_)))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Invalidated(_)))
            .count(),
        1
    );
    assert_eq!(f.state.work_policy(&[18; 32]).unwrap().revision, 1);
}
