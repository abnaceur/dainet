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
        registry_policy: vec![],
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
    book_with_rules(3)
}
fn book_with_rules(version: u32) -> (ReservationBook, Assignment, Funding) {
    let (mut assignment, mut funding) = fixture();
    if version >= 5 {
        assignment.registry_policy = vec![55; 32];
        funding.assignment = assignment.id().unwrap();
    }
    let genesis = ReservationGenesis {
        version,
        assignment: Some(assignment.clone()),
        allocations: vec![dainet_settlement::wire::Allocation {
            account: key(1),
            amount: 120,
        }],
    };
    let mut book = ReservationBook::from_genesis(&genesis.encode_to_vec()).unwrap();
    funding.reservation_genesis = book.genesis_id().to_vec();
    if version == 7 {
        scope_funding(&mut funding);
    }
    assert!(block(&mut book, vec![operation_fund(&funding)])[0].is_ok());
    (book, assignment, funding)
}

fn scope_funding(funding: &mut Funding) {
    funding.version = 3;
    funding.intent = scoped_intent(funding).unwrap();
    for role in &mut funding.lines {
        let line = role.terms.as_mut().unwrap();
        line.work_id = scoped_work_id(&funding.intent, role.role, &line.payee).unwrap();
    }
}

#[test]
fn scoped_retirement_preserves_sequences_balances_and_rejects_old_authorizations() {
    let (mut book, _, original) = book_with_rules(7);
    assert_eq!(book.account(&key(2)).unwrap().sequence, 128);
    let old_start = control(&book, &original, 2, 1, vec![]);
    let mut accepted = book.clone();
    assert!(block(&mut accepted, vec![old_start.clone()])[0].is_ok());
    while book.height() <= original.final_deadline + RETIRED_HOLD_GRACE_BLOCKS {
        block(&mut book, vec![]);
    }
    assert_eq!(book.reservations().count(), 0);
    assert!(book.account(&key(2)).is_none());
    assert_eq!(book.account(&key(1)).unwrap().available, 120);
    assert_eq!(book.account(&key(1)).unwrap().sequence, 1);
    let checkpoint = book.local_checkpoint();
    book = book
        .restore_local_checkpoint(&checkpoint, &book.state_root())
        .unwrap();
    assert!(block(&mut book, vec![operation_fund(&original)])[0].is_err());
    let mut next = original.clone();
    next.sequence = 2;
    next.provider_deadline = book.height() + 10;
    next.review_deadline = book.height() + 20;
    next.final_deadline = book.height() + 30;
    scope_funding(&mut next);
    let mut arbitrary = next.clone();
    arbitrary.intent = original.intent.clone();
    assert!(block(&mut book, vec![operation_fund(&arbitrary)])[0].is_err());
    arbitrary = next.clone();
    arbitrary.lines[0].terms.as_mut().unwrap().work_id =
        original.lines[0].terms.as_ref().unwrap().work_id.clone();
    assert!(block(&mut book, vec![operation_fund(&arbitrary)])[0].is_err());
    assert!(block(&mut book, vec![operation_fund(&next)])[0].is_ok());
    let floor = book.height() * 128;
    assert_eq!(book.account(&key(2)).unwrap().sequence, floor);
    assert!(floor > 129);
    assert!(block(&mut book, vec![old_start])[0].is_err());
    let start = control(&book, &next, 2, 1, vec![]);
    assert!(block(&mut book, vec![start])[0].is_ok());
    assert_eq!(book.account(&key(2)).unwrap().sequence, floor + 1);
    book.check_conservation().unwrap();
    let restored = book
        .restore_local_checkpoint(&book.local_checkpoint(), &book.state_root())
        .unwrap();
    assert_eq!(restored.state_root(), book.state_root());
    // Legacy rule selection never accepts scoped funding just because it parses.
    assert!(ValidatedFunding::verify_decision(
        &signed_funding(&next),
        book.assignment(),
        book.height()
    )
    .is_err());
}

