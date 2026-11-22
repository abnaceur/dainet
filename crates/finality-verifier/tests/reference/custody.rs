use super::*;
use dainet_finality_verifier::{
    journal::{CustodyAdmissionEvidence, GovernedResultProofs},
    reference_role::GovernedRoleStartProofs,
    reference_runtime::{FundedRuntimeProofs, FundedRuntimeScope},
};
use dainet_settlement::custody_work::{self as custody, CustodyJob};

struct Proofs {
    rules: u32,
    account: Vec<u8>,
    hold: Vec<u8>,
    assignment: Vec<u8>,
    policy: Vec<u8>,
    registry: Vec<u8>,
}
impl Proofs {
    fn new(app: &Application, query: &ReferenceQuery, rules: u32) -> Self {
        Self {
            rules,
            account: app.inclusion_proof(1, &query.payer).unwrap(),
            hold: app.inclusion_proof(2, &query.intent).unwrap(),
            assignment: app.funded_assignment_proof(&query.intent).unwrap(),
            policy: app.inclusion_proof(3, &query.policy).unwrap(),
            registry: app.funded_registry_proof(&query.intent).unwrap(),
        }
    }
    fn reference(&self) -> ReferenceProofs<'_> {
        ReferenceProofs {
            account: &self.account,
            reservation: &self.hold,
            assignment: &self.assignment,
            policy: &self.policy,
        }
    }
    fn evidence<'a>(&'a self, f: &'a TransferFixture) -> CustodyAdmissionEvidence<'a> {
        CustodyAdmissionEvidence {
            rules: self.rules,
            proofs: FundedRuntimeProofs {
                reference: self.reference(),
                registry: &self.registry,
            },
            manifest: &f.manifest,
            certificate: &f.certificate,
        }
    }
}
fn header(app: &Application, query: &ReferenceQuery, clock: i64) -> Header {
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|s| Validator::new(s).voting_power(1))
        .collect();
    Header::new(&validators)
        .chain_id(&format!(
            "dainet-{}",
            hex::encode(&query.application_genesis[..20])
        ))
        .height(app.height() + 1)
        .time(time(clock))
        .app_hash(app.state_root().try_into().unwrap())
}
fn encode(header: Header) -> (Vec<u8>, Checkpoint) {
    let b = LightBlock::new_default_with_header(header)
        .generate()
        .unwrap();
    let b = ConsensusLightBlock::new(b.signed_header, b.validators, b.next_validators, b.provider);
    let pin = Checkpoint {
        chain_id: b.signed_header.header.chain_id.clone(),
        height: b.signed_header.header.height.value(),
        block_hash: b.signed_header.header.hash(),
    };
    (serde_json::to_vec(&b).unwrap(), pin)
}
fn open(path: &std::path::Path, initial: &[u8], pin: &Checkpoint, now: i64) -> DurableVerifier {
    DurableVerifier::open(
        path,
        pin,
        initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(200),
            clock_drift: Duration::from_secs(1),
        },
        time(now),
    )
    .unwrap()
}
fn apply(app: &mut Application, bytes: Vec<u8>) {
    assert_eq!(
        app.apply_ordered_block(
            &OrderedBlock {
                height: app.height() + 1,
                transactions: vec![bytes]
            }
            .encode_to_vec()
        )
        .unwrap(),
        vec![dainet_public_application::Outcome::Accepted]
    );
}
fn control(
    app: &mut Application,
    job: &CustodyJob,
    signer: &Identity,
    intent: &[u8],
    role: u32,
    action: u32,
    nonce: u8,
) {
    let command = Control {
        genesis: job.reservation_genesis.clone(),
        issuer: signer.public_key().to_vec(),
        sequence: app
            .reservations()
            .account(&signer.public_key())
            .map_or(1, |a| a.sequence + 1),
        intent: intent.to_vec(),
        action,
        work_id: scoped_work_id(intent, role, &signer.public_key()).unwrap(),
        nonce: vec![nonce; 32],
        result: vec![],
    };
    apply(
        app,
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
        .encode_to_vec(),
    );
}

