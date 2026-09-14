use dainet_settlement::{
    attestation_signing_bytes, transaction_signing_bytes,
    wire::{command::Action, *},
    Event, Settlement,
};
use ed25519_dalek::{Signer, SigningKey};
use prost::Message;

fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}
fn public(k: &SigningKey) -> Vec<u8> {
    k.verifying_key().to_bytes().to_vec()
}
fn genesis(amount: u64) -> Genesis {
    let mut verifiers: Vec<_> = (10..14).map(|n| public(&key(n))).collect();
    verifiers.sort();
    Genesis {
        version: 1,
        network: vec![9; 32],
        allocations: vec![Allocation {
            account: public(&key(1)),
            amount,
        }],
        policies: vec![VerificationPolicy {
            id: vec![3; 32],
            work_class: 1,
            verifiers,
            suite: vec![4; 32],
        }],
        challenge_blocks: 2,
        maximum_hold_blocks: 100,
    }
}
fn app(amount: u64) -> Settlement {
    Settlement::from_genesis(&genesis(amount).encode_to_vec()).unwrap()
}
fn terms(id: u8, max: u64) -> OpenHold {
    OpenHold {
        intent: vec![id; 32],
        lines: vec![Line {
            work_id: vec![id + 1; 32],
            payee: public(&key(2)),
            policy: vec![3; 32],
            job_commitment: vec![7; 32],
            maximum_units: max,
            price_numerator: 1,
            price_denominator: 1,
        }],
        maximum_debit: max,
        claim_deadline: 30,
        expiry: 40,
    }
}
fn tx(s: &Settlement, who: u8, action: Action) -> Vec<u8> {
    let signer = key(who);
    let command = Command {
        genesis: s.genesis_id().to_vec(),
        issuer: public(&signer),
        sequence: s.next_sequence(&public(&signer)).unwrap(),
        valid_until: 90,
        action: Some(action),
    };
    Transaction {
        signature: signer
            .sign(&transaction_signing_bytes(&command))
            .to_bytes()
            .to_vec(),
        command: Some(command),
    }
    .encode_to_vec()
}
fn block(s: &mut Settlement, transactions: Vec<Vec<u8>>) -> Vec<Event> {
    let events = s
        .apply_ordered_block(
            &OrderedBlock {
                height: s.height() + 1,
                transactions,
            }
            .encode_to_vec(),
        )
        .unwrap();
    s.check_conservation().unwrap();
    events
}
fn submit(s: &mut Settlement, who: u8, action: Action) -> Vec<Event> {
    let bytes = tx(s, who, action);
    block(s, vec![bytes])
}
fn accepted(events: &[Event]) {
    assert!(events.contains(&Event::Accepted), "{events:?}");
    assert!(
        !events.iter().any(|e| matches!(e, Event::Rejected(_))),
        "{events:?}"
    );
}
fn rejected(events: &[Event]) {
    assert!(
        events.iter().any(|e| matches!(e, Event::Rejected(_))),
        "{events:?}"
    );
}
fn certificate(s: &Settlement, id: u8, units: u64) -> Certificate {
    sign_certificate(Attestation {
        verification_epoch: 0,
        genesis: s.genesis_id().to_vec(),
        intent: vec![id; 32],
        work_id: vec![id + 1; 32],
        cumulative_units: units,
        result: vec![20; 32],
        evidence: vec![21; 32],
        decision: 1,
        dispute: Vec::new(),
    })
}
fn sign_certificate(a: Attestation) -> Certificate {
    let mut votes: Vec<_> = (10..13)
        .map(|n| Vote {
            key: public(&key(n)),
            signature: key(n)
                .sign(&attestation_signing_bytes(&a))
                .to_bytes()
                .to_vec(),
        })
        .collect();
    votes.sort_by(|a, b| a.key.cmp(&b.key));
    Certificate {
        attestation: Some(a),
        votes,
    }
}
fn advance(s: &mut Settlement, height: u64) {
    while s.height() < height {
        block(s, vec![]);
    }
}

