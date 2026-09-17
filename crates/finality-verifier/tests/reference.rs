//! Actual application proofs with signed synthetic headers; not live/public evidence.
use dainet_finality_verifier::{
    journal::DurableVerifier,
    reference::{ReferenceProofs, ReferenceQuery},
    reference_funding::{FundingAuthorization, FundingProofs},
    Checkpoint, ConsensusLightBlock, TrustPolicy,
};
use dainet_governance::{proposal_id, transaction_signing_bytes, wire as g};
use dainet_identity::Identity;
use dainet_public_application::{
    reference::{Application, Genesis},
    OrderedBlock, Transaction,
};
use dainet_settlement::{
    reference_funding::*,
    wire::{Allocation, Line},
};
use prost::Message;
use std::{fs, os::unix::fs::PermissionsExt, time::Duration};
use tendermint::Time;
use tendermint_testgen::{Generator, Header, LightBlock, Validator};
fn time(n: i64) -> Time {
    Time::from_unix_timestamp(n, 0).unwrap()
}
fn setup(version: u32) -> (Application, ReferenceQuery, Identity, Funding) {
    let mut voters: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
    voters.sort_by_key(Identity::public_key);
    let payer = Identity::generate();
    let provider = Identity::generate();
    let mut adjudicators: Vec<_> = (0..4)
        .map(|_| Identity::generate().public_key().to_vec())
        .collect();
    adjudicators.sort();
    let a = Assignment {
        genesis: vec![1; 32],
        policy: vec![2; 32],
        epoch: 1,
        model: vec![3; 32],
        runtime: vec![4; 32],
        suite: vec![5; 32],
        reviewers: voters.iter().map(|k| k.public_key().to_vec()).collect(),
        adjudicators,
        challenge_blocks: 2,
        maximum_lifetime_blocks: 100,
    };
    let genesis = Genesis {
        version,
        network: vec![1; 32],
        governance: Some(g::Genesis {
            version: 2,
            network: vec![1; 32],
            policy: Some(g::Policy {
                review_blocks: 1,
                voting_blocks: 1,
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
        reservations: Some(ReservationGenesis {
            version: match version {
                3 => 2,
                4 => 3,
                _ => 1,
            },
            assignment: Some(a),
            allocations: vec![Allocation {
                account: payer.public_key().to_vec(),
                amount: 100,
            }],
        }),
    }
    .encode_to_vec();
    let mut app = Application::from_genesis(&genesis).unwrap();
    let command = |app: &Application, i: usize, action: g::command::Action| g::Command {
        version: 2,
        genesis_id: app.governance().genesis_id().to_vec(),
        committee_id: app.governance().committee_id(),
        epoch: app.governance().epoch(),
        issuer: voters[i].public_key().to_vec(),
        sequence: app
            .governance()
            .next_sequence(&voters[i].public_key())
            .unwrap(),
        valid_from: app.height() + 1,
        valid_until: app.height() + 10,
        action: Some(action),
    };
    let signed = |cmd: g::Command, i: usize| {
        Transaction {
            kind: 1,
            payload: g::Transaction {
                signature: voters[i].sign(&transaction_signing_bytes(&cmd)).to_vec(),
                command: Some(cmd),
                candidate_consent: vec![],
            }
            .encode_to_vec(),
        }
        .encode_to_vec()
    };
    let append = |app: &mut Application, transactions| {
        app.apply_ordered_block(
            &OrderedBlock {
                height: app.height() + 1,
                transactions,
            }
            .encode_to_vec(),
        )
        .unwrap()
    };
    let proposal = command(
        &app,
        0,
        g::command::Action::Propose(g::Proposal {
            change: Some(g::proposal::Change::WorkPolicy(g::WorkPolicyApproval {
                policy_id: vec![2; 32],
                revision: 1,
                specification_root: app.assignment().id().unwrap(),
                enabled: true,
            })),
        }),
    );
    let id = proposal_id(&proposal);
    append(&mut app, vec![signed(proposal, 0)]);
    let votes = (0..3)
        .map(|i| {
            signed(
                command(
                    &app,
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
    append(&mut app, votes);
    append(&mut app, vec![]);
    append(&mut app, vec![]);
    let a = app.assignment();
    let mut lines = Vec::new();
    for (role, keys) in [
        (1, vec![provider.public_key().to_vec()]),
        (2, a.reviewers.clone()),
        (3, a.adjudicators.clone()),
    ] {
        for payee in keys {
            lines.push(RoleLine {
                role,
                terms: Some(Line {
                    work_id: vec![lines.len() as u8 + 1; 32],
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
        version: if version == 4 { 2 } else { 1 },
        genesis: a.genesis.clone(),
        payer: payer.public_key().to_vec(),
        sequence: 1,
        intent: vec![7; 32],
        assignment: a.id().unwrap(),
        job: vec![6; 32],
        provider: provider.public_key().to_vec(),
        lines,
        maximum_debit: 18,
        provider_deadline: 15,
        review_deadline: 25,
        final_deadline: 35,
        reservation_genesis: app.reservations().genesis_id().to_vec(),
    };
    let original_funding = funding.clone();
    let tx = SignedFunding {
        signature: payer.sign(&signing_bytes(&funding)).to_vec(),
        funding: Some(funding),
    };
    let mut transactions = vec![Transaction {
        kind: 2,
        payload: if version >= 3 {
            Operation {
                action: Some(operation::Action::Fund(tx.encode_to_vec())),
            }
            .encode_to_vec()
        } else {
            tx.encode_to_vec()
        },
    }
    .encode_to_vec()];
    if version >= 3 {
        for (sequence, action) in [(1, 1), (2, 3)] {
            let c = Control {
                genesis: app.reservations().genesis_id().to_vec(),
                issuer: provider.public_key().to_vec(),
                sequence,
                intent: vec![7; 32],
                action,
                work_id: vec![1; 32],
                nonce: vec![55; 32],
                result: if action == 3 { vec![66; 32] } else { vec![] },
            };
            transactions.push(
                Transaction {
                    kind: 2,
                    payload: Operation {
                        action: Some(operation::Action::Control(SignedControl {
                            signature: provider.sign(&control_signing_bytes(&c)).to_vec(),
                            command: Some(c),
                        })),
                    }
                    .encode_to_vec(),
                }
                .encode_to_vec(),
            );
        }
    }
    assert!(append(&mut app, transactions)
        .iter()
        .all(|r| *r == dainet_public_application::Outcome::Accepted));
    let q = ReferenceQuery {
        application_genesis: app.genesis_id().try_into().unwrap(),
        payer: payer.public_key(),
        intent: [7; 32],
        policy: [2; 32],
        maximum_header_age_seconds: 5,
    };
    (app, q, payer, original_funding)
}
fn snapshot_case(version: u32) {
    let rules = if version == 3 { 2 } else { 1 };
    let (mut app, mut query, _, _) = setup(version);
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|s| Validator::new(s).voting_power(1))
        .collect();
    let header = Header::new(&validators)
        .chain_id(&format!(
            "dainet-{}",
            hex::encode(&query.application_genesis[..20])
        ))
        .height(app.height() + 1)
        .time(time(100))
        .app_hash(app.state_root().try_into().unwrap());
    let b = LightBlock::new_default_with_header(header.clone())
        .generate()
        .unwrap();
    let initial =
        ConsensusLightBlock::new(b.signed_header, b.validators, b.next_validators, b.provider);
    let pin = Checkpoint {
        chain_id: initial.signed_header.header.chain_id.clone(),
        height: app.height() + 1,
        block_hash: initial.signed_header.header.hash(),
    };
    let initial = serde_json::to_vec(&initial).unwrap();
    let dir = std::env::temp_dir().join(format!(
        "dainet-reference-client-{}",
        hex::encode(query.payer)
    ));
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let path = dir.join("trust.sqlite");
    let policy = TrustPolicy {
        trusting_period: Duration::from_secs(100),
        clock_drift: Duration::from_secs(1),
    };
    let mut v = DurableVerifier::open(&path, &pin, &initial, policy, time(100)).unwrap();
    let account = app.inclusion_proof(1, &query.payer).unwrap();
    let reservation = app.inclusion_proof(2, &query.intent).unwrap();
    let assignment = app.inclusion_proof(4, &query.policy).unwrap();
    let approval = app.inclusion_proof(3, &query.policy).unwrap();
    let proofs = || ReferenceProofs {
        account: &account,
        reservation: &reservation,
        assignment: &assignment,
        policy: &approval,
    };
    assert!(v
        .reference_snapshot_for_rules(3, &query, proofs(), time(101))
        .is_err());
    assert!(v
        .reference_snapshot_for_rules(3 - rules, &query, proofs(), time(101))
        .is_err());
    if version == 3 {
        assert!(v.reference_snapshot(&query, proofs(), time(101)).is_err());
    } else {
        assert!(v.reference_snapshot(&query, proofs(), time(101)).is_ok());
    }
    let observed = v
        .reference_snapshot_for_rules(rules, &query, proofs(), time(101))
        .unwrap();
    assert_eq!(observed.finalized().state_height, 5);
    assert_eq!(observed.account().available, 82);
    assert_eq!(observed.reservation().remaining, 18);
    if version == 3 {
        assert_eq!(observed.reservation().starts.len(), 1);
        assert_eq!(observed.reservation().starts[0].nonce, vec![55; 32]);
        assert_eq!(observed.reservation().result, vec![66; 32]);
    }
    assert!(observed.policy_enabled());
    assert_eq!(observed.assignment(), app.assignment());
    assert!(v
        .reference_snapshot_for_rules(rules, &query, proofs(), time(100))
        .is_err());
    assert!(v
        .reference_snapshot_for_rules(rules, &query, proofs(), time(105))
        .is_err());
    query.application_genesis[0] ^= 1;
    assert!(v
        .reference_snapshot_for_rules(rules, &query, proofs(), time(102))
        .is_err());
    query.application_genesis[0] ^= 1;
    assert!(v
        .reference_snapshot_for_rules(
            rules,
            &query,
            ReferenceProofs {
                account: &reservation,
                ..proofs()
            },
            time(102)
        )
        .is_err());
    drop(v);
    assert!(DurableVerifier::open(&path, &pin, &initial, policy, time(100)).is_err());
    let mut v = DurableVerifier::open(&path, &pin, &initial, policy, time(102)).unwrap();
    assert!(v
        .reference_snapshot_for_rules(rules, &query, proofs(), time(102))
        .is_ok());
    let mut stale = DurableVerifier::open(&path, &pin, &initial, policy, time(102)).unwrap();
    app.apply_ordered_block(
        &OrderedBlock {
            height: app.height() + 1,
            transactions: vec![],
        }
        .encode_to_vec(),
    )
    .unwrap();
    let b = LightBlock::new_default_with_header(
        header
            .next()
            .time(time(103))
            .app_hash(app.state_root().try_into().unwrap()),
    )
    .generate()
    .unwrap();
    let next = serde_json::to_vec(&ConsensusLightBlock::new(
        b.signed_header,
        b.validators,
        b.next_validators,
        b.provider,
    ))
    .unwrap();
    v.advance_with_witness(&next, &next, time(103)).unwrap();
    assert!(stale
        .reference_snapshot_for_rules(rules, &query, proofs(), time(103))
        .is_err());
    assert!(v
        .reference_snapshot_for_rules(rules, &query, proofs(), time(103))
        .is_err());
    let account = app.inclusion_proof(1, &query.payer).unwrap();
    let reservation = app.inclusion_proof(2, &query.intent).unwrap();
    let assignment = app.inclusion_proof(4, &query.policy).unwrap();
    let approval = app.inclusion_proof(3, &query.policy).unwrap();
    let snapshot = v
        .reference_snapshot_for_rules(
            rules,
            &query,
            ReferenceProofs {
                account: &account,
                reservation: &reservation,
                assignment: &assignment,
                policy: &approval,
            },
            time(103),
        )
        .unwrap();
    assert_eq!(snapshot.finalized().state_height, 6);
    drop(stale);
    drop(v);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn durable_reference_snapshot_binds_finality_freshness_and_clock_floor() {
    snapshot_case(2);
}
#[test]
fn durable_reference_controls_require_explicit_rules_and_fresh_headers() {
    snapshot_case(3);
}

#[test]
fn fresh_funding_signing_reserves_sequence_and_rejects_cached_or_conflicting_spend() {
    let (app, query, payer, mut funding) = setup(4);
    funding.sequence = 2;
    funding.intent = vec![77; 32];
    funding.job = vec![88; 32];
    for (index, role) in funding.lines.iter_mut().enumerate() {
        let line = role.terms.as_mut().unwrap();
        line.work_id = vec![index as u8 + 80; 32];
        line.job_commitment = funding.job.clone();
    }
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|name| Validator::new(name).voting_power(1))
        .collect();
    let block = LightBlock::new_default_with_header(
        Header::new(&validators)
            .chain_id(&format!(
                "dainet-{}",
                hex::encode(&query.application_genesis[..20])
            ))
            .height(app.height() + 1)
            .time(time(100))
            .app_hash(app.state_root().try_into().unwrap()),
    )
    .generate()
    .unwrap();
    let initial = ConsensusLightBlock::new(
        block.signed_header,
        block.validators,
        block.next_validators,
        block.provider,
    );
    let pin = Checkpoint {
        chain_id: initial.signed_header.header.chain_id.clone(),
        height: initial.height().value(),
        block_hash: initial.signed_header.header.hash(),
    };
    let initial = serde_json::to_vec(&initial).unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dainet-funding-authorization-{}",
        hex::encode(payer.public_key())
    ));
    fs::create_dir(&directory).unwrap();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    let mut verifier = DurableVerifier::open(
        &directory.join("trust.sqlite"),
        &pin,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(100),
            clock_drift: Duration::from_secs(1),
        },
        time(100),
    )
    .unwrap();
    let account = app.inclusion_proof(1, &query.payer).unwrap();
    let assignment = app.inclusion_proof(4, &query.policy).unwrap();
    let policy = app.inclusion_proof(3, &query.policy).unwrap();
    let authorize = |funding| FundingAuthorization {
        genesis: query.application_genesis,
        reservation_genesis: app.reservations().genesis_id().try_into().unwrap(),
        work_policy: query.policy,
        maximum_header_age_seconds: 5,
        funding,
        proofs: FundingProofs {
            account: &account,
            assignment: &assignment,
            policy: &policy,
        },
    };
    let signed = verifier
        .authorize_funding(&payer, authorize(funding.clone()), time(101))
        .unwrap();
    assert_eq!(
        verifier
            .authorize_funding(&payer, authorize(funding.clone()), time(102))
            .unwrap(),
        signed
    );
    let mut conflict = funding;
    conflict.intent = vec![99; 32];
    assert!(verifier
        .authorize_funding(&payer, authorize(conflict), time(102))
        .is_err());
    assert!(verifier
        .authorize_funding(
            &payer,
            authorize(
                SignedFunding::decode(signed.as_slice())
                    .unwrap()
                    .funding
                    .unwrap()
            ),
            time(105)
        )
        .is_err());
    drop(verifier);
    fs::remove_dir_all(directory).unwrap();
}
