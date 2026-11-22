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
    let mut a = Assignment {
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
    a.reviewers.sort();
    a.adjudicators.sort();
    let mut lines = Vec::new();
    for (role, members) in [
        (1, vec![key(2)]),
        (2, a.reviewers.clone()),
        (3, a.adjudicators.clone()),
    ] {
        for payee in members {
            lines.push(RoleLine {
                role,
                terms: Some(Line {
                    work_id: vec![(lines.len() + 1) as u8; 32],
                    payee,
                    policy: a.policy.clone(),
                    job_commitment: vec![8; 32],
                    maximum_units: if role == 1 { 32 } else { 1 },
                    price_numerator: if role == 1 { 3 } else { 2 },
                    price_denominator: 1,
                }),
            });
        }
    }
    let f = Funding {
        version: 1,
        genesis: a.genesis.clone(),
        payer: key(1),
        sequence: 1,
        intent: vec![9; 32],
        assignment: a.id().unwrap(),
        job: vec![8; 32],
        provider: key(2),
        lines,
        maximum_debit: 112,
        provider_deadline: 10,
        review_deadline: 20,
        final_deadline: 30,
        reservation_genesis: vec![10; 32],
    };
    (a, f)
}
fn signed(f: &Funding) -> Vec<u8> {
    SignedFunding {
        funding: Some(f.clone()),
        signature: SigningKey::from_bytes(&[1; 32])
            .sign(&signing_bytes(f))
            .to_bytes()
            .to_vec(),
    }
    .encode_to_vec()
}
fn rejected(a: &Assignment, f: &Funding) {
    assert!(ValidatedFunding::verify(&signed(f), a, 1).is_err());
}
#[test]
fn payer_authorizes_all_compute_review_and_recovery_shares() {
    let (a, f) = fixture();
    let verified = ValidatedFunding::verify(&signed(&f), &a, 1).unwrap();
    assert_eq!(verified.reserved(), 112);
    assert_eq!(verified.line_caps(), &[96, 2, 2, 2, 2, 2, 2, 2, 2]);
    assert_eq!(verified.terms(), &f);
    assert_eq!(a.review_quorum().unwrap(), 3);
    assert_eq!(a.adjudication_quorum().unwrap(), 3);
    let mut ceiling = f.clone();
    ceiling.maximum_debit = 111;
    rejected(&a, &ceiling);
    let mut missing = f.clone();
    missing.lines.pop();
    rejected(&a, &missing);
    // Reviewers need no input balance; the atomic ledger, not this envelope,
    // must reserve the payer's finite 112-unit budget before any start.
}