#[test]
fn serialized_concurrent_spends_replay_and_conservation() {
    let mut s = app(100);
    let a = tx(&s, 1, Action::Open(terms(30, 70)));
    let b = tx(&s, 1, Action::Open(terms(40, 70)));
    let events = block(&mut s, vec![a.clone(), b]);
    assert_eq!(events.iter().filter(|e| **e == Event::Accepted).count(), 1);
    assert_eq!(s.available(&public(&key(1))), 30);
    rejected(&block(&mut s, vec![a]));
    rejected(&submit(&mut s, 1, Action::Open(terms(40, 70))));
    assert_eq!(s.next_sequence(&public(&key(1))).unwrap(), 2);
    advance(&mut s, 40);
    assert_eq!(s.available(&public(&key(1))), 100);
    rejected(&submit(&mut s, 1, Action::Open(terms(30, 70))));
}
#[test]
fn newcomer_earns_from_funded_work_without_registration_or_faucet() {
    let mut s = app(100);
    assert_eq!(s.available(&public(&key(2))), 0);
    assert_eq!(s.next_sequence(&public(&key(2))).unwrap(), 1);
    accepted(&submit(&mut s, 1, Action::Open(terms(30, 60))));
    let c = certificate(&s, 30, 50);
    accepted(&submit(&mut s, 2, Action::Claim(c.clone())));
    assert_eq!(s.available(&public(&key(2))), 0);
    accepted(&submit(&mut s, 2, Action::Claim(c.clone()))); // same business claim: no new payment
    advance(&mut s, 4);
    assert_eq!(s.available(&public(&key(2))), 50);
    rejected(&submit(&mut s, 2, Action::Claim(c)));
    advance(&mut s, 40);
    assert_eq!(s.available(&public(&key(1))), 50);
    assert_eq!(s.total_supply(), 100);
}
#[test]
fn cumulative_rounding_and_line_caps_prevent_fragmentation_rewards() {
    let mut s = app(100);
    let mut t = terms(30, 3);
    t.lines[0].price_numerator = 2;
    t.lines[0].price_denominator = 3;
    t.maximum_debit = 2;
    accepted(&submit(&mut s, 1, Action::Open(t)));
    for units in 1..=3 {
        let c = certificate(&s, 30, units);
        accepted(&submit(&mut s, 2, Action::Claim(c)));
        let at = s.height() + 2;
        advance(&mut s, at);
    }
    assert_eq!(s.available(&public(&key(2))), 2);
    let c = certificate(&s, 30, 4);
    rejected(&submit(&mut s, 2, Action::Claim(c)));
    let mut reused = terms(40, 1);
    reused.lines[0].work_id = vec![31; 32];
    rejected(&submit(&mut s, 1, Action::Open(reused)));
}
#[test]
fn arithmetic_unknown_policy_and_genesis_bounds_fail_atomically() {
    let mut g = genesis(u64::MAX);
    g.allocations.push(Allocation {
        account: public(&key(2)),
        amount: 1,
    });
    g.allocations.sort_by(|a, b| a.account.cmp(&b.account));
    assert!(Settlement::from_genesis(&g.encode_to_vec()).is_err());
    let mut g = genesis(1);
    g.challenge_blocks = u64::MAX;
    assert!(Settlement::from_genesis(&g.encode_to_vec()).is_err());
    g = genesis(1);
    g.policies[0].work_class = 2;
    assert!(Settlement::from_genesis(&g.encode_to_vec()).is_err());
    let mut s = app(100);
    let mut t = terms(30, u64::MAX);
    t.lines[0].price_numerator = u64::MAX;
    rejected(&submit(&mut s, 1, Action::Open(t)));
    let mut t = terms(30, 2);
    t.lines[0].price_denominator = 0;
    rejected(&submit(&mut s, 1, Action::Open(t)));
    let mut t = terms(30, 2);
    t.lines[0].policy = vec![99; 32];
    rejected(&submit(&mut s, 1, Action::Open(t)));
    assert_eq!(s.available(&public(&key(1))), 100);
    assert_eq!(s.next_sequence(&public(&key(1))).unwrap(), 1);
}
#[test]
fn verification_needs_independent_quorum_and_exact_scope() {
    let mut s = app(100);
    accepted(&submit(&mut s, 1, Action::Open(terms(30, 50))));
    let c = certificate(&s, 30, 40);
    let mut bad = c.clone();
    bad.votes.truncate(2);
    rejected(&submit(&mut s, 2, Action::Claim(bad)));
    let mut bad = c.clone();
    bad.votes[0] = bad.votes[1].clone();
    rejected(&submit(&mut s, 2, Action::Claim(bad)));
    let mut bad = c.clone();
    bad.attestation.as_mut().unwrap().result[0] ^= 1;
    rejected(&submit(&mut s, 2, Action::Claim(bad)));
    let mut bad = c.clone();
    bad.attestation.as_mut().unwrap().genesis = vec![77; 32];
    let bad = sign_certificate(bad.attestation.unwrap());
    rejected(&submit(&mut s, 2, Action::Claim(bad)));
    let mut bad = c.clone();
    bad.votes = (1..=2)
        .map(|n| Vote {
            key: public(&key(n)),
            signature: key(n)
                .sign(&attestation_signing_bytes(
                    bad.attestation.as_ref().unwrap(),
                ))
                .to_bytes()
                .to_vec(),
        })
        .collect();
    rejected(&submit(&mut s, 2, Action::Claim(bad)));
    let mut t = terms(40, 1);
    t.lines[0].payee = public(&key(10));
    rejected(&submit(&mut s, 1, Action::Open(t)));
    assert_eq!(s.available(&public(&key(2))), 0);
}
#[test]
fn scoped_dispute_blocks_only_pending_line_until_reviewed_quorum() {
    let mut s = app(100);
    accepted(&submit(&mut s, 1, Action::Open(terms(30, 50))));
    let c = certificate(&s, 30, 40);
    accepted(&submit(&mut s, 2, Action::Claim(c.clone())));
    let d = Dispute {
        intent: vec![30; 32],
        work_id: vec![31; 32],
        evidence: vec![55; 32],
    };
    let outsider = tx(&s, 3, Action::Challenge(d.clone()));
    let payer = tx(&s, 1, Action::Challenge(d.clone()));
    let events = block(&mut s, vec![outsider, payer]);
    rejected(&events);
    assert!(events.contains(&Event::Accepted));
    assert_eq!(s.available(&public(&key(1))), 50);
    let mut a = c.attestation.unwrap();
    a.dispute = d.evidence;
    let resolution = sign_certificate(a);
    rejected(&submit(&mut s, 10, Action::Resolve(resolution.clone()))); // height4, review until5
    accepted(&submit(&mut s, 10, Action::Resolve(resolution)));
    advance(&mut s, 6);
    assert_eq!(s.available(&public(&key(2))), 40);
    assert_eq!(s.available(&public(&key(1))), 50);
}
#[test]
fn conflicting_certificates_dispute_and_expiry_refunds_without_silent_payment() {
    let mut s = app(100);
    accepted(&submit(&mut s, 1, Action::Open(terms(30, 50))));
    let c = certificate(&s, 30, 40);
    accepted(&submit(&mut s, 2, Action::Claim(c.clone())));
    let mut a = c.attestation.unwrap();
    a.result = vec![88; 32];
    accepted(&submit(&mut s, 2, Action::Claim(sign_certificate(a))));
    assert!(!s.hold(&[30; 32]).unwrap().lines[0]
        .pending
        .as_ref()
        .unwrap()
        .dispute
        .is_empty());
    advance(&mut s, 40);
    assert_eq!(s.available(&public(&key(1))), 100);
    assert_eq!(s.available(&public(&key(2))), 0);
    assert!(s.hold(&[30; 32]).unwrap().lines[0].pending.is_some());
}
#[test]
fn cancellation_preserves_existing_claim_and_rejects_new_work() {
    let mut s = app(100);
    accepted(&submit(&mut s, 1, Action::Open(terms(30, 60))));
    let c = certificate(&s, 30, 40);
    accepted(&submit(&mut s, 2, Action::Claim(c)));
    accepted(&submit(
        &mut s,
        1,
        Action::Cancel(Cancel {
            intent: vec![30; 32],
        }),
    ));
    advance(&mut s, 4);
    assert_eq!(s.available(&public(&key(1))), 60);
    assert_eq!(s.available(&public(&key(2))), 40);
    let c = certificate(&s, 30, 50);
    rejected(&submit(&mut s, 2, Action::Claim(c)));
}
#[test]
fn transaction_domain_foreign_network_and_malformed_block_do_not_mutate_state() {
    let mut s = app(100);
    let good = tx(&s, 1, Action::Open(terms(30, 10)));
    let root = s.state_root();
    let bad = OrderedBlock {
        height: 2,
        transactions: vec![good.clone()],
    }
    .encode_to_vec();
    assert!(s.apply_ordered_block(&bad).is_err());
    assert_eq!(s.state_root(), root);
    let mut t = Transaction::decode(good.as_slice()).unwrap();
    t.signature = key(1)
        .sign(&t.command.as_ref().unwrap().encode_to_vec())
        .to_bytes()
        .to_vec();
    rejected(&block(&mut s, vec![t.encode_to_vec()]));
    let mut t = Transaction::decode(good.as_slice()).unwrap();
    t.command.as_mut().unwrap().genesis = vec![8; 32];
    t.signature = key(1)
        .sign(&transaction_signing_bytes(t.command.as_ref().unwrap()))
        .to_bytes()
        .to_vec();
    rejected(&block(&mut s, vec![t.encode_to_vec()]));
    assert_eq!(s.available(&public(&key(1))), 100);
    assert_eq!(s.next_sequence(&public(&key(1))).unwrap(), 1);
}
#[test]
fn ordered_replay_has_same_state_without_asserting_finality() {
    let mut a = app(100);
    let mut b = app(100);
    let first = OrderedBlock {
        height: 1,
        transactions: vec![tx(&a, 1, Action::Open(terms(30, 80)))],
    }
    .encode_to_vec();
    a.apply_ordered_block(&first).unwrap();
    b.apply_ordered_block(&first).unwrap();
    let c = certificate(&a, 30, 60);
    let second = OrderedBlock {
        height: 2,
        transactions: vec![tx(&a, 2, Action::Claim(c))],
    }
    .encode_to_vec();
    a.apply_ordered_block(&second).unwrap();
    b.apply_ordered_block(&second).unwrap();
    advance(&mut a, 40);
    advance(&mut b, 40);
    assert_eq!(a.state_root(), b.state_root());
}

