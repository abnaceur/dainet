use dainet_governance::{proposal_id, transaction_signing_bytes, wire as g};
use dainet_identity::Identity;
use dainet_public_application::{reference, OrderedBlock, Outcome, Transaction};
use dainet_settlement::{
    reference_funding::*,
    wire::{Allocation, Line},
};
use prost::Message;

fn block(app: &mut reference::Application, transactions: Vec<Vec<u8>>) -> Vec<Outcome> {
    app.apply_ordered_block(
        &OrderedBlock {
            height: app.height() + 1,
            transactions,
        }
        .encode_to_vec(),
    )
    .unwrap()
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

fn set_policy(app: &mut reference::Application, voters: &[Identity], revision: u64, enabled: bool) {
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
                policy_id: app.assignment().policy.clone(),
                revision,
                specification_root: app.assignment().id().unwrap(),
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
    assert_eq!(app.policy_admits_new_work(), enabled);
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

#[test]
fn reference_v4_commits_rules3_and_retirement_drains_existing_funded_work() {
    let payer = Identity::generate();
    let provider = Identity::generate();
    let mut reviewers: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
    let mut adjudicators: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
    reviewers.sort_by_key(Identity::public_key);
    adjudicators.sort_by_key(Identity::public_key);
    let mut voters: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
    voters.sort_by_key(Identity::public_key);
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
    };
    let genesis = reference::Genesis {
        version: 4,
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
            version: 3,
            assignment: Some(assignment),
            allocations: vec![Allocation {
                account: payer.public_key().to_vec(),
                amount: 120,
            }],
        }),
    }
    .encode_to_vec();
    let mut app = reference::Application::from_genesis(&genesis).unwrap();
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
    assert_eq!(
        block(&mut app, vec![funding_transaction(&payer, &funding)]),
        vec![Outcome::Accepted]
    );
    assert_eq!(app.reservations().reserved(&funding.intent), Some(112));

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
