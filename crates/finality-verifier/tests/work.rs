//! Signed synthetic header fixtures plus actual application transitions/proofs.
//! No simulated inference or public-network acceptance is claimed here.
use dainet_finality_verifier::{
    journal::DurableVerifier,
    work::{ReferenceJob, StartSigningProofs, WorkOffer, WorkPolicy},
    Checkpoint, ConsensusLightBlock, TrustPolicy,
};
use dainet_governance::wire as g;
use dainet_identity::Identity;
use dainet_public_application::{Application, Genesis, OrderedBlock, Transaction};
use dainet_settlement::{transaction_signing_bytes, wire as s};
use prost::Message;
use std::{os::unix::fs::PermissionsExt, time::Duration};
use tendermint::Time;
use tendermint_testgen::{Generator, Header, LightBlock, Validator};
fn time(n: i64) -> Time {
    Time::from_unix_timestamp(n, 0).unwrap()
}
fn block(h: Header) -> ConsensusLightBlock {
    let b = LightBlock::new_default_with_header(h).generate().unwrap();
    ConsensusLightBlock::new(b.signed_header, b.validators, b.next_validators, b.provider)
}
fn test_policy() -> TrustPolicy {
    TrustPolicy {
        trusting_period: Duration::from_secs(100),
        clock_drift: Duration::from_secs(1),
    }
}
fn setup() -> (Application, WorkPolicy, WorkOffer, Vec<u8>) {
    let (app, policy, offer, input, _, _) = setup_version(3);
    (app, policy, offer, input)
}
fn setup_version(
    version: u32,
) -> (
    Application,
    WorkPolicy,
    WorkOffer,
    Vec<u8>,
    Vec<Identity>,
    Vec<u8>,
) {
    let mut keys: Vec<_> = (0..6).map(|_| Identity::generate()).collect();
    keys.sort_by_key(Identity::public_key);
    let genesis = Genesis {
        version,
        network: vec![1; 32],
        governance: Some(g::Genesis {
            version: 1,
            network: vec![1; 32],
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
        }),
        settlement: Some(s::Genesis {
            version: if version == 4 { 2 } else { 1 },
            network: vec![1; 32],
            allocations: vec![s::Allocation {
                account: keys[4].public_key().to_vec(),
                amount: 100,
            }],
            policies: vec![s::VerificationPolicy {
                id: vec![2; 32],
                work_class: 1,
                verifiers: keys[..4].iter().map(|k| k.public_key().to_vec()).collect(),
                suite: vec![3; 32],
            }],
            challenge_blocks: 2,
            maximum_hold_blocks: 100,
        }),
    };
    let app = Application::from_genesis(&genesis.encode_to_vec()).unwrap();
    let p = WorkPolicy {
        application_genesis: app.genesis_id().to_vec(),
        provider: keys[5].public_key().to_vec(),
        policy: vec![2; 32],
        suite: vec![3; 32],
        model: vec![4; 32],
        runtime: vec![5; 32],
        maximum_header_age_seconds: 5,
        minimum_claim_lead_blocks: 3,
    };
    let o = WorkOffer {
        intent: [6; 32],
        work_id: [7; 32],
        payer: keys[4].public_key(),
        price_numerator: 3,
        price_denominator: 2,
    };
    let j = ReferenceJob::new(&p, "private prompt".into(), 5).unwrap();
    let command = s::Command {
        genesis: app.settlement().genesis_id().to_vec(),
        issuer: o.payer.to_vec(),
        sequence: 1,
        valid_until: 20,
        action: Some(s::command::Action::Open(s::OpenHold {
            intent: o.intent.to_vec(),
            lines: vec![s::Line {
                work_id: o.work_id.to_vec(),
                payee: p.provider.clone(),
                policy: p.policy.clone(),
                job_commitment: j.commitment().to_vec(),
                maximum_units: 5,
                price_numerator: 3,
                price_denominator: 2,
            }],
            maximum_debit: 7,
            claim_deadline: 20,
            expiry: 30,
        })),
    };
    let input = OrderedBlock {
        height: 1,
        transactions: vec![Transaction {
            kind: 2,
            payload: s::Transaction {
                signature: keys[4].sign(&transaction_signing_bytes(&command)).to_vec(),
                command: Some(command),
            }
            .encode_to_vec(),
        }
        .encode_to_vec()],
    }
    .encode_to_vec();
    (app, p, o, input, keys, genesis.encode_to_vec())
}
#[test]
fn funded_job_requires_successor_and_is_consumed_across_concurrent_clients_and_restart() {
    let (mut app, p, o, input) = setup();
    let dir = std::env::temp_dir().join(format!("dainet-work-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = dir.join("trust.sqlite");
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|s| Validator::new(s).voting_power(1))
        .collect();
    let h = Header::new(&validators)
        .chain_id("work-unit")
        .height(1)
        .time(time(1000))
        .app_hash(app.state_root().to_vec().try_into().unwrap());
    let initial = block(h.clone());
    let pin = Checkpoint {
        chain_id: initial.signed_header.header.chain_id.clone(),
        height: 1,
        block_hash: initial.signed_header.header.hash(),
    };
    let initial = serde_json::to_vec(&initial).unwrap();
    let mut v = DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1000)).unwrap();
    let job = || ReferenceJob::new(&p, "private prompt".into(), 5).unwrap();
    let stale = v.begin_work_check(time(1000)).unwrap();
    assert!(v
        .admit_reference_work(stale, &p, &o, job(), b"", time(1000))
        .is_err());
    let stale_age = v.begin_work_check(time(1000)).unwrap();
    let foreign = v.begin_work_check(time(1000)).unwrap();
    let tampered = v.begin_work_check(time(1000)).unwrap();
    let wrong_job = v.begin_work_check(time(1000)).unwrap();
    let check = v.begin_work_check(time(1000)).unwrap();
    let duplicate = v.begin_work_check(time(1000)).unwrap();
    app.apply_ordered_block(&input).unwrap();
    let proof = app.inclusion_proof(2, &o.intent).unwrap();
    let next = h
        .next()
        .app_hash(app.state_root().to_vec().try_into().unwrap());
    let second = serde_json::to_vec(&block(next.clone())).unwrap();
    v.advance_with_witness(&second, &second, time(1001))
        .unwrap();
    assert!(v
        .admit_reference_work(stale_age, &p, &o, job(), &proof, time(1006))
        .is_err());
    let mut wrong_policy = p.clone();
    wrong_policy.application_genesis[0] ^= 1;
    assert!(v
        .admit_reference_work(foreign, &wrong_policy, &o, job(), &proof, time(1001))
        .is_err());
    let mut corrupt = proof.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 1;
    assert!(v
        .admit_reference_work(tampered, &p, &o, job(), &corrupt, time(1001))
        .is_err());
    let other_job = ReferenceJob::new(&p, "substituted prompt".into(), 5).unwrap();
    assert!(v
        .admit_reference_work(wrong_job, &p, &o, other_job, &proof, time(1001))
        .is_err());
    let mut concurrent =
        DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1001)).unwrap();
    // Invalid input cannot consume work or establish the local work-policy pin.
    let wrong_check = v.begin_work_check(time(1001)).unwrap();
    assert!(v
        .admit_reference_work(wrong_check, &p, &o, job(), &proof, time(1001))
        .is_err());
    let accepted = v
        .admit_reference_work(check, &p, &o, job(), &proof, time(1005))
        .unwrap();
    assert_eq!(accepted.job().prompt(), "private prompt");
    assert_eq!(accepted.maximum_charge(), 7);
    assert_eq!(accepted.state_height(), 1);
    assert_eq!(accepted.offer().work_id, o.work_id);
    assert_eq!(accepted.policy(), &p);
    assert_eq!(accepted.claim_deadline(), 20);
    assert_eq!(
        accepted.application_root().as_slice(),
        app.state_root().as_slice()
    );
    accepted.ensure_fresh(time(1005)).unwrap();
    assert!(accepted.ensure_fresh(time(1004)).is_err());
    assert!(accepted.ensure_fresh(time(1006)).is_err());
    assert!(concurrent
        .admit_reference_work(duplicate, &p, &o, job(), &proof, time(1005))
        .is_err());
    drop(concurrent);
    drop(v);
    assert!(DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1002)).is_err());
    // Reconstruct the previous v2 schema: migration must recover the admission
    // clock floor even though its last verified header was observed at 1001.
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        "DROP TABLE recovery_state; DROP TABLE recovery_audit; DROP TABLE recovery_audit_head; DROP TABLE execution_ancestor; DROP TABLE work_cleanup; DROP TABLE work_archives; DROP TABLE work_archive_head; DROP TABLE work_retirement_ids; DROP TABLE work_retirement_permit; DROP TABLE work_scopes; DROP TABLE header_retention; DROP TABLE retained_header_hashes; DROP TABLE runtime_admissions; DROP VIEW funding_authorizations; DROP TABLE funding_replacements; DROP TABLE retired_funding; DROP TABLE signed_cancellations; DROP TABLE restart_seals; DROP TABLE signed_funding; DROP TABLE signed_results; DROP TABLE signed_starts; DROP TABLE start_preparations; DROP TABLE work_clock; PRAGMA user_version=2;",
    )
    .unwrap();
    drop(db);
    assert!(DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1002)).is_err());
    let mut v = DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1005)).unwrap();
    let repeated = v.begin_work_check(time(1005)).unwrap();
    app.apply_ordered_block(
        &OrderedBlock {
            height: 2,
            transactions: vec![],
        }
        .encode_to_vec(),
    )
    .unwrap();
    let proof = app.inclusion_proof(2, &o.intent).unwrap();
    let third = serde_json::to_vec(&block(
        next.next()
            .time(time(1006))
            .app_hash(app.state_root().to_vec().try_into().unwrap()),
    ))
    .unwrap();
    v.advance_with_witness(&third, &third, time(1006)).unwrap();
    assert!(v
        .admit_reference_work(repeated, &p, &o, job(), &proof, time(1006))
        .is_err());
    drop(v);
    let db = rusqlite::Connection::open(&path).unwrap();
    let count: u64 = db
        .query_row("SELECT COUNT(*) FROM work_starts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
    assert!(db.execute("DELETE FROM work_starts", []).is_err());
    let bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.windows(14).any(|b| b == b"private prompt"));
    drop(db);
    std::fs::remove_dir_all(dir).unwrap();
}