#[test]
fn rejected_dispute_late_claim_and_expired_transaction_release_no_rewards() {
    let mut s = app(100);
    accepted(&submit(&mut s, 1, Action::Open(terms(30, 50))));
    let c = certificate(&s, 30, 40);
    accepted(&submit(&mut s, 2, Action::Claim(c.clone())));
    accepted(&submit(
        &mut s,
        1,
        Action::Challenge(Dispute {
            intent: vec![30; 32],
            work_id: vec![31; 32],
            evidence: vec![55; 32],
        }),
    ));
    advance(&mut s, 4);
    let mut a = c.attestation.unwrap();
    a.decision = 2;
    a.dispute = vec![55; 32];
    accepted(&submit(&mut s, 10, Action::Resolve(sign_certificate(a))));
    assert!(s.hold(&[30; 32]).unwrap().lines[0].pending.is_none());
    let c = certificate(&s, 30, 40);
    rejected(&submit(&mut s, 2, Action::Claim(c))); // rejected certificate cannot reopen payment
    advance(&mut s, 30);
    let c = certificate(&s, 30, 40);
    rejected(&submit(&mut s, 2, Action::Claim(c)));
    let bytes = tx(
        &s,
        1,
        Action::Cancel(Cancel {
            intent: vec![30; 32],
        }),
    );
    let mut t = Transaction::decode(bytes.as_slice()).unwrap();
    t.command.as_mut().unwrap().valid_until = s.height();
    t.signature = key(1)
        .sign(&transaction_signing_bytes(t.command.as_ref().unwrap()))
        .to_bytes()
        .to_vec();
    rejected(&block(&mut s, vec![t.encode_to_vec()]));
    advance(&mut s, 40);
    assert_eq!(s.available(&public(&key(1))), 100);
    assert_eq!(s.available(&public(&key(2))), 0);
}