#[test]
fn scoped_rules_cross_lifetime_hold_capacity_and_preserve_exact_restart() {
    let (mut assignment, mut funding) = fixture();
    assignment.registry_policy = vec![55; 32];
    funding.assignment = assignment.id().unwrap();
    let genesis = ReservationGenesis {
        version: 7,
        assignment: Some(assignment),
        allocations: vec![dainet_settlement::wire::Allocation {
            account: key(1),
            amount: 20_000,
        }],
    }
    .encode_to_vec();
    let base = ReservationBook::from_genesis(&genesis).unwrap();
    let mut book = base.clone();
    funding.reservation_genesis = book.genesis_id().to_vec();
    let mut first = vec![];
    for sequence in 1..=1030 {
        funding.sequence = sequence;
        funding.provider_deadline = book.height() + 10;
        funding.review_deadline = book.height() + 20;
        funding.final_deadline = book.height() + 30;
        scope_funding(&mut funding);
        let bytes = operation_fund(&funding);
        if sequence == 1 {
            first = bytes.clone();
        }
        assert!(block(&mut book, vec![bytes])[0].is_ok());
        assert!(book.reservations().count() <= 95);
        if sequence % 128 == 0 {
            book = base
                .restore_local_checkpoint(&book.local_checkpoint(), &book.state_root())
                .unwrap();
        }
    }
    assert!(block(&mut book, vec![first])[0].is_err());
    while book.height() <= funding.final_deadline + RETIRED_HOLD_GRACE_BLOCKS {
        block(&mut book, vec![]);
    }
    assert_eq!(book.reservations().count(), 0);
    assert_eq!(book.accounts().count(), 1);
    assert_eq!(book.account(&key(1)).unwrap().available, 20_000);
    assert_eq!(book.account(&key(1)).unwrap().sequence, 1030);
    book.check_conservation().unwrap();
    let restored = base
        .restore_local_checkpoint(&book.local_checkpoint(), &book.state_root())
        .unwrap();
    assert_eq!(restored.state_root(), book.state_root());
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
    assert!(finalized_outcome(book.reservations().next().unwrap().1, book.height()).is_err());
    while book.height() < 10 {
        block(&mut book, vec![]);
    }
    assert_eq!(book.reserved(&funding.intent), Some(0));
    assert_eq!(
        finalized_outcome(book.reservations().next().unwrap().1, book.height()).unwrap(),
        (true, 102, 10)
    );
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
fn scoped_retirement_preserves_earned_balances_and_terminal_audit() {
    let (mut book, assignment, funding) = book_with_rules(7);
    prepare_review(&mut book, &assignment, &funding);
    while book.height() < 10 {
        block(&mut book, vec![]);
    }
    assert_eq!(
        finalized_outcome(book.reservations().next().unwrap().1, book.height()).unwrap(),
        (true, 102, 10)
    );
    while book.height() <= funding.final_deadline + RETIRED_HOLD_GRACE_BLOCKS {
        block(&mut book, vec![]);
    }
    assert_eq!(book.reservations().count(), 0);
    assert_eq!(book.account(&key(1)).unwrap().available, 18);
    assert_eq!(book.account(&key(2)).unwrap().available, 96);
    for who in [3_u8, 4, 5] {
        assert_eq!(book.account(&key(who)).unwrap().available, 2);
    }
    assert_eq!(book.accounts().count(), 5);
    book.check_conservation().unwrap();
    let restored = book
        .restore_local_checkpoint(&book.local_checkpoint(), &book.state_root())
        .unwrap();
    assert_eq!(restored.state_root(), book.state_root());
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
    assert_eq!(
        finalized_outcome(book.reservations().next().unwrap().1, book.height()).unwrap(),
        (false, 6, 106)
    );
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

#[test]
fn rotated_assignments_keep_original_review_quorum_challenge_window_and_adjudication() {
    for challenged in [false, true] {
        let (mut book, original, funding) = book_with_rules(4);
        let mut next = original.clone();
        next.epoch += 1;
        next.model = vec![81; 32];
        next.runtime = vec![82; 32];
        next.suite = vec![83; 32];
        next.reviewers = (11..15).map(key).collect();
        next.adjudicators = (15..19).map(key).collect();
        next.reviewers.sort();
        next.adjudicators.sort();
        next.challenge_blocks = 20;
        let before = book.state_root();
        let mut wrong = next.clone();
        wrong.epoch += 1;
        assert!(book.activate_assignment(wrong).is_err());
        assert_eq!(book.state_root(), before);
        book.activate_assignment(next.clone()).unwrap();
        assert!(book.activate_assignment(original.clone()).is_err());
        assert!(book.activate_assignment(next).is_err());
        // The actual signed old-provider and old-reviewer controls/certificate
        // must remain valid, using the original five-block challenge window.
        prepare_review(&mut book, &original, &funding);
        assert_eq!(book.reservations().next().unwrap().1.settle_at, 10);
        if challenged {
            // An original reviewer can still challenge after leaving the active
            // assignment; replacement members have no authority over this hold.
            let challenge = vec![77; 32];
            let tx = control(&book, &funding, 3, 4, challenge.clone());
            assert!(block(&mut book, vec![tx])[0].is_ok());
            let starts = [7, 8, 9]
                .into_iter()
                .map(|who| control(&book, &funding, who, 1, vec![]))
                .collect();
            assert!(block(&mut book, starts).iter().all(Result::is_ok));
            let cert = decision(&book, &original, &funding, 2, false, challenge, &[7, 8, 9]);
            let tx = Operation {
                action: Some(operation::Action::Adjudicate(cert)),
            }
            .encode_to_vec();
            assert!(block(&mut book, vec![tx])[0].is_ok());
        }
        while book.height() < 10 {
            block(&mut book, vec![]);
        }
        let expected = if challenged {
            (false, 6, 106)
        } else {
            (true, 102, 10)
        };
        assert_eq!(
            finalized_outcome(book.reservations().next().unwrap().1, book.height()).unwrap(),
            expected
        );
        book.check_conservation().unwrap();
    }
}

fn decision_operation(certificate: DecisionCertificate) -> Vec<u8> {
    Operation {
        action: Some(if certificate.decision.as_ref().unwrap().phase == 1 {
            operation::Action::Review(certificate)
        } else {
            operation::Action::Adjudicate(certificate)
        }),
    }
    .encode_to_vec()
}

fn start_all_reviewers(book: &mut ReservationBook, funding: &Funding) {
    let start = control(book, funding, 2, 1, vec![]);
    assert!(block(book, vec![start])[0].is_ok());
    let result = control(book, funding, 2, 3, vec![41; 32]);
    assert!(block(book, vec![result])[0].is_ok());
    let starts = (3..7)
        .map(|who| control(book, funding, who, 1, vec![]))
        .collect();
    assert!(block(book, starts).iter().all(Result::is_ok));
}

#[test]
fn equivalent_review_quorums_are_idempotent_only_under_explicit_rules_six() {
    for rules in 3..=6 {
        let (mut book, assignment, funding) = book_with_rules(rules);
        start_all_reviewers(&mut book, &funding);
        let first = decision(&book, &assignment, &funding, 1, true, vec![], &[3, 4, 5]);
        let alternate = decision(&book, &assignment, &funding, 1, true, vec![], &[4, 5, 6]);
        let superset = decision(&book, &assignment, &funding, 1, true, vec![], &[3, 4, 5, 6]);
        assert!(block(&mut book, vec![decision_operation(first.clone())])[0].is_ok());
        let settle_at = book.reservations().next().unwrap().1.settle_at;
        let mut forged = alternate.clone();
        forged.votes[0].signature[0] ^= 1;
        let results = block(
            &mut book,
            vec![decision_operation(forged), decision_operation(alternate)],
        );
        assert!(results[0].is_err());
        assert!(results[1].is_ok());
        let reservation = book.reservations().next().unwrap().1;
        assert_eq!(reservation.review.as_ref(), Some(&first));
        if rules < 6 {
            assert!(reservation.conflicting_review.is_some());
            assert!(!reservation.challenge.is_empty());
            assert_eq!(reservation.settle_at, 0);
            continue;
        }
        assert!(reservation.conflicting_review.is_none());
        assert!(reservation.challenge.is_empty());
        assert_eq!(reservation.settle_at, settle_at);
        assert!(block(&mut book, vec![decision_operation(superset)])[0].is_ok());
        while book.height() < settle_at {
            block(&mut book, vec![]);
        }
        assert_eq!(book.account(&key(6)).unwrap().available, 0);
        assert_eq!(
            finalized_outcome(book.reservations().next().unwrap().1, book.height()).unwrap(),
            (true, 102, 10)
        );
        book.check_conservation().unwrap();
    }
}

#[test]
fn rules_six_equivalent_adjudication_does_not_change_payouts_or_hide_real_conflicts() {
    for conflicting in [false, true] {
        let (mut book, assignment, funding) = book_with_rules(6);
        start_all_reviewers(&mut book, &funding);
        let first = decision(&book, &assignment, &funding, 1, true, vec![], &[3, 4, 5]);
        let rejected = decision(&book, &assignment, &funding, 1, false, vec![], &[4, 5, 6]);
        assert!(block(
            &mut book,
            vec![decision_operation(first), decision_operation(rejected)]
        )
        .iter()
        .all(Result::is_ok));
        let challenge = book.reservations().next().unwrap().1.challenge.clone();
        assert!(!challenge.is_empty());
        let starts = (7..11)
            .map(|who| control(&book, &funding, who, 1, vec![]))
            .collect();
        assert!(block(&mut book, starts).iter().all(Result::is_ok));
        let first = decision(
            &book,
            &assignment,
            &funding,
            2,
            true,
            challenge.clone(),
            &[7, 8, 9],
        );
        let alternate = decision(
            &book,
            &assignment,
            &funding,
            2,
            true,
            challenge.clone(),
            &[8, 9, 10],
        );
        let mut forged = alternate.clone();
        forged.votes[0].signature[0] ^= 1;
        let mut operations = vec![
            decision_operation(first.clone()),
            decision_operation(forged),
            decision_operation(alternate),
        ];
        if conflicting {
            operations.push(decision_operation(decision(
                &book,
                &assignment,
                &funding,
                2,
                false,
                challenge,
                &[8, 9, 10],
            )));
        }
        let results = block(&mut book, operations);
        assert!(results[0].is_ok() && results[1].is_err() && results[2].is_ok());
        if conflicting {
            assert!(results[3].is_ok());
        }
        let reservation = book.reservations().next().unwrap().1;
        assert_eq!(reservation.adjudication.as_ref(), Some(&first));
        assert_eq!(!reservation.adjudication_conflict.is_empty(), conflicting);
        if conflicting {
            assert_eq!(reservation.settle_at, 0);
            while book.height() < funding.final_deadline {
                block(&mut book, vec![]);
            }
            assert_eq!(
                finalized_outcome(book.reservations().next().unwrap().1, book.height()).unwrap(),
                (false, 0, 112)
            );
        } else {
            assert_eq!(reservation.settle_at, book.height() + 1);
            block(&mut book, vec![]);
            assert_eq!(book.account(&key(10)).unwrap().available, 0);
            assert!(
                finalized_outcome(book.reservations().next().unwrap().1, book.height())
                    .unwrap()
                    .0
            );
        }
        book.check_conservation().unwrap();
    }
}

#[test]
fn lifetime_totals_track_actual_payout_refund_and_preserve_zero_balance_history() {
    for all_roles_paid in [false, true] {
        let (mut assignment, mut funding) = fixture();
        assignment.registry_policy = vec![55; 32];
        funding.assignment = assignment.id().unwrap();
        let allocation = if all_roles_paid { 112 } else { 120 };
        let genesis = ReservationGenesis {
            version: 8,
            assignment: Some(assignment.clone()),
            allocations: vec![dainet_settlement::wire::Allocation {
                account: key(1),
                amount: allocation,
            }],
        }
        .encode_to_vec();
        let legacy = ReservationBook::from_genesis(&genesis).unwrap();
        let legacy_bytes = legacy.local_checkpoint();
        let mut base = legacy.clone();
        base.enable_account_totals_at_genesis().unwrap();
        assert!(legacy.accounts().all(|a| a.totals.is_none()));
        assert_ne!(base.state_root(), legacy.state_root());
        assert!(legacy
            .restore_local_checkpoint(&base.local_checkpoint(), &base.state_root())
            .is_err());
        assert!(base
            .restore_local_checkpoint(&legacy_bytes, &legacy.state_root())
            .is_err());
        let mut book = base.clone();
        funding.reservation_genesis = book.genesis_id().to_vec();
        scope_funding(&mut funding);
        let original_funding = operation_fund(&funding);
        assert!(block(&mut book, vec![original_funding.clone()])[0].is_ok());
        let report = book
            .account(&key(1))
            .unwrap()
            .totals
            .as_ref()
            .unwrap()
            .report(allocation - 112)
            .unwrap();
        assert_eq!(report.reserved, "112");
        assert_eq!(report.spent, "0");
        assert_eq!(report.refunded, "0");
        if all_roles_paid {
            start_all_reviewers(&mut book, &funding);
            let review = decision(&book, &assignment, &funding, 1, true, vec![], &[3, 4, 5, 6]);
            assert!(block(&mut book, vec![decision_operation(review)])[0].is_ok());
            let challenge = vec![77; 32];
            let command = control(&book, &funding, 1, 4, challenge.clone());
            assert!(block(&mut book, vec![command])[0].is_ok());
            let starts = (7..11)
                .map(|who| control(&book, &funding, who, 1, vec![]))
                .collect();
            assert!(block(&mut book, starts).iter().all(Result::is_ok));
            let final_decision = decision(
                &book,
                &assignment,
                &funding,
                2,
                true,
                challenge,
                &[7, 8, 9, 10],
            );
            assert!(block(&mut book, vec![decision_operation(final_decision.clone())])[0].is_ok());
            block(&mut book, vec![]);
            let old = book.account(&key(1)).unwrap().clone();
            assert!(block(&mut book, vec![decision_operation(final_decision)])[0].is_err());
            assert_eq!(book.account(&key(1)).unwrap(), &old);
        } else {
            prepare_review(&mut book, &assignment, &funding);
            while book.height() < 10 {
                block(&mut book, vec![]);
            }
        }
        let payer = book.account(&key(1)).unwrap();
        let report = payer
            .totals
            .as_ref()
            .unwrap()
            .report(payer.available)
            .unwrap();
        assert_eq!(report.spent, if all_roles_paid { "112" } else { "102" });
        assert_eq!(report.refunded, if all_roles_paid { "0" } else { "10" });
        assert_eq!(report.reserved, "0");
        let provider = book.account(&key(2)).unwrap();
        assert_eq!(
            provider
                .totals
                .as_ref()
                .unwrap()
                .report(provider.available)
                .unwrap()
                .received,
            "96"
        );
        while book.height() <= funding.final_deadline + RETIRED_HOLD_GRACE_BLOCKS {
            block(&mut book, vec![]);
        }
        assert_eq!(book.reservations().count(), 0);
        assert_eq!(
            book.account(&key(1))
                .unwrap()
                .totals
                .as_ref()
                .unwrap()
                .report(book.account(&key(1)).unwrap().available)
                .unwrap(),
            report
        );
        if all_roles_paid {
            assert_eq!(book.account(&key(1)).unwrap().available, 0);
        }
        let recovered = base
            .restore_local_checkpoint(&book.local_checkpoint(), &book.state_root())
            .unwrap();
        assert_eq!(recovered.state_root(), book.state_root());
        assert!(block(&mut book, vec![original_funding])[0].is_err());
        book.check_conservation().unwrap();
    }
}