#[test]
fn unsigned_decision_preview_validates_terms_without_granting_signature_authority() {
    let (a, mut f) = fixture();
    f.version = 2;
    let preview = ValidatedFunding::verify_unsigned_decision(f.clone(), &a, 1).unwrap();
    assert_eq!(preview.reserved(), 112);
    assert_eq!(preview.terms(), &f);

    let mut wrong_assignment = f.clone();
    wrong_assignment.assignment[0] ^= 1;
    assert!(ValidatedFunding::verify_unsigned_decision(wrong_assignment, &a, 1).is_err());
    let mut over_budget = f;
    over_budget.maximum_debit = 111;
    assert!(ValidatedFunding::verify_unsigned_decision(over_budget, &a, 1).is_err());
}
#[test]
fn assignment_and_payer_signature_bind_every_term() {
    let (a, f) = fixture();
    let mut tx = SignedFunding::decode(signed(&f).as_slice()).unwrap();
    tx.funding.as_mut().unwrap().maximum_debit += 1;
    assert!(ValidatedFunding::verify(&tx.encode_to_vec(), &a, 1).is_err());
    let mut foreign = a.clone();
    foreign.genesis[0] ^= 1;
    rejected(&foreign, &f);
    let mut rotated = a.clone();
    rotated.epoch += 1;
    rejected(&rotated, &f);
    let mut changed = a.clone();
    changed.runtime[0] ^= 1;
    rejected(&changed, &f);
    let mut unknown = f.clone();
    unknown.version = 2;
    rejected(&a, &unknown);
    let mut noncanonical = signed(&f);
    noncanonical.extend([0x78, 1]);
    assert!(ValidatedFunding::verify(&noncanonical, &a, 1).is_err());
    assert!(ValidatedFunding::verify(&vec![0; MAX_FUNDING_BYTES + 1], &a, 1).is_err());
}
#[test]
fn role_collisions_unassigned_workers_and_duplicate_work_fail() {
    let (a, f) = fixture();
    let mut collision = a.clone();
    collision.adjudicators = collision.reviewers.clone();
    assert!(collision.id().is_err());
    let mut too_small = a.clone();
    too_small.reviewers.pop();
    assert!(too_small.id().is_err());
    for replacement in [key(1), key(2), key(12)] {
        let mut altered = f.clone();
        altered.lines[1].terms.as_mut().unwrap().payee = replacement;
        rejected(&a, &altered);
    }
    let mut duplicate = f.clone();
    duplicate.lines[1].terms.as_mut().unwrap().work_id =
        duplicate.lines[0].terms.as_ref().unwrap().work_id.clone();
    rejected(&a, &duplicate);
    let mut wrong_job = f.clone();
    wrong_job.lines[1].terms.as_mut().unwrap().job_commitment[0] ^= 1;
    rejected(&a, &wrong_job);
    let mut permuted = f.clone();
    permuted.lines.swap(1, 2);
    rejected(&a, &permuted);
    let mut self_work = f.clone();
    self_work.provider = key(1);
    rejected(&a, &self_work);
}
#[test]
fn arithmetic_and_decision_units_are_bounded() {
    let (a, f) = fixture();
    for (n, d, u) in [(1, 0, 1), (u64::MAX, 1, u64::MAX), (0, 1, 1)] {
        let mut bad = f.clone();
        let line = bad.lines[0].terms.as_mut().unwrap();
        line.price_numerator = n;
        line.price_denominator = d;
        line.maximum_units = u;
        rejected(&a, &bad);
    }
    let mut overflow = f.clone();
    overflow.maximum_debit = u64::MAX;
    let line = overflow.lines[0].terms.as_mut().unwrap();
    line.maximum_units = 1;
    line.price_numerator = u64::MAX;
    rejected(&a, &overflow);
    let mut repetitions = f.clone();
    repetitions.lines[1].terms.as_mut().unwrap().maximum_units = 2;
    rejected(&a, &repetitions);
    let mut fraction = f.clone();
    fraction.lines[0].terms.as_mut().unwrap().price_denominator = 5;
    assert_eq!(
        ValidatedFunding::verify(&signed(&fraction), &a, 1)
            .unwrap()
            .reserved(),
        19 + 16
    );
}
#[test]
fn deadline_window_preserves_review_challenge_and_resolution_time() {
    let (a, f) = fixture();
    assert!(ValidatedFunding::verify(&signed(&f), &a, 10).is_err());
    assert!(ValidatedFunding::verify(&signed(&f), &a, u64::MAX).is_err());
    let mut no_review = f.clone();
    no_review.provider_deadline = 20;
    rejected(&a, &no_review);
    let mut no_resolution = f.clone();
    no_resolution.final_deadline = 25;
    rejected(&a, &no_resolution);
    let mut unbounded = f.clone();
    unbounded.final_deadline = 102;
    rejected(&a, &unbounded);
    let mut overflow = f.clone();
    overflow.review_deadline = u64::MAX;
    rejected(&a, &overflow);
}