#[test]
fn multi_payee_route_shares_exact_parent_cap_and_cannot_spend_another_line() {
    let mut s = app(100);
    let mut t = terms(30, 40);
    let mut second = t.lines[0].clone();
    second.work_id = vec![32; 32];
    second.payee = public(&key(3));
    second.maximum_units = 60;
    t.lines.push(second);
    t.maximum_debit = 100;
    accepted(&submit(&mut s, 1, Action::Open(t)));
    let mut over = certificate(&s, 30, 41);
    rejected(&submit(&mut s, 2, Action::Claim(over.clone())));
    over.attestation.as_mut().unwrap().work_id = vec![32; 32];
    let valid_other = sign_certificate(over.attestation.unwrap());
    rejected(&submit(&mut s, 2, Action::Claim(valid_other.clone())));
    accepted(&submit(&mut s, 3, Action::Claim(valid_other)));
    let c = certificate(&s, 30, 40);
    accepted(&submit(&mut s, 2, Action::Claim(c)));
    advance(&mut s, 10);
    assert_eq!(s.available(&public(&key(2))), 40);
    assert_eq!(s.available(&public(&key(3))), 41);
    assert_eq!(s.hold(&[30; 32]).unwrap().remaining, 19);
    advance(&mut s, 40);
    assert_eq!(s.available(&public(&key(1))), 19);
}

