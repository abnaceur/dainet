use super::*;

fn fund_for(f: &Funding, a: &Assignment, sequence: u64, height: u64) -> Funding {
    let mut value = f.clone();
    value.assignment = a.id().unwrap();
    value.sequence = sequence;
    value.provider_deadline = height + 30;
    value.review_deadline = height + 40;
    value.final_deadline = height + 50;
    value.intent = scoped_intent(&value).unwrap();
    for role in &mut value.lines {
        let terms = role.terms.as_mut().unwrap();
        terms.policy = a.policy.clone();
        terms.work_id = scoped_work_id(&value.intent, role.role, &terms.payee).unwrap();
    }
    value
}

#[test]
fn concurrent_slots_keep_independent_approval_original_holds_and_exact_recovery() {
    let Fixture {
        genesis,
        mut app,
        payer,
        provider,
        voters,
        funding,
    } = fixture(9);
    let original = app.assignment().clone();
    let mut registry = app.registry().unwrap().clone();
    registry.quorum = 2;
    let mut second = original.clone();
    second.policy = vec![80; 32];
    second.model = vec![81; 32];
    second.runtime = vec![82; 32];
    second.suite = vec![83; 32];
    second.registry_policy = registry.digest().unwrap();
    assert_eq!(
        block(
            &mut app,
            vec![publish(&second), publish_registry(&registry)]
        ),
        vec![Outcome::Rejected; 2]
    );
    set_slot_policy(
        &mut app,
        &voters,
        second.policy.clone(),
        1,
        true,
        second.id().unwrap(),
    );
    assert_eq!(
        block(&mut app, vec![publish(&second)]),
        vec![Outcome::Accepted]
    );
    assert_eq!(
        app.assignment(),
        &original,
        "another slot changed the default"
    );
    assert!(app.policy_admits_new_work());
    assert!(
        !app.policy_admits_new_work_for(&second.policy),
        "registry omitted"
    );
    let unavailable = fund_for(&funding, &second, 2, app.height());
    assert_eq!(
        block(&mut app, vec![funding_transaction(&payer, &unavailable)]),
        vec![Outcome::Rejected]
    );
    assert_eq!(
        block(&mut app, vec![publish_registry(&registry)]),
        vec![Outcome::Accepted]
    );
    assert!(app.policy_admits_new_work_for(&second.policy));
    let one = fund_for(&funding, &original, 2, app.height());
    let two = fund_for(&funding, &second, 3, app.height());
    assert_eq!(
        block(
            &mut app,
            vec![
                funding_transaction(&payer, &one),
                funding_transaction(&payer, &two)
            ]
        ),
        vec![Outcome::Accepted; 2]
    );
    assert_eq!(
        app.reservations()
            .account(&payer.public_key())
            .unwrap()
            .available,
        664
    );

    // Retiring the default cannot retire the independent slot or strand its old hold.
    set_policy(&mut app, &voters, 2, false);
    assert!(app.policy_admits_new_work_for(&second.policy));
    let disabled = fund_for(&funding, &original, 4, app.height());
    let three = fund_for(&funding, &second, 4, app.height());
    let sequence = app
        .reservations()
        .account(&provider.public_key())
        .unwrap()
        .sequence
        + 1;
    let start = control_transaction(&app, &provider, &one, 1, sequence, vec![]);
    assert_eq!(
        block(
            &mut app,
            vec![
                funding_transaction(&payer, &disabled),
                start,
                funding_transaction(&payer, &three)
            ]
        ),
        vec![Outcome::Rejected, Outcome::Accepted, Outcome::Accepted]
    );

    let mut replacement = second.clone();
    replacement.epoch += 1;
    replacement.model = vec![84; 32];
    set_slot_policy(
        &mut app,
        &voters,
        second.policy.clone(),
        2,
        true,
        replacement.id().unwrap(),
    );
    assert!(!app.policy_admits_new_work_for(&second.policy));
    let stale = fund_for(&funding, &second, 5, app.height());
    assert_eq!(
        block(
            &mut app,
            vec![funding_transaction(&payer, &stale), publish(&replacement)]
        ),
        vec![Outcome::Rejected, Outcome::Accepted]
    );
    assert_eq!(app.reservations().current_assignments().count(), 2);
    assert_eq!(app.assignment(), &original);
    let root: [u8; 32] = app.state_root().try_into().unwrap();
    let network: [u8; 32] = app.genesis_id().try_into().unwrap();
    let index_proof = app.inclusion_proof(7, &network).unwrap();
    let index =
        reference::proof::verify_catalog_for_rules(&index_proof, &network, app.height(), &root, 8)
            .unwrap();
    assert_eq!(index.entries.len(), 2);
    assert_eq!(index.entries[0].policy, original.policy);
    assert_eq!(index.entries[1].assignment, replacement.id().unwrap());
    assert!(reference::proof::verify_catalog_for_rules(
        &index_proof,
        &network,
        app.height(),
        &root,
        7
    )
    .is_err());
    let mut corrupt_index = index_proof.clone();
    let last = corrupt_index.len() - 1;
    corrupt_index[last] ^= 1;
    assert!(reference::proof::verify_catalog_for_rules(
        &corrupt_index,
        &network,
        app.height(),
        &root,
        8
    )
    .is_err());
    let current = app.inclusion_proof(4, &second.policy).unwrap();
    assert_eq!(
        reference::proof::verify_assignment_for_rules(
            &current,
            &network,
            app.height(),
            &root,
            &second.policy,
            8
        )
        .unwrap(),
        replacement
    );
    assert!(reference::proof::verify_assignment_for_rules(
        &current,
        &network,
        app.height(),
        &root,
        &original.policy,
        8
    )
    .is_err());
    assert!(reference::proof::verify_assignment_for_rules(
        &current,
        &network,
        app.height(),
        &root,
        &second.policy,
        7
    )
    .is_err());
    let historical = app.funded_assignment_proof(&two.intent).unwrap();
    assert_eq!(
        reference::proof::verify_funded_assignment_for_rules(
            &historical,
            &network,
            app.height(),
            &root,
            &two,
            8
        )
        .unwrap(),
        second
    );
    assert!(reference::proof::verify_assignment_for_rules(
        &historical,
        &network,
        app.height(),
        &root,
        &second.policy,
        8
    )
    .is_err());
    let checkpoint = app.local_checkpoint();
    app.app =
        reference::Application::restore_local_checkpoint(&genesis, &checkpoint, &root).unwrap();
    assert_eq!(app.local_checkpoint(), checkpoint);
    let mut corrupt = checkpoint.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 1;
    assert!(reference::Application::restore_local_checkpoint(&genesis, &corrupt, &root).is_err());
    while app.height() <= three.final_deadline + RETIRED_HOLD_GRACE_BLOCKS {
        block(&mut app, vec![]);
    }
    assert_eq!(app.reservations().reservations().count(), 0);
    assert_eq!(
        app.reservations().assignments().count(),
        2,
        "current disabled slot lost its epoch"
    );
    assert_eq!(app.registries().count(), 2);
    assert_eq!(
        app.reservations()
            .account(&payer.public_key())
            .unwrap()
            .available,
        1000
    );
    let absent = app.absence_proof(2, &two.intent).unwrap();
    let root: [u8; 32] = app.state_root().try_into().unwrap();
    reference::proof::verify_absence_for_rules(
        &absent,
        &network,
        app.height(),
        &root,
        2,
        &two.intent,
        8,
    )
    .unwrap();
    app.app =
        reference::Application::restore_local_checkpoint(&genesis, &app.local_checkpoint(), &root)
            .unwrap();
    assert_eq!(
        block(
            &mut app,
            vec![funding_transaction(&payer, &two), publish(&second)]
        ),
        vec![Outcome::Rejected; 2]
    );
    assert_eq!(
        app.reservations()
            .current_assignment_for(&second.policy)
            .unwrap(),
        &replacement
    );
}