fn signed_action(app: &Application, key: &Identity, action: s::command::Action) -> Vec<u8> {
    let command = s::Command {
        genesis: app.settlement().genesis_id().to_vec(),
        issuer: key.public_key().to_vec(),
        sequence: app.settlement().next_sequence(&key.public_key()).unwrap(),
        valid_until: 20,
        action: Some(action),
    };
    Transaction {
        kind: 2,
        payload: s::Transaction {
            signature: key.sign(&transaction_signing_bytes(&command)).to_vec(),
            command: Some(command),
        }
        .encode_to_vec(),
    }
    .encode_to_vec()
}
#[test]
fn local_nonce_preparation_is_durable_exact_retryable_until_consumed_and_not_transferable() {
    let (mut app, p, o, input, keys, _) = setup_version(4);
    let job = || ReferenceJob::new(&p, "private prompt".into(), 5).unwrap();
    let dir = std::env::temp_dir().join(format!("dainet-local-start-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = dir.join("trust.sqlite");
    let other_path = dir.join("other.sqlite");
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|s| Validator::new(s).voting_power(1))
        .collect();
    let first_header = Header::new(&validators)
        .chain_id("local-start")
        .height(1)
        .time(time(1000))
        .app_hash(app.state_root().to_vec().try_into().unwrap());
    let first = block(first_header.clone());
    let pin = Checkpoint {
        chain_id: first.signed_header.header.chain_id.clone(),
        height: 1,
        block_hash: first.signed_header.header.hash(),
    };
    let initial = serde_json::to_vec(&first).unwrap();
    let mut v = DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1000)).unwrap();
    let mut other =
        DurableVerifier::open(&other_path, &pin, &initial, test_policy(), time(1000)).unwrap();
    app.apply_ordered_block(&input).unwrap();
    let second_header = first_header
        .next()
        .time(time(1001))
        .app_hash(app.state_root().to_vec().try_into().unwrap());
    let second = serde_json::to_vec(&block(second_header.clone())).unwrap();
    v.advance_with_witness(&second, &second, time(1001))
        .unwrap();
    other
        .advance_with_witness(&second, &second, time(1001))
        .unwrap();
    // Recreate an actual pre-preparation v3 journal; additive migration retains history.
    drop(v);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        "DROP TABLE recovery_state; DROP TABLE recovery_audit; DROP TABLE recovery_audit_head; DROP TABLE execution_ancestor; DROP TABLE work_cleanup; DROP TABLE work_archives; DROP TABLE work_archive_head; DROP TABLE work_retirement_ids; DROP TABLE work_retirement_permit; DROP TABLE work_scopes; DROP TABLE header_retention; DROP TABLE retained_header_hashes; DROP TABLE runtime_admissions; DROP VIEW funding_authorizations; DROP TABLE funding_replacements; DROP TABLE retired_funding; DROP TABLE signed_cancellations; DROP TABLE restart_seals; DROP TABLE signed_funding; DROP TABLE signed_results; DROP TABLE signed_starts; DROP TABLE start_preparations; PRAGMA user_version=3;",
    )
    .unwrap();
    drop(db);
    let mut v = DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1001)).unwrap();
    let before = app.inclusion_proof(2, &o.intent).unwrap();
    let mut ticket = v
        .prepare_reference_start(&p, &o, job(), &before, time(1001))
        .unwrap();
    let foreign_ticket = other
        .prepare_reference_start(&p, &o, job(), &before, time(1001))
        .unwrap();
    assert_ne!(ticket.request().nonce, foreign_ticket.request().nonce);
    assert_eq!(ticket.request().nonce.len(), 32);
    assert!(ticket.request().nonce.iter().any(|n| *n != 0));
    let mut concurrent =
        DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1001)).unwrap();
    assert!(concurrent
        .prepare_reference_start(&p, &o, job(), &before, time(1001))
        .is_err());
    assert!(v
        .admit_started_reference_work(&mut ticket, &before, time(1001))
        .is_err());
    let start = signed_action(
        &app,
        &keys[5],
        s::command::Action::Start(ticket.request().clone()),
    );
    let cancel = signed_action(
        &app,
        &keys[4],
        s::command::Action::Cancel(s::Cancel {
            intent: o.intent.to_vec(),
        }),
    );
    app.apply_ordered_block(
        &OrderedBlock {
            height: 2,
            transactions: vec![start, cancel],
        }
        .encode_to_vec(),
    )
    .unwrap();
    assert!(app.settlement().hold(&o.intent).unwrap().cancelled);
    let third_header = second_header
        .next()
        .time(time(1002))
        .app_hash(app.state_root().to_vec().try_into().unwrap());
    let third = serde_json::to_vec(&block(third_header)).unwrap();
    v.advance_with_witness(&third, &third, time(1002)).unwrap();
    other
        .advance_with_witness(&third, &third, time(1002))
        .unwrap();
    let proof = app.inclusion_proof(2, &o.intent).unwrap();
    let mut corrupt = proof.clone();
    let end = corrupt.len() - 1;
    corrupt[end] ^= 1;
    assert!(v
        .admit_started_reference_work(&mut ticket, &corrupt, time(1002))
        .is_err());
    // Same finalized history is insufficient without this journal's preparation.
    assert!(other
        .admit_started_reference_work(&mut ticket, &proof, time(1002))
        .is_err());
    let admitted = v
        .admit_started_reference_work(&mut ticket, &proof, time(1002))
        .unwrap();
    assert_eq!(
        admitted.start_nonce().unwrap().as_slice(),
        ticket.request().nonce
    );
    assert_eq!(admitted.maximum_charge(), 7);
    assert_eq!(admitted.job().prompt(), "private prompt");
    admitted.ensure_fresh(time(1002)).unwrap();
    assert!(v
        .admit_started_reference_work(&mut ticket, &proof, time(1002))
        .is_err());
    drop(concurrent);
    drop(v);
    drop(other);
    drop(foreign_ticket);
    assert!(DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1001)).is_err());
    let v = DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1002)).unwrap();
    drop(v);
    let db = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM start_preparations", [], |r| r
            .get::<_, u64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM work_starts", [], |r| r
            .get::<_, u64>(0))
            .unwrap(),
        1
    );
    assert!(db.execute("DELETE FROM start_preparations", []).is_err());
    drop(db);
    assert!(!std::fs::read(&path)
        .unwrap()
        .windows(b"private prompt".len())
        .any(|w| w == b"private prompt"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn prepared_signing_authenticates_scope_reserves_sequence_and_preserves_retransmission() {
    let (mut app, p, o, input, keys, genesis) = setup_version(4);
    app.apply_ordered_block(&input).unwrap();
    let mut second_terms = app
        .settlement()
        .hold(&o.intent)
        .unwrap()
        .terms
        .clone()
        .unwrap();
    second_terms.intent = vec![8; 32];
    second_terms.lines[0].work_id = vec![9; 32];
    let other_offer = WorkOffer {
        intent: [8; 32],
        work_id: [9; 32],
        ..o.clone()
    };
    let open = signed_action(&app, &keys[4], s::command::Action::Open(second_terms));
    app.apply_ordered_block(
        &OrderedBlock {
            height: 2,
            transactions: vec![open],
        }
        .encode_to_vec(),
    )
    .unwrap();
    let dir = std::env::temp_dir().join(format!("dainet-start-signing-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = dir.join("trust.sqlite");
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|s| Validator::new(s).voting_power(1))
        .collect();
    let header = Header::new(&validators)
        .chain_id("start-signing")
        .height(3)
        .time(time(1000))
        .app_hash(app.state_root().to_vec().try_into().unwrap());
    let first = block(header.clone());
    let pin = Checkpoint {
        chain_id: first.signed_header.header.chain_id.clone(),
        height: 3,
        block_hash: first.signed_header.header.hash(),
    };
    let initial = serde_json::to_vec(&first).unwrap();
    let mut v = DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1000)).unwrap();
    // A genuine prior schema migrates without deleting prepared or executed work.
    drop(v);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("DROP TABLE recovery_state; DROP TABLE recovery_audit; DROP TABLE recovery_audit_head; DROP TABLE execution_ancestor; DROP TABLE work_cleanup; DROP TABLE work_archives; DROP TABLE work_archive_head; DROP TABLE work_retirement_ids; DROP TABLE work_retirement_permit; DROP TABLE work_scopes; DROP TABLE header_retention; DROP TABLE retained_header_hashes; DROP TABLE runtime_admissions; DROP VIEW funding_authorizations; DROP TABLE funding_replacements; DROP TABLE retired_funding; DROP TABLE signed_cancellations; DROP TABLE restart_seals; DROP TABLE signed_funding; DROP TABLE signed_results; DROP TABLE signed_starts; PRAGMA user_version=4;")
        .unwrap();
    drop(db);
    v = DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1000)).unwrap();
    let job = || ReferenceJob::new(&p, "private prompt".into(), 5).unwrap();
    let hold = app.inclusion_proof(2, &o.intent).unwrap();
    let other_hold = app.inclusion_proof(2, &other_offer.intent).unwrap();
    let account = app.inclusion_proof(1, &p.provider).unwrap();
    let payer = app.inclusion_proof(1, &o.payer).unwrap();
    assert_eq!(app.settlement().available(&p.provider), 0);
    let mut ticket = v
        .prepare_reference_start(&p, &o, job(), &hold, time(1000))
        .unwrap();
    let other = v
        .prepare_reference_start(&p, &other_offer, job(), &other_hold, time(1000))
        .unwrap();
    let evidence = || StartSigningProofs {
        genesis: &genesis,
        hold: &hold,
        account: &account,
    };
    assert!(v
        .sign_prepared_reference_start(&ticket, &keys[4], evidence(), time(1000))
        .is_err());
    assert!(v
        .sign_prepared_reference_start(
            &ticket,
            &keys[5],
            StartSigningProofs {
                genesis: b"bad",
                ..evidence()
            },
            time(1000)
        )
        .is_err());
    assert!(v
        .sign_prepared_reference_start(
            &ticket,
            &keys[5],
            StartSigningProofs {
                account: &payer,
                ..evidence()
            },
            time(1000)
        )
        .is_err());
    assert!(v
        .sign_prepared_reference_start(
            &ticket,
            &keys[5],
            StartSigningProofs {
                hold: &other_hold,
                ..evidence()
            },
            time(1000)
        )
        .is_err());
    assert!(v
        .sign_prepared_reference_start(&ticket, &keys[5], evidence(), time(1006))
        .is_err());
    let foreign_path = dir.join("foreign.sqlite");
    let mut foreign =
        DurableVerifier::open(&foreign_path, &pin, &initial, test_policy(), time(1000)).unwrap();
    assert!(foreign
        .sign_prepared_reference_start(&ticket, &keys[5], evidence(), time(1000))
        .is_err());
    let signed = v
        .sign_prepared_reference_start(&ticket, &keys[5], evidence(), time(1000))
        .unwrap();
    assert_eq!(signed.sequence(), 1);
    let mut concurrent =
        DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1000)).unwrap();
    assert_eq!(
        concurrent
            .sign_prepared_reference_start(&ticket, &keys[5], evidence(), time(1000))
            .unwrap()
            .bytes(),
        signed.bytes()
    );
    assert!(concurrent
        .sign_prepared_reference_start(
            &other,
            &keys[5],
            StartSigningProofs {
                hold: &other_hold,
                ..evidence()
            },
            time(1000)
        )
        .is_err());
    drop(concurrent);
    drop(v);
    let mut v = DurableVerifier::open(&path, &pin, &initial, test_policy(), time(1000)).unwrap();
    assert_eq!(
        v.sign_prepared_reference_start(&ticket, &keys[5], evidence(), time(1000))
            .unwrap()
            .bytes(),
        signed.bytes()
    );
    assert_eq!(
        app.apply_ordered_block(
            &OrderedBlock {
                height: 3,
                transactions: vec![signed.bytes().to_vec()]
            }
            .encode_to_vec()
        )
        .unwrap(),
        vec![dainet_public_application::Outcome::Accepted]
    );
    let next = serde_json::to_vec(&block(
        header
            .next()
            .time(time(1001))
            .app_hash(app.state_root().to_vec().try_into().unwrap()),
    ))
    .unwrap();
    v.advance_with_witness(&next, &next, time(1001)).unwrap();
    assert!(v
        .sign_prepared_reference_start(&ticket, &keys[5], evidence(), time(1001))
        .is_err()); // cached root
    let started = app.inclusion_proof(2, &o.intent).unwrap();
    let fresh_account = app.inclusion_proof(1, &p.provider).unwrap();
    assert!(v
        .sign_prepared_reference_start(
            &ticket,
            &keys[5],
            StartSigningProofs {
                genesis: &genesis,
                hold: &started,
                account: &fresh_account
            },
            time(1001)
        )
        .is_err());
    v.admit_started_reference_work(&mut ticket, &started, time(1001))
        .unwrap();
    assert!(v
        .sign_prepared_reference_start(&ticket, &keys[5], evidence(), time(1001))
        .is_err());
    let fresh_other = app.inclusion_proof(2, &other_offer.intent).unwrap();
    assert_eq!(
        v.sign_prepared_reference_start(
            &other,
            &keys[5],
            StartSigningProofs {
                genesis: &genesis,
                hold: &fresh_other,
                account: &fresh_account
            },
            time(1001)
        )
        .unwrap()
        .sequence(),
        2
    );
    let db = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM signed_starts", [], |r| r
            .get::<_, u64>(0))
            .unwrap(),
        2
    );
    assert!(db.execute("DELETE FROM signed_starts", []).is_err());
    assert!(db
        .execute("UPDATE signed_starts SET sequence=9", [])
        .is_err());
    drop(db);
    drop(v);
    drop(foreign);
    for entry in std::fs::read_dir(&dir).unwrap() {
        let data = std::fs::read(entry.unwrap().path()).unwrap();
        assert!(!data.windows(14).any(|s| s == b"private prompt"));
    }
    std::fs::remove_dir_all(dir).unwrap();
}
