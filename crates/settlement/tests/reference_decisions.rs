use dainet_settlement::{reference_funding::*, wire::Line};
use ed25519_dalek::{Signer, SigningKey};
use prost::Message;

fn key(n: u8) -> Vec<u8> {
    SigningKey::from_bytes(&[n; 32])
        .verifying_key()
        .to_bytes()
        .to_vec()
}

fn fixture() -> (Assignment, Funding) {
    let mut assignment = Assignment {
        genesis: vec![1; 32],
        policy: vec![2; 32],
        epoch: 1,
        model: vec![3; 32],
        runtime: vec![4; 32],
        suite: vec![5; 32],
        reviewers: (3..7).map(key).collect(),
        adjudicators: (7..11).map(key).collect(),
        challenge_blocks: 5,
        maximum_lifetime_blocks: 100,
    };
    assignment.reviewers.sort();
    assignment.adjudicators.sort();
    let mut lines = Vec::new();
    for (role, members) in [
        (1, vec![key(2)]),
        (2, assignment.reviewers.clone()),
        (3, assignment.adjudicators.clone()),
    ] {
        for payee in members {
            lines.push(RoleLine {
                role,
                terms: Some(Line {
                    work_id: vec![(lines.len() + 1) as u8; 32],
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
    let funding = Funding {
        version: 2,
        genesis: assignment.genesis.clone(),
        payer: key(1),
        sequence: 1,
        intent: vec![9; 32],
        assignment: assignment.id().unwrap(),
        job: vec![8; 32],
        provider: key(2),
        lines,
        maximum_debit: 112,
        provider_deadline: 10,
        review_deadline: 20,
        final_deadline: 30,
        reservation_genesis: vec![],
    };
    (assignment, funding)
}

fn signed_funding(funding: &Funding) -> Vec<u8> {
    SignedFunding {
        funding: Some(funding.clone()),
        signature: SigningKey::from_bytes(&[1; 32])
            .sign(&signing_bytes(funding))
            .to_bytes()
            .to_vec(),
    }
    .encode_to_vec()
}

fn operation_fund(funding: &Funding) -> Vec<u8> {
    Operation {
        action: Some(operation::Action::Fund(signed_funding(funding))),
    }
    .encode_to_vec()
}

fn block(book: &mut ReservationBook, transactions: Vec<Vec<u8>>) -> Vec<anyhow::Result<()>> {
    book.apply_ordered_block(
        &dainet_settlement::wire::OrderedBlock {
            height: book.height() + 1,
            transactions,
        }
        .encode_to_vec(),
    )
    .unwrap()
}

fn book() -> (ReservationBook, Assignment, Funding) {
    let (assignment, mut funding) = fixture();
    let genesis = ReservationGenesis {
        version: 3,
        assignment: Some(assignment.clone()),
        allocations: vec![dainet_settlement::wire::Allocation {
            account: key(1),
            amount: 120,
        }],
    };
    let mut book = ReservationBook::from_genesis(&genesis.encode_to_vec()).unwrap();
    funding.reservation_genesis = book.genesis_id().to_vec();
    assert!(block(&mut book, vec![operation_fund(&funding)])[0].is_ok());
    (book, assignment, funding)
}

fn control(
    book: &ReservationBook,
    funding: &Funding,
    who: u8,
    action: u32,
    result: Vec<u8>,
) -> Vec<u8> {
    let work_id = if matches!(action, 2 | 4) {
        vec![]
    } else {
        funding
            .lines
            .iter()
            .find_map(|role| {
                role.terms
                    .as_ref()
                    .filter(|line| line.payee == key(who))
                    .map(|line| line.work_id.clone())
            })
            .unwrap()
    };
    let nonce = if matches!(action, 2 | 4) {
        vec![]
    } else {
        vec![who; 32]
    };
    let command = Control {
        genesis: book.genesis_id().to_vec(),
        issuer: key(who),
        sequence: book.account(&key(who)).unwrap().sequence + 1,
        intent: funding.intent.clone(),
        action,
        work_id,
        nonce,
        result,
    };
    Operation {
        action: Some(operation::Action::Control(SignedControl {
            signature: SigningKey::from_bytes(&[who; 32])
                .sign(&control_signing_bytes(&command))
                .to_bytes()
                .to_vec(),
            command: Some(command),
        })),
    }
    .encode_to_vec()
}

fn decision(
    book: &ReservationBook,
    assignment: &Assignment,
    funding: &Funding,
    phase: u32,
    accepted: bool,
    challenge: Vec<u8>,
    voters: &[u8],
) -> DecisionCertificate {
    let provider = funding
        .lines
        .iter()
        .find(|role| role.role == 1)
        .and_then(|role| role.terms.as_ref())
        .unwrap();
    let provider_result = book.reservations().next().unwrap().1.result.clone();
    let decision = Decision {
        version: 1,
        phase,
        genesis: book.genesis_id().to_vec(),
        intent: funding.intent.clone(),
        assignment: funding.assignment.clone(),
        assignment_epoch: assignment.epoch,
        job: funding.job.clone(),
        suite: assignment.suite.clone(),
        provider_work_id: provider.work_id.clone(),
        provider_start_nonce: vec![2; 32],
        provider_result: provider_result.clone(),
        expected_result: if accepted {
            provider_result
        } else {
            vec![99; 32]
        },
        accepted,
        provider_units: if accepted { provider.maximum_units } else { 0 },
        challenge,
    };
    let role = if phase == 1 { 2 } else { 3 };
    let mut votes = Vec::new();
    for who in voters {
        let line = funding
            .lines
            .iter()
            .find(|entry| {
                entry.role == role
                    && entry
                        .terms
                        .as_ref()
                        .is_some_and(|terms| terms.payee == key(*who))
            })
            .and_then(|entry| entry.terms.as_ref())
            .unwrap();
        let nonce = vec![*who; 32];
        votes.push(DecisionVote {
            key: key(*who),
            work_id: line.work_id.clone(),
            start_nonce: nonce.clone(),
            signature: SigningKey::from_bytes(&[*who; 32])
                .sign(&decision_vote_signing_bytes(
                    &decision,
                    &line.work_id,
                    &nonce,
                ))
                .to_bytes()
                .to_vec(),
        });
    }
    votes.sort_by(|a, b| a.key.cmp(&b.key));
    DecisionCertificate {
        decision: Some(decision),
        votes,
    }
}

fn prepare_review(book: &mut ReservationBook, assignment: &Assignment, funding: &Funding) {
    let provider_start = control(book, funding, 2, 1, vec![]);
    assert!(block(book, vec![provider_start])[0].is_ok());
    let provider_result = control(book, funding, 2, 3, vec![41; 32]);
    assert!(block(book, vec![provider_result])[0].is_ok());
    let starts: Vec<_> = [3_u8, 4, 5]
        .into_iter()
        .map(|who| control(book, funding, who, 1, vec![]))
        .collect();
    assert!(block(book, starts).iter().all(Result::is_ok));
    let certificate = decision(book, assignment, funding, 1, true, vec![], &[3, 4, 5]);
    assert!(block(
        book,
        vec![Operation {
            action: Some(operation::Action::Review(certificate)),
        }
        .encode_to_vec()]
    )[0]
    .is_ok());
}

#[test]
fn accepted_reference_work_pays_only_quorum_roles_and_refunds_unused_budget() {
    let (mut book, assignment, funding) = book();
    prepare_review(&mut book, &assignment, &funding);
    while book.height() < 10 {
        block(&mut book, vec![]);
    }
    assert_eq!(book.reserved(&funding.intent), Some(0));
    assert_eq!(book.account(&key(1)).unwrap().available, 18);
    assert_eq!(book.account(&key(2)).unwrap().available, 96);
    for who in [3_u8, 4, 5] {
        assert_eq!(book.account(&key(who)).unwrap().available, 2);
    }
    assert_eq!(book.account(&key(6)).unwrap().available, 0);
    for who in 7_u8..11 {
        assert_eq!(book.account(&key(who)).unwrap().available, 0);
    }
    book.check_conservation().unwrap();
}

#[test]
fn library_aggregator_requires_independent_funded_matching_fragments() {
    let (mut book, assignment, funding) = book();
    let start = control(&book, &funding, 2, 1, vec![]);
    assert!(block(&mut book, vec![start])[0].is_ok());
    let result = control(&book, &funding, 2, 3, vec![41; 32]);
    assert!(block(&mut book, vec![result])[0].is_ok());
    let starts: Vec<_> = [3_u8, 4, 5]
        .into_iter()
        .map(|who| control(&book, &funding, who, 1, vec![]))
        .collect();
    assert!(block(&mut book, starts).iter().all(Result::is_ok));
    let fragments: Vec<_> = [3_u8, 4, 5]
        .into_iter()
        .map(|who| decision(&book, &assignment, &funding, 1, true, vec![], &[who]))
        .collect();
    let reservation = book.reservations().next().unwrap().1;
    let (validated, vote) =
        validate_decision_fragment(&assignment, reservation, 1, book.height(), &fragments[0])
            .unwrap();
    assert_eq!(validated.phase, 1);
    assert_eq!(vote.key, key(3));
    let mut malformed = fragments[0].clone();
    malformed.votes[0].start_nonce[0] ^= 1;
    assert!(
        validate_decision_fragment(&assignment, reservation, 1, book.height(), &malformed).is_err()
    );
    assert!(aggregate_decision_fragments(
        &assignment,
        book.reservations().next().unwrap().1,
        1,
        book.height(),
        &fragments[..2]
    )
    .is_err());
    let certificate = aggregate_decision_fragments(
        &assignment,
        book.reservations().next().unwrap().1,
        1,
        book.height(),
        &fragments,
    )
    .unwrap();
    assert_eq!(certificate.votes.len(), 3);
    assert!(block(
        &mut book,
        vec![Operation {
            action: Some(operation::Action::Review(certificate)),
        }
        .encode_to_vec()]
    )[0]
    .is_ok());
}

#[test]
fn challenged_acceptance_waits_for_independent_adjudication_and_can_be_rejected() {
    let (mut book, assignment, funding) = book();
    prepare_review(&mut book, &assignment, &funding);
    let challenge = vec![77; 32];
    let challenge_control = control(&book, &funding, 1, 4, challenge.clone());
    assert!(block(&mut book, vec![challenge_control])[0].is_ok());
    let starts: Vec<_> = [7_u8, 8, 9]
        .into_iter()
        .map(|who| control(&book, &funding, who, 1, vec![]))
        .collect();
    assert!(block(&mut book, starts).iter().all(Result::is_ok));
    let certificate = decision(
        &book,
        &assignment,
        &funding,
        2,
        false,
        challenge,
        &[7, 8, 9],
    );
    assert!(block(
        &mut book,
        vec![Operation {
            action: Some(operation::Action::Adjudicate(certificate)),
        }
        .encode_to_vec()]
    )[0]
    .is_ok());
    block(&mut book, vec![]);
    assert_eq!(book.reserved(&funding.intent), Some(0));
    assert_eq!(book.account(&key(1)).unwrap().available, 114);
    assert_eq!(book.account(&key(2)).unwrap().available, 0);
    for who in 3_u8..7 {
        assert_eq!(book.account(&key(who)).unwrap().available, 0);
    }
    for who in [7_u8, 8, 9] {
        assert_eq!(book.account(&key(who)).unwrap().available, 2);
    }
    assert_eq!(book.account(&key(10)).unwrap().available, 0);
    book.check_conservation().unwrap();
}

#[test]
fn legacy_rules_reject_funded_decision_semantics() {
    let (assignment, mut funding) = fixture();
    funding.version = 1;
    let genesis = ReservationGenesis {
        version: 2,
        assignment: Some(assignment),
        allocations: vec![dainet_settlement::wire::Allocation {
            account: key(1),
            amount: 120,
        }],
    };
    let mut book = ReservationBook::from_genesis(&genesis.encode_to_vec()).unwrap();
    funding.reservation_genesis = book.genesis_id().to_vec();
    assert!(block(&mut book, vec![operation_fund(&funding)])[0].is_ok());
    let fake = DecisionCertificate {
        decision: None,
        votes: vec![],
    };
    assert!(block(
        &mut book,
        vec![Operation {
            action: Some(operation::Action::Review(fake)),
        }
        .encode_to_vec()]
    )[0]
    .is_err());
}