#[test]
fn custody_one_use_provider_offer_and_actual_timed_review() {
    custody_one_use_provider_offer_and_actual_timed_review_case(7);
    custody_one_use_provider_offer_and_actual_timed_review_case(8);
}
fn custody_one_use_provider_offer_and_actual_timed_review_case(rules: u32) {
    let (mut app, mut query, provider, _, fixture) = setup_service_kind(rules + 1, 0, 2);
    query.maximum_header_age_seconds = 30;
    let f = fixture.unwrap();
    let job = f.custody.as_ref().unwrap();
    let dir =
        std::env::temp_dir().join(format!("dainet-custody-auth-{}", hex::encode(query.payer)));
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let mut h = header(&app, &query, 100);
    let (initial, pin) = encode(h.clone());
    let provider_path = dir.join("provider.sqlite");
    let mut verifier = open(&provider_path, &initial, &pin, 101);
    let mut registry = dainet_registry::Registry::open(
        &dir.join("registry.sqlite"),
        app.registry().unwrap().policy().unwrap(),
    )
    .unwrap();
    let p = Proofs::new(&app, &query, rules);
    let account = app.inclusion_proof(1, &provider.public_key()).unwrap();
    let starts = || GovernedRoleStartProofs {
        reference: p.reference(),
        role_account: &account,
    };
    assert!(verifier
        .sign_governed_transfer_start_for_rules(
            rules,
            &f.job,
            &provider,
            &query,
            starts(),
            time(101)
        )
        .is_err());
    let mut wrong = job.clone();
    wrong.lease_seconds += 1;
    assert!(verifier
        .sign_governed_custody_start_for_rules(
            rules,
            &wrong,
            &provider,
            &query,
            starts(),
            time(101)
        )
        .is_err());
    assert!(verifier
        .sign_governed_custody_start_for_rules(
            rules,
            job,
            &Identity::generate(),
            &query,
            starts(),
            time(101)
        )
        .is_err());
    let start = verifier
        .sign_governed_custody_start_for_rules(rules, job, &provider, &query, starts(), time(101))
        .unwrap();
    assert_eq!(
        verifier
            .sign_governed_custody_start_for_rules(
                rules,
                job,
                &provider,
                &query,
                starts(),
                time(101)
            )
            .unwrap()
            .bytes(),
        start.bytes()
    );
    drop(verifier);
    let mut verifier = open(&provider_path, &initial, &pin, 101);
    assert_eq!(
        verifier
            .sign_governed_custody_start_for_rules(
                rules,
                job,
                &provider,
                &query,
                starts(),
                time(101)
            )
            .unwrap()
            .bytes(),
        start.bytes()
    );
    apply(&mut app, start.bytes().to_vec());
    h = h
        .next()
        .time(time(101))
        .app_hash(app.state_root().try_into().unwrap());
    let (next, _) = encode(h.clone());
    verifier
        .advance_with_witness(&next, &next, time(102))
        .unwrap();
    let p = Proofs::new(&app, &query, rules);
    assert!(verifier
        .admit_governed_custody_provider(
            job.clone(),
            [0; 32],
            &query,
            "registry-client-test",
            p.evidence(&f),
            &mut registry,
            time(102)
        )
        .is_err());
    let mut corrupt = p.evidence(&f);
    corrupt.certificate = &[];
    assert!(verifier
        .admit_governed_custody_provider(
            job.clone(),
            *start.nonce(),
            &query,
            "registry-client-test",
            corrupt,
            &mut registry,
            time(102)
        )
        .is_err());
    let mut grant = verifier
        .admit_governed_custody_provider(
            job.clone(),
            *start.nonce(),
            &query,
            "registry-client-test",
            p.evidence(&f),
            &mut registry,
            time(102),
        )
        .unwrap();
    assert!(verifier
        .admit_governed_custody_provider(
            job.clone(),
            *start.nonce(),
            &query,
            "registry-client-test",
            p.evidence(&f),
            &mut registry,
            time(102)
        )
        .is_err());
    let provider_account = app.inclusion_proof(1, &provider.public_key()).unwrap();
    let result_proofs = || GovernedResultProofs {
        reference: p.reference(),
        provider_account: &provider_account,
    };
    let offer = verifier
        .sign_governed_custody_offer(
            &grant,
            &provider,
            &query,
            result_proofs(),
            &registry,
            time(102),
        )
        .unwrap();
    assert_eq!(
        offer.bytes(),
        verifier
            .sign_governed_custody_offer(
                &grant,
                &provider,
                &query,
                result_proofs(),
                &registry,
                time(102)
            )
            .unwrap()
            .bytes()
    );
    apply(&mut app, offer.bytes().to_vec());
    h = h
        .next()
        .time(time(102))
        .app_hash(app.state_root().try_into().unwrap());
    let (next, _) = encode(h.clone());
    verifier
        .advance_with_witness(&next, &next, time(103))
        .unwrap();
    let p = Proofs::new(&app, &query, rules);
    // Generic role-1 authority stays closed after the offer. Only the existing
    // non-cloneable custody grant may continue; admission is never recreated.
    let scope = FundedRuntimeScope {
        executor: provider.public_key(),
        work_id: scoped_work_id(&query.intent, 1, &provider.public_key())
            .unwrap()
            .as_slice()
            .try_into()
            .unwrap(),
        start_nonce: *start.nonce(),
        role: 1,
        job: job.commitment().unwrap(),
        model: job.model.as_slice().try_into().unwrap(),
        runtime: custody::custody_runtime(),
        suite: custody::custody_suite(),
    };
    assert!(verifier
        .reference_funded_runtime_for_rules(
            rules,
            &query,
            "registry-client-test",
            &scope,
            p.evidence(&f).proofs,
            time(103)
        )
        .is_err());
    verifier
        .renew_governed_custody_provider(
            &mut grant,
            &query,
            "registry-client-test",
            p.evidence(&f),
            &mut registry,
            time(103),
        )
        .unwrap();
    drop(verifier);
    let mut verifier = open(&provider_path, &initial, &pin, 103);
    assert!(verifier
        .admit_governed_custody_provider(
            job.clone(),
            *start.nonce(),
            &query,
            "registry-client-test",
            p.evidence(&f),
            &mut registry,
            time(103)
        )
        .is_err());
    let reviewer = &f.reviewers[0];
    control(&mut app, job, reviewer, &query.intent, 2, 1, 51);
    h = h
        .next()
        .time(time(103))
        .app_hash(app.state_root().try_into().unwrap());
    let (review_initial, review_pin) = encode(h.clone());
    verifier
        .advance_with_witness(&review_initial, &review_initial, time(104))
        .unwrap();
    let mut store = dainet_store::Store::open(&dir.join("store"), 1024 * 1024).unwrap();
    store.add_manifest(&f.manifest).unwrap();
    let hash = format!("blake3:{}", hex::encode(&job.chunks[0].digest));
    store.append(&hash, 0, b"x").unwrap();
    store
        .lease_chunks(
            &f.model.id().unwrap(),
            &format!("blake3:{}", hex::encode(query.intent)),
            &[(hash, 1)],
            200,
            104,
        )
        .unwrap();
    // Separate local identity's original pin, not reset of the provider journal.
    let review_path = dir.join("reviewer.sqlite");
    let mut reviewer_verifier = open(&review_path, &review_initial, &review_pin, 104);
    let mut p = Proofs::new(&app, &query, rules);
    let mut review = reviewer_verifier
        .admit_governed_custody_review(
            job.clone(),
            reviewer.public_key(),
            [51; 32],
            &query,
            "registry-client-test",
            p.evidence(&f),
            &mut registry,
            time(104),
        )
        .unwrap();
    assert!(reviewer_verifier
        .admit_governed_custody_review(
            job.clone(),
            reviewer.public_key(),
            [51; 32],
            &query,
            "registry-client-test",
            p.evidence(&f),
            &mut registry,
            time(104)
        )
        .is_err());
    // Wall-clock jumps cannot skip the actual 30-second observation.
    let begun = std::time::Instant::now();
    for round in 0..3_u64 {
        if round > 0 {
            assert!(review
                .begin_round(reviewer, &registry, time(104 + 15 * round as i64))
                .is_err());
            std::thread::sleep(
                Duration::from_secs(15 * round).saturating_sub(begun.elapsed())
                    + Duration::from_millis(20),
            );
        }
        let now = time(104 + 15 * round as i64);
        if round == 1 {
            app.apply_ordered_block(
                &OrderedBlock {
                    height: app.height() + 1,
                    transactions: vec![],
                }
                .encode_to_vec(),
            )
            .unwrap();
            h = h
                .next()
                .time(time(118))
                .app_hash(app.state_root().try_into().unwrap());
            let (next, _) = encode(h.clone());
            reviewer_verifier
                .advance_with_witness(&next, &next, now)
                .unwrap();
            verifier.advance_with_witness(&next, &next, now).unwrap();
            p = Proofs::new(&app, &query, rules);
            verifier
                .renew_governed_custody_provider(
                    &mut grant,
                    &query,
                    "registry-client-test",
                    p.evidence(&f),
                    &mut registry,
                    now,
                )
                .unwrap();
            reviewer_verifier
                .renew_governed_custody_review(
                    &mut review,
                    &query,
                    "registry-client-test",
                    p.evidence(&f),
                    &mut registry,
                    now,
                )
                .unwrap();
        }
        let challenge = review.begin_round(reviewer, &registry, now).unwrap();
        if round == 0 {
            let mut wrong = challenge.clone();
            wrong.challenge.as_mut().unwrap().start_nonce = vec![52; 32];
            wrong.signature = reviewer
                .sign(&custody::challenge_signing_bytes(
                    wrong.challenge.as_ref().unwrap(),
                ))
                .to_vec();
            assert!(verifier
                .begin_governed_custody_sample(
                    &mut grant,
                    &wrong,
                    &provider,
                    &query,
                    "registry-client-test",
                    p.evidence(&f),
                    &mut registry,
                    now
                )
                .is_err());
        }
        let answer = verifier
            .begin_governed_custody_sample(
                &mut grant,
                &challenge,
                &provider,
                &query,
                "registry-client-test",
                p.evidence(&f),
                &mut registry,
                now,
            )
            .unwrap();
        assert_eq!(
            answer,
            verifier
                .begin_governed_custody_sample(
                    &mut grant,
                    &challenge,
                    &provider,
                    &query,
                    "registry-client-test",
                    p.evidence(&f),
                    &mut registry,
                    now
                )
                .unwrap()
        );
        let mut repeated = challenge.clone();
        repeated.challenge.as_mut().unwrap().nonce = vec![61; 32];
        repeated.signature = reviewer
            .sign(&custody::challenge_signing_bytes(
                repeated.challenge.as_ref().unwrap(),
            ))
            .to_vec();
        assert!(verifier
            .begin_governed_custody_sample(
                &mut grant,
                &repeated,
                &provider,
                &query,
                "registry-client-test",
                p.evidence(&f),
                &mut registry,
                now
            )
            .is_err());
        assert!(grant
            .sample_range(&reviewer.public_key(), &[0; 32], 0, &store, &registry, now)
            .is_err());
        let bytes = grant
            .sample_range(
                &reviewer.public_key(),
                &challenge.commitment(),
                0,
                &store,
                &registry,
                now,
            )
            .unwrap();
        assert_eq!(bytes, b"x");
        assert_eq!(
            grant
                .sample_range(
                    &reviewer.public_key(),
                    &challenge.commitment(),
                    0,
                    &store,
                    &registry,
                    now
                )
                .unwrap(),
            bytes
        );
        assert!(grant
            .sample_range(
                &reviewer.public_key(),
                &challenge.commitment(),
                0,
                &store,
                &registry,
                now
            )
            .is_err());
        review
            .accept_answer(&answer.encode_to_vec(), &registry, now)
            .unwrap();
        assert!(review.finish_round(reviewer, &registry, now).is_err());
        review.push(0, &bytes, &registry, now).unwrap();
        review.finish_round(reviewer, &registry, now).unwrap();
    }
    let (observation, certificate) = reviewer_verifier
        .finish_governed_custody_review(
            review,
            reviewer,
            &query,
            "registry-client-test",
            p.evidence(&f),
            &mut registry,
            time(134),
        )
        .unwrap();
    assert!(begun.elapsed() >= Duration::from_secs(30));
    let reservation = app.reservations().reservations().next().unwrap().1;
    let assignment = app.reservations().assignment_for(&job.assignment).unwrap();
    observation
        .verify_funding(job, assignment, reservation)
        .unwrap();
    validate_decision_fragment_for_rules(
        rules,
        assignment,
        reservation,
        1,
        app.height(),
        &certificate,
    )
    .unwrap();
    assert_eq!(certificate.decision.as_ref().unwrap().provider_units, 30);
    assert!(certificate.decision.as_ref().unwrap().accepted);
    let history = custody::ReviewEvidence {
        version: 1,
        job: Some(job.clone()),
        observation: Some(observation),
        certificate: Some(certificate),
    };
    history.verify_funding(assignment, reservation).unwrap();
    let history = history.encode_to_vec();
    let journal_path = dir.join("settlement.sqlite");
    drop(dainet_scheduler::Journal::open(&journal_path).unwrap());
    let db = rusqlite::Connection::open(&journal_path).unwrap();
    db.execute_batch(
        "DROP TABLE settlement_custody_reviews; DELETE FROM work_metadata WHERE version>=5;",
    )
    .unwrap();
    drop(db);
    let mut journal = dainet_scheduler::Journal::open(&journal_path).unwrap();
    journal
        .enable_scoped_retention(&query.application_genesis, reviewer)
        .unwrap();
    assert!(journal
        .save_custody_review(&query.intent, &history)
        .is_err());
    journal
        .register_scoped_settlement(reservation.funding.as_ref().unwrap(), app.height())
        .unwrap();
    journal
        .save_custody_review(&query.intent, &history)
        .unwrap();
    journal
        .save_custody_review(&query.intent, &history)
        .unwrap();
    assert!(journal.save_custody_review(&[0; 32], &history).is_err());
    let mut tampered = history.clone();
    *tampered.last_mut().unwrap() ^= 1;
    assert!(journal
        .save_custody_review(&query.intent, &tampered)
        .is_err());
    drop(journal);
    let db = rusqlite::Connection::open(&journal_path).unwrap();
    assert_eq!(
        db.query_row("SELECT max(version) FROM work_metadata", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        9
    );
    assert!(db
        .execute("UPDATE settlement_custody_reviews SET payload=X'00'", [])
        .is_err());
    assert!(db
        .execute("DELETE FROM settlement_custody_reviews", [])
        .is_err());
    drop(db);
    let journal = dainet_scheduler::Journal::open(&journal_path).unwrap();
    assert_eq!(
        journal.custody_reviews(&query.intent).unwrap(),
        vec![history]
    );
    drop(journal);
    drop(reviewer_verifier);
    let mut reviewer_verifier = open(&review_path, &review_initial, &review_pin, 134);
    assert!(reviewer_verifier
        .admit_governed_custody_review(
            job.clone(),
            reviewer.public_key(),
            [51; 32],
            &query,
            "registry-client-test",
            p.evidence(&f),
            &mut registry,
            time(134)
        )
        .is_err());
    drop(reviewer_verifier);
    drop(verifier);
    drop(registry);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn custody_expiry_and_retained_revocation_prevent_renewal() {
    custody_expiry_and_retained_revocation_prevent_renewal_case(7);
    custody_expiry_and_retained_revocation_prevent_renewal_case(8);
}
fn custody_expiry_and_retained_revocation_prevent_renewal_case(rules: u32) {
    let (mut app, query, provider, _, fixture) = setup_service_kind(rules + 1, 0, 2);
    let f = fixture.unwrap();
    let job = f.custody.as_ref().unwrap();
    control(&mut app, job, &provider, &query.intent, 1, 1, 46);
    let (initial, pin) = encode(header(&app, &query, 100));
    let dir = std::env::temp_dir().join(format!(
        "dainet-custody-revoked-{}",
        hex::encode(query.payer)
    ));
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let mut verifier = open(&dir.join("trust.sqlite"), &initial, &pin, 101);
    let mut registry = dainet_registry::Registry::open(
        &dir.join("registry.sqlite"),
        app.registry().unwrap().policy().unwrap(),
    )
    .unwrap();
    let p = Proofs::new(&app, &query, rules);
    let mut grant = verifier
        .admit_governed_custody_provider(
            job.clone(),
            [46; 32],
            &query,
            "registry-client-test",
            p.evidence(&f),
            &mut registry,
            time(101),
        )
        .unwrap();
    let mut changed_rules = p.evidence(&f);
    changed_rules.rules = if rules == 8 { 7 } else { 8 };
    assert!(verifier
        .renew_governed_custody_provider(
            &mut grant,
            &query,
            "registry-client-test",
            changed_rules,
            &mut registry,
            time(101)
        )
        .unwrap_err()
        .to_string()
        .contains("scope/freshness changed"));
    assert!(grant
        .ensure_registry_admitted(&registry, time(100))
        .is_err());
    assert!(grant
        .ensure_registry_admitted(&registry, time(106))
        .is_err());
    assert!(verifier
        .renew_governed_custody_provider(
            &mut grant,
            &query,
            "registry-client-test",
            p.evidence(&f),
            &mut registry,
            time(106)
        )
        .is_err());
    let wider = ReferenceQuery {
        application_genesis: query.application_genesis,
        payer: query.payer,
        intent: query.intent,
        policy: query.policy,
        maximum_header_age_seconds: 60,
    };
    assert!(verifier
        .renew_governed_custody_provider(
            &mut grant,
            &wider,
            "registry-client-test",
            p.evidence(&f),
            &mut registry,
            time(101)
        )
        .is_err());
    let assignment = app.reservations().assignment_for(&job.assignment).unwrap();
    let description = dainet_public_application::reference::proof::verify_registry_for_rules(
        &p.registry,
        &query.application_genesis,
        app.height(),
        &app.state_root().try_into().unwrap(),
        &assignment.registry_policy,
        rules,
    )
    .unwrap();
    registry
        .ingest_for_governed(
            &f.model,
            std::slice::from_ref(&f.revocation),
            &description,
            101,
        )
        .unwrap();
    assert!(grant
        .ensure_registry_admitted(&registry, time(101))
        .is_err());
    assert!(verifier
        .renew_governed_custody_provider(
            &mut grant,
            &query,
            "registry-client-test",
            p.evidence(&f),
            &mut registry,
            time(101)
        )
        .is_err());
    let account = app.inclusion_proof(1, &provider.public_key()).unwrap();
    assert!(verifier
        .sign_governed_custody_offer(
            &grant,
            &provider,
            &query,
            GovernedResultProofs {
                reference: p.reference(),
                provider_account: &account
            },
            &registry,
            time(101)
        )
        .is_err());
    drop(verifier);
    drop(registry);
    fs::remove_dir_all(dir).unwrap();
}

// Signed historical fixtures exercise proof/role/quorum/settlement boundaries;
// they do not claim that these synthetic witnesses ran a physical storage lease.
#[test]
fn custody_adjudication_requires_historical_quorum_and_one_use_original_funding() {
    custody_adjudication_requires_historical_quorum_and_one_use_original_funding_case(7);
    custody_adjudication_requires_historical_quorum_and_one_use_original_funding_case(8);
}
fn custody_adjudication_requires_historical_quorum_and_one_use_original_funding_case(rules: u32) {
    use dainet_finality_verifier::journal::CustodyAdjudicationRequest;
    let (mut app, query, provider, _, fixture) = setup_service_kind(rules + 1, 3, 2);
    let f = fixture.unwrap();
    let job = f.custody.as_ref().unwrap();
    let reservation = app.reservations().reservations().next().unwrap().1;
    let assignment = app.reservations().assignment_for(&job.assignment).unwrap();
    let offer = custody::CustodyOffer::for_started_job(job, assignment, reservation).unwrap();
    let mut reviews = vec![];
    for signer in f.reviewers.iter().take(3) {
        let rounds = (0..3_u32)
            .map(|round| {
                let c = custody::Challenge {
                    version: 1,
                    offer: Some(offer.clone()),
                    witness: signer.public_key().to_vec(),
                    work_id: scoped_work_id(&query.intent, 2, &signer.public_key()).unwrap(),
                    start_nonce: vec![88; 32],
                    started_at: 40,
                    round,
                    nonce: vec![20 + round as u8; 32],
                    issued_at: 40 + 15 * u64::from(round),
                };
                let c = custody::SignedChallenge {
                    signature: signer.sign(&custody::challenge_signing_bytes(&c)).to_vec(),
                    challenge: Some(c),
                };
                let chunk = c.selected_chunk(job).unwrap();
                let a = custody::Answer {
                    version: 1,
                    challenge: c.commitment().to_vec(),
                    chunk: chunk.digest.clone(),
                    bytes: chunk.bytes,
                };
                let a = custody::SignedAnswer {
                    signature: provider.sign(&custody::answer_signing_bytes(&a)).to_vec(),
                    answer: Some(a),
                };
                let mut r = custody::Round {
                    challenge: Some(c),
                    answer: Some(a),
                    acknowledged_at: 41 + 15 * u64::from(round),
                    acknowledgment: vec![],
                };
                r.acknowledgment = signer
                    .sign(&custody::acknowledgment_signing_bytes(&r))
                    .to_vec();
                r
            })
            .collect();
        let cert = reservation.review.as_ref().unwrap();
        reviews.push(custody::ReviewEvidence {
            version: 1,
            job: Some(job.clone()),
            observation: Some(custody::Observation { version: 1, rounds }),
            certificate: Some(DecisionCertificate {
                decision: cert.decision.clone(),
                votes: vec![cert
                    .votes
                    .iter()
                    .find(|v| v.key == signer.public_key())
                    .unwrap()
                    .clone()],
            }),
        });
    }
    let dir = std::env::temp_dir().join(format!(
        "dainet-custody-adjudication-{}",
        hex::encode(query.payer)
    ));
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let (initial, pin) = encode(header(&app, &query, 100));
    let p = Proofs::new(&app, &query, rules);
    let mut registry = dainet_registry::Registry::open(
        &dir.join("registry.sqlite"),
        app.registry().unwrap().policy().unwrap(),
    )
    .unwrap();
    let mut fragments = vec![];
    for signer in f.adjudicators.iter().take(3) {
        let path = dir.join(format!("{}.sqlite", hex::encode(signer.public_key())));
        let mut verifier = open(&path, &initial, &pin, 101);
        let request = || CustodyAdjudicationRequest {
            job,
            reviews: &reviews,
            signer,
            start_nonce: [99; 32],
            query: &query,
            network: "registry-client-test",
            admission: p.evidence(&f),
        };
        let mut insufficient = request();
        insufficient.reviews = &reviews[..2];
        assert!(verifier
            .sign_governed_custody_adjudication(insufficient, &mut registry, time(101))
            .is_err());
        let mut duplicate = reviews.clone();
        duplicate[2] = duplicate[0].clone();
        let mut repeated = request();
        repeated.reviews = &duplicate;
        assert!(verifier
            .sign_governed_custody_adjudication(repeated, &mut registry, time(101))
            .is_err());
        let mut wrong = request();
        wrong.start_nonce = [98; 32];
        assert!(verifier
            .sign_governed_custody_adjudication(wrong, &mut registry, time(101))
            .is_err());
        fragments.push(
            verifier
                .sign_governed_custody_adjudication(request(), &mut registry, time(101))
                .unwrap(),
        );
        assert!(verifier
            .sign_governed_custody_adjudication(request(), &mut registry, time(101))
            .is_err());
        drop(verifier);
        let mut verifier = open(&path, &initial, &pin, 101);
        assert!(verifier
            .sign_governed_custody_adjudication(request(), &mut registry, time(101))
            .is_err());
    }
    let cert = aggregate_decision_fragments_for_rules(
        rules,
        assignment,
        reservation,
        2,
        app.height(),
        &fragments,
    )
    .unwrap();
    assert_eq!(cert.decision.as_ref().unwrap().provider_units, 30);
    apply(
        &mut app,
        Transaction {
            kind: 2,
            payload: Operation {
                action: Some(operation::Action::Adjudicate(cert)),
            }
            .encode_to_vec(),
        }
        .encode_to_vec(),
    );
    for _ in 0..3 {
        app.apply_ordered_block(
            &OrderedBlock {
                height: app.height() + 1,
                transactions: vec![],
            }
            .encode_to_vec(),
        )
        .unwrap();
    }
    app.reservations().check_conservation().unwrap();
    let reservation = app.reservations().reservations().next().unwrap().1;
    assert_eq!(reservation.remaining, 0);
    let (accepted, charged, refunded) = finalized_outcome(reservation, app.height()).unwrap();
    assert!(accepted);
    assert_eq!(charged + refunded, 18);
    assert_eq!(
        app.reservations()
            .account(&provider.public_key())
            .unwrap()
            .available,
        2
    );
    drop(registry);
    fs::remove_dir_all(dir).unwrap();
}