#[test]
fn catalog_slots_are_explicit_bounded_and_epoch_scoped() {
    let f = fixture(9);
    let mut book = f.app.reservations().clone();
    let initial = book.assignment().clone();
    let mut other = initial.clone();
    other.policy = vec![80; 32];
    let mut invalid = other.clone();
    invalid.epoch = 2;
    assert!(book.activate_assignment(invalid).is_err());
    let mut invalid = other.clone();
    invalid.genesis[0] ^= 1;
    assert!(book.activate_assignment(invalid).is_err());
    for key in 3..66 {
        other.policy = vec![key; 32];
        book.activate_assignment(other.clone()).unwrap();
    }
    assert_eq!(book.current_assignments().count(), 64);
    other.policy = vec![90; 32];
    assert!(book.activate_assignment(other.clone()).is_err());
    other.policy = vec![3; 32];
    other.epoch = 2;
    book.activate_assignment(other.clone()).unwrap();
    assert!(book.activate_assignment(other).is_err());
    assert_eq!(book.assignment(), &initial);
    let legacy = fixture(8);
    let mut book = legacy.app.reservations().clone();
    let mut other = book.assignment().clone();
    other.policy = vec![80; 32];
    other.epoch = 2;
    assert!(book.activate_assignment(other).is_err());
}