fn book(amount: u64) -> (ReservationBook, Funding) {
    let (assignment, mut funding) = fixture();
    let genesis = ReservationGenesis {
        version: 1,
        assignment: Some(assignment),
        allocations: vec![dainet_settlement::wire::Allocation {
            account: key(1),
            amount,
        }],
    };
    let book = ReservationBook::from_genesis(&genesis.encode_to_vec()).unwrap();
    funding.reservation_genesis = book.genesis_id().to_vec();
    (book, funding)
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
#[test]
fn atomic_reservation_prevents_concurrent_spending_and_mints_no_newcomer_balance() {
    let (mut b, f) = book(120);
    let mut second = f.clone();
    second.sequence = 2;
    second.intent = vec![12; 32];
    for role in &mut second.lines {
        role.terms.as_mut().unwrap().work_id[0] += 40;
    }
    let outcomes = block(&mut b, vec![signed(&f), signed(&second)]);
    assert!(outcomes[0].is_ok());
    assert!(outcomes[1].is_err());
    assert_eq!(b.account(&key(1)).unwrap().available, 8);
    assert_eq!(b.account(&key(1)).unwrap().sequence, 1);
    assert_eq!(b.reserved(&f.intent), Some(112));
    assert_eq!(b.reserved(&second.intent), None);
    for n in 2..11 {
        assert_eq!(b.account(&key(n)).unwrap().available, 0);
    }
    b.check_conservation().unwrap();
    let before = b.account(&key(1)).unwrap().clone();
    assert!(block(&mut b, vec![signed(&f)])[0].is_err());
    assert_eq!(b.account(&key(1)).unwrap(), &before);
}
#[test]
fn expiration_requires_ordered_progress_and_retains_work_replay_tombstones() {
    let (mut b, f) = book(120);
    assert!(block(&mut b, vec![signed(&f)])[0].is_ok());
    let before = b.state_root();
    let jump = dainet_settlement::wire::OrderedBlock {
        height: 30,
        transactions: vec![],
    };
    assert!(b.apply_ordered_block(&jump.encode_to_vec()).is_err());
    assert_eq!(before, b.state_root());
    while b.height() < 29 {
        block(&mut b, vec![]);
    }
    assert_eq!(b.account(&key(1)).unwrap().available, 8);
    block(&mut b, vec![]);
    assert_eq!(b.account(&key(1)).unwrap().available, 120);
    assert_eq!(b.reserved(&f.intent), Some(0));
    let mut replay = f.clone();
    replay.sequence = 2;
    replay.intent = vec![13; 32];
    replay.provider_deadline = 40;
    replay.review_deadline = 50;
    replay.final_deadline = 60;
    assert!(block(&mut b, vec![signed(&replay)])[0].is_err());
    assert_eq!(b.account(&key(1)).unwrap().available, 120);
    assert_eq!(b.account(&key(1)).unwrap().sequence, 1);
    b.check_conservation().unwrap();
}
#[test]
fn allocation_history_is_bound_and_ordered_replay_is_deterministic() {
    let (mut first, f) = book(120);
    let (mut second, _) = book(121);
    assert_ne!(first.genesis_id(), second.genesis_id());
    assert!(block(&mut second, vec![signed(&f)])[0].is_err());
    let (mut replay, _) = book(120);
    let sequence = vec![vec![signed(&f)], vec![signed(&f)], vec![]];
    for txs in sequence {
        let a = block(&mut first, txs.clone());
        let b = block(&mut replay, txs);
        assert_eq!(
            a.iter().map(Result::is_ok).collect::<Vec<_>>(),
            b.iter().map(Result::is_ok).collect::<Vec<_>>()
        );
        assert_eq!(first.state_root(), replay.state_root());
    }
}

fn controlled_book() -> (ReservationBook, Funding) {
    let (assignment, mut f) = fixture();
    let g = ReservationGenesis {
        version: 2,
        assignment: Some(assignment),
        allocations: vec![dainet_settlement::wire::Allocation {
            account: key(1),
            amount: 120,
        }],
    };
    let mut b = ReservationBook::from_genesis(&g.encode_to_vec()).unwrap();
    f.reservation_genesis = b.genesis_id().to_vec();
    let op = Operation {
        action: Some(operation::Action::Fund(signed(&f))),
    }
    .encode_to_vec();
    assert!(block(&mut b, vec![op])[0].is_ok());
    (b, f)
}
fn control(b: &ReservationBook, f: &Funding, who: u8, action: u32, result: Vec<u8>) -> Vec<u8> {
    let work = if action == 2 {
        vec![]
    } else {
        f.lines
            .iter()
            .find_map(|r| {
                r.terms
                    .as_ref()
                    .filter(|t| t.payee == key(who))
                    .map(|t| t.work_id.clone())
            })
            .unwrap()
    };
    let c = Control {
        genesis: b.genesis_id().to_vec(),
        issuer: key(who),
        sequence: b.account(&key(who)).unwrap().sequence + 1,
        intent: f.intent.clone(),
        action,
        work_id: work,
        nonce: if action == 2 { vec![] } else { vec![who; 32] },
        result,
    };
    Operation {
        action: Some(operation::Action::Control(SignedControl {
            signature: SigningKey::from_bytes(&[who; 32])
                .sign(&control_signing_bytes(&c))
                .to_bytes()
                .to_vec(),
            command: Some(c),
        })),
    }
    .encode_to_vec()
}
#[test]
fn ordered_roles_require_provider_start_and_result_then_deduplicate() {
    let (mut b, f) = controlled_book();
    let early = control(&b, &f, 3, 1, vec![]);
    assert!(block(&mut b, vec![early])[0].is_err());
    let unstarted = control(&b, &f, 2, 3, vec![41; 32]);
    assert!(block(&mut b, vec![unstarted])[0].is_err());
    let start = control(&b, &f, 2, 1, vec![]);
    assert!(block(&mut b, vec![start.clone()])[0].is_ok());
    assert!(block(&mut b, vec![start])[0].is_err());
    let again = control(&b, &f, 2, 1, vec![]);
    assert!(block(&mut b, vec![again])[0].is_err());
    let result = control(&b, &f, 2, 3, vec![41; 32]);
    assert!(block(&mut b, vec![result])[0].is_ok());
    let review = control(&b, &f, 3, 1, vec![]);
    assert!(block(&mut b, vec![review])[0].is_ok());
    assert_eq!(b.reservations().next().unwrap().1.starts.len(), 2);
    assert_eq!(b.reserved(&f.intent), Some(112));
    assert_eq!(b.account(&key(2)).unwrap().available, 0);
    b.check_conservation().unwrap();
}
#[test]
fn cancellation_order_preserves_only_existing_started_opportunities() {
    for cancel_first in [true, false] {
        let (mut b, f) = controlled_book();
        let start = control(&b, &f, 2, 1, vec![]);
        let cancel = control(&b, &f, 1, 2, vec![]);
        let outcomes = block(
            &mut b,
            if cancel_first {
                vec![cancel, start]
            } else {
                vec![start, cancel]
            },
        );
        assert!(outcomes[0].is_ok());
        assert_eq!(outcomes[1].is_ok(), !cancel_first);
        assert!(b.reservations().next().unwrap().1.cancelled);
        let result = control(&b, &f, 2, 3, vec![42; 32]);
        assert_eq!(block(&mut b, vec![result])[0].is_ok(), !cancel_first);
        let review = control(&b, &f, 3, 1, vec![]);
        assert!(block(&mut b, vec![review])[0].is_err());
        while b.height() < f.final_deadline {
            block(&mut b, vec![]);
        }
        assert_eq!(b.account(&key(1)).unwrap().available, 120);
        assert_eq!(b.account(&key(2)).unwrap().available, 0);
        b.check_conservation().unwrap();
    }
}
#[test]
fn conflicting_result_stops_new_reviews_without_replacing_original() {
    let (mut b, f) = controlled_book();
    let start = control(&b, &f, 2, 1, vec![]);
    assert!(block(&mut b, vec![start])[0].is_ok());
    let result = control(&b, &f, 2, 3, vec![43; 32]);
    assert!(block(&mut b, vec![result])[0].is_ok());
    let changed = control(&b, &f, 2, 3, vec![44; 32]);
    assert!(block(&mut b, vec![changed])[0].is_ok());
    let r = b.reservations().next().unwrap().1;
    assert_eq!(r.result, vec![43; 32]);
    assert_eq!(r.result_conflict, vec![44; 32]);
    let review = control(&b, &f, 3, 1, vec![]);
    assert!(block(&mut b, vec![review])[0].is_err());
    let third = control(&b, &f, 2, 3, vec![45; 32]);
    assert!(block(&mut b, vec![third])[0].is_err());
}
#[test]
fn control_signatures_genesis_roles_and_old_rules_fail_closed() {
    let (mut b, f) = controlled_book();
    let valid = control(&b, &f, 2, 1, vec![]);
    for change in 0..3 {
        let mut op = Operation::decode(valid.as_slice()).unwrap();
        let Some(operation::Action::Control(s)) = op.action.as_mut() else {
            unreachable!()
        };
        let c = s.command.as_mut().unwrap();
        match change {
            0 => c.genesis[0] ^= 1,
            1 => c.work_id[0] ^= 1,
            _ => c.nonce = vec![0; 32],
        }
        s.signature = SigningKey::from_bytes(&[2; 32])
            .sign(&control_signing_bytes(c))
            .to_bytes()
            .to_vec();
        assert!(block(&mut b, vec![op.encode_to_vec()])[0].is_err());
    }
    let mut malformed = valid.clone();
    *malformed.last_mut().unwrap() ^= 1;
    assert!(block(&mut b, vec![malformed])[0].is_err());
    let adjudicate = control(&b, &f, 7, 1, vec![]);
    assert!(block(&mut b, vec![adjudicate])[0].is_err());
    let (mut legacy, _) = book(120);
    assert!(block(&mut legacy, vec![valid])[0].is_err());
    assert_eq!(b.account(&key(2)).unwrap().sequence, 0);
}