fn committee(range: std::ops::Range<u8>) -> Vec<Vec<u8>> {
    let mut keys: Vec<_> = range.map(|n| public(&key(n))).collect();
    keys.sort();
    keys
}
fn signed_by(a: Attestation, signers: &[u8]) -> Certificate {
    let mut votes: Vec<_> = signers
        .iter()
        .map(|n| Vote {
            key: public(&key(*n)),
            signature: key(*n)
                .sign(&attestation_signing_bytes(&a))
                .to_bytes()
                .to_vec(),
        })
        .collect();
    votes.sort_by(|a, b| a.key.cmp(&b.key));
    Certificate {
        attestation: Some(a),
        votes,
    }
}
#[test]
fn governed_authority_rejects_rollback_gaps_stale_keys_and_stale_epochs() {
    let mut s = app(100);
    let root = s.state_root();
    assert!(s.apply_governance_authority(0, committee(20..24)).is_err());
    assert_eq!(s.state_root(), root);
    s.apply_governance_authority(0, committee(10..14)).unwrap();
    accepted(&submit(&mut s, 1, Action::Open(terms(30, 60))));
    let old = certificate(&s, 30, 40);
    s.apply_governance_authority(1, committee(20..24)).unwrap();
    let root = s.state_root();
    for (epoch, keys) in [
        (0, committee(10..14)),
        (1, committee(10..14)),
        (3, committee(20..24)),
    ] {
        assert!(s.apply_governance_authority(epoch, keys).is_err());
        assert_eq!(s.state_root(), root);
    }
    s.apply_governance_authority(1, committee(20..24)).unwrap();
    assert_eq!(s.state_root(), root);
    rejected(&submit(&mut s, 2, Action::Claim(old.clone())));
    let mut a = old.attestation.unwrap();
    let stale_epoch = signed_by(a.clone(), &[20, 21, 22]);
    rejected(&submit(&mut s, 2, Action::Claim(stale_epoch)));
    a.verification_epoch = 1;
    rejected(&submit(
        &mut s,
        2,
        Action::Claim(sign_certificate(a.clone())),
    ));
    accepted(&submit(
        &mut s,
        2,
        Action::Claim(signed_by(a, &[20, 21, 22])),
    ));
    // The next governance rotation does not cancel an already committed claim.
    s.apply_governance_authority(2, committee(30..34)).unwrap();
    advance(&mut s, 8);
    assert_eq!(s.available(&public(&key(2))), 40);
}
#[test]
fn governed_disputes_use_current_independent_votes_and_keep_rejections() {
    let mut s = app(100);
    s.apply_governance_authority(0, committee(10..14)).unwrap();
    accepted(&submit(&mut s, 1, Action::Open(terms(30, 60))));
    let c = certificate(&s, 30, 40);
    accepted(&submit(&mut s, 2, Action::Claim(c.clone())));
    let d = Dispute {
        intent: vec![30; 32],
        work_id: vec![31; 32],
        evidence: vec![55; 32],
    };
    accepted(&submit(&mut s, 1, Action::Challenge(d.clone())));
    // Payer becomes a validator after the hold opened. Its vote remains forbidden.
    let mut keys = committee(20..23);
    keys.push(public(&key(1)));
    keys.sort();
    s.apply_governance_authority(1, keys).unwrap();
    let mut a = c.attestation.clone().unwrap();
    a.dispute = d.evidence;
    a.decision = 2;
    a.verification_epoch = 1;
    rejected(&submit(
        &mut s,
        20,
        Action::Resolve(signed_by(a.clone(), &[1, 20, 21])),
    ));
    rejected(&submit(
        &mut s,
        10,
        Action::Resolve(signed_by(a.clone(), &[20, 21, 22])),
    ));
    accepted(&submit(
        &mut s,
        20,
        Action::Resolve(signed_by(a, &[20, 21, 22])),
    ));
    s.apply_governance_authority(2, committee(30..34)).unwrap();
    let mut a = c.attestation.unwrap();
    a.verification_epoch = 2;
    a.evidence = vec![99; 32];
    rejected(&submit(
        &mut s,
        2,
        Action::Claim(signed_by(a, &[30, 31, 32])),
    ));
    advance(&mut s, 40);
    assert_eq!(s.available(&public(&key(2))), 0);
    assert_eq!(s.available(&public(&key(1))), 100);
}

fn started_app() -> Settlement {
    let mut g = genesis(100);
    g.version = 2;
    Settlement::from_genesis(&g.encode_to_vec()).unwrap()
}
fn start_request() -> Start {
    let t = terms(30, 70);
    Start {
        intent: t.intent,
        line: t.lines.into_iter().next(),
        nonce: vec![44; 32],
        claim_deadline: t.claim_deadline,
    }
}
#[test]
fn ordered_start_cancel_race_and_zero_balance_provider() {
    for start_first in [false, true] {
        let mut s = started_app();
        accepted(&submit(&mut s, 1, Action::Open(terms(30, 70))));
        assert_eq!(s.available(&public(&key(2))), 0);
        let start = tx(&s, 2, Action::Start(start_request()));
        let cancel = tx(
            &s,
            1,
            Action::Cancel(Cancel {
                intent: vec![30; 32],
            }),
        );
        let events = block(
            &mut s,
            if start_first {
                vec![start.clone(), cancel]
            } else {
                vec![cancel, start.clone()]
            },
        );
        if start_first {
            accepted(&events);
            let hold = s.hold(&[30; 32]).unwrap();
            assert!(!hold.closed && hold.cancelled && hold.remaining == 70);
            assert_eq!(hold.lines[0].started.as_ref().unwrap().nonce, vec![44; 32]);
            assert_eq!(hold.lines[0].started.as_ref().unwrap().height, 2);
            rejected(&block(&mut s, vec![start]));
            let cert = certificate(&s, 30, 8);
            accepted(&submit(&mut s, 2, Action::Claim(cert)));
            advance(&mut s, 6);
            assert_eq!(s.available(&public(&key(2))), 8);
            assert_eq!(s.available(&public(&key(1))), 92);
            assert!(s.hold(&[30; 32]).unwrap().closed);
        } else {
            rejected(&events);
            // Settlement advances refunds before the next block's transactions.
            block(&mut s, vec![]);
            assert!(s.hold(&[30; 32]).unwrap().closed);
            assert!(s.hold(&[30; 32]).unwrap().lines[0].started.is_none());
            assert_eq!(s.available(&public(&key(1))), 100);
            let cert = certificate(&s, 30, 8);
            rejected(&submit(&mut s, 2, Action::Claim(cert)));
        }
        s.check_conservation().unwrap();
    }
}
#[test]
fn start_scope_version_replay_and_unstarted_claim_rejection() {
    let mut legacy = app(100);
    accepted(&submit(&mut legacy, 1, Action::Open(terms(30, 70))));
    rejected(&submit(&mut legacy, 2, Action::Start(start_request())));
    assert!(legacy.hold(&[30; 32]).unwrap().lines[0].started.is_none());
    let mut s = started_app();
    accepted(&submit(&mut s, 1, Action::Open(terms(30, 70))));
    let cert = certificate(&s, 30, 8);
    rejected(&submit(&mut s, 2, Action::Claim(cert)));
    rejected(&submit(&mut s, 3, Action::Start(start_request())));
    for change in 0..7 {
        let mut request = start_request();
        match change {
            0 => request.nonce = vec![0; 32],
            1 => request.line.as_mut().unwrap().job_commitment[0] ^= 1,
            2 => request.line.as_mut().unwrap().price_numerator += 1,
            3 => request.line.as_mut().unwrap().policy[0] ^= 1,
            4 => request.claim_deadline += 1,
            5 => request.intent[0] ^= 1,
            _ => request.line.as_mut().unwrap().maximum_units += 1,
        }
        rejected(&submit(&mut s, 2, Action::Start(request)));
    }
    accepted(&submit(&mut s, 2, Action::Start(start_request())));
    let mut repeated = start_request();
    repeated.nonce = vec![45; 32];
    rejected(&submit(&mut s, 2, Action::Start(repeated)));
    assert_eq!(s.next_sequence(&public(&key(2))).unwrap(), 2);
    assert_eq!(s.available(&public(&key(2))), 0);
}
#[test]
fn cancelled_started_work_has_bounded_claim_and_dispute_windows() {
    for dispute in [false, true] {
        let mut s = started_app();
        accepted(&submit(&mut s, 1, Action::Open(terms(30, 70))));
        accepted(&submit(&mut s, 2, Action::Start(start_request())));
        accepted(&submit(
            &mut s,
            1,
            Action::Cancel(Cancel {
                intent: vec![30; 32],
            }),
        ));
        if dispute {
            let cert = certificate(&s, 30, 8);
            accepted(&submit(&mut s, 2, Action::Claim(cert)));
            accepted(&submit(
                &mut s,
                1,
                Action::Challenge(Dispute {
                    intent: vec![30; 32],
                    work_id: vec![31; 32],
                    evidence: vec![99; 32],
                }),
            ));
            advance(&mut s, 39);
            assert!(!s.hold(&[30; 32]).unwrap().closed);
            advance(&mut s, 40);
        } else {
            advance(&mut s, 30);
            assert!(!s.hold(&[30; 32]).unwrap().closed);
            advance(&mut s, 31);
            let cert = certificate(&s, 30, 8);
            rejected(&submit(&mut s, 2, Action::Claim(cert)));
        }
        assert!(s.hold(&[30; 32]).unwrap().closed);
        assert_eq!(s.available(&public(&key(1))), 100);
        assert_eq!(s.available(&public(&key(2))), 0);
        s.check_conservation().unwrap();
    }
}

#[test]
fn ordered_start_history_replay_preserves_tombstone_and_budget() {
    let mut original = started_app();
    let mut replay = started_app();
    let mut history = Vec::new();
    let open = tx(&original, 1, Action::Open(terms(30, 70)));
    let initial = OrderedBlock {
        height: 1,
        transactions: vec![open],
    }
    .encode_to_vec();
    accepted(&original.apply_ordered_block(&initial).unwrap());
    history.push(initial);
    let started = tx(&original, 2, Action::Start(start_request()));
    let second = OrderedBlock {
        height: 2,
        transactions: vec![started.clone()],
    }
    .encode_to_vec();
    accepted(&original.apply_ordered_block(&second).unwrap());
    history.push(second);
    for bytes in &history {
        accepted(&replay.apply_ordered_block(bytes).unwrap());
    }
    assert_eq!(original.state_root(), replay.state_root());
    rejected(&block(&mut original, vec![started.clone()]));
    rejected(&block(&mut replay, vec![started]));
    assert_eq!(original.state_root(), replay.state_root());
    assert_eq!(replay.hold(&[30; 32]).unwrap().remaining, 70);
    assert_eq!(replay.available(&public(&key(2))), 0);
    advance(&mut replay, 40);
    assert_eq!(replay.available(&public(&key(1))), 100);
    replay.check_conservation().unwrap();
}
