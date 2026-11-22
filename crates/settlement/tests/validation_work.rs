//! Scope/accounting checks only; no executed model validation is claimed.
use dainet_settlement::{reference_funding::*, validation_work::*, wire::Line};
use ed25519_dalek::SigningKey;
use prost::Message;

fn key(n: u8) -> Vec<u8> {
    SigningKey::from_bytes(&[n; 32])
        .verifying_key()
        .to_bytes()
        .to_vec()
}
fn fixture() -> (ValidationJob, Assignment) {
    let mut assignment = Assignment {
        genesis: vec![1; 32],
        policy: vec![2; 32],
        epoch: 1,
        model: vec![3; 32],
        runtime: validation_runtime(&[4; 32]).unwrap().to_vec(),
        suite: validation_suite().to_vec(),
        reviewers: (3..7).map(key).collect(),
        adjudicators: (7..11).map(key).collect(),
        challenge_blocks: 5,
        maximum_lifetime_blocks: 200,
        registry_policy: vec![8; 32],
    };
    assignment.reviewers.sort();
    assignment.adjudicators.sort();
    let job = ValidationJob {
        version: 1,
        genesis: assignment.genesis.clone(),
        reservation_genesis: vec![9; 32],
        assignment: assignment.id().unwrap(),
        model: assignment.model.clone(),
        payer: key(1),
        provider: key(2),
        request_nonce: vec![10; 32],
        proposal: vec![11; 32],
        proposer: key(1),
        adapter: vec![4; 32],
    };
    (job, assignment)
}
fn reservation(job: &ValidationJob, assignment: &Assignment, units: u64) -> Reservation {
    let mut f = Funding {
        version: 3,
        genesis: job.genesis.clone(),
        payer: job.payer.clone(),
        sequence: 1,
        intent: vec![],
        assignment: job.assignment.clone(),
        job: job.commitment().unwrap().to_vec(),
        provider: job.provider.clone(),
        lines: vec![],
        maximum_debit: 100,
        provider_deadline: 20,
        review_deadline: 100,
        final_deadline: 120,
        reservation_genesis: job.reservation_genesis.clone(),
    };
    f.intent = scoped_intent(&f).unwrap();
    for (role, keys) in [
        (1, vec![job.provider.clone()]),
        (2, assignment.reviewers.clone()),
        (3, assignment.adjudicators.clone()),
    ] {
        for payee in keys {
            f.lines.push(RoleLine {
                role,
                terms: Some(Line {
                    work_id: scoped_work_id(&f.intent, role, &payee).unwrap(),
                    payee,
                    policy: assignment.policy.clone(),
                    job_commitment: f.job.clone(),
                    maximum_units: if role == 1 { units } else { 1 },
                    price_numerator: 1,
                    price_denominator: 1,
                }),
            });
        }
    }
    Reservation {
        funding: Some(f),
        ..Default::default()
    }
}

#[test]
fn validation_is_one_scoped_execution_and_cannot_pay_the_proposer() {
    let (job, assignment) = fixture();
    let funded = reservation(&job, &assignment, 1);
    job.validate_funding(&assignment, &funded).unwrap();
    assert!(job
        .validate_funding(&assignment, &reservation(&job, &assignment, 2))
        .is_err());
    let mut changed = job.clone();
    changed.proposer = changed.provider.clone();
    assert!(changed.units().is_err());
    changed = job.clone();
    changed.proposer = assignment.reviewers[0].clone();
    assert!(changed.validate_assignment(&assignment).is_err());
    changed = job.clone();
    changed.proposer = assignment.adjudicators[0].clone();
    assert!(changed.validate_assignment(&assignment).is_err());
    // A proposer may pay independent validators; it cannot be their executor.
    assert_eq!(job.proposer, job.payer);
}

#[test]
fn proposal_adapter_and_nonce_cannot_be_substituted_into_a_funded_validation() {
    let (job, assignment) = fixture();
    let funded = reservation(&job, &assignment, 1);
    for field in 0..5 {
        let mut changed = job.clone();
        match field {
            0 => changed.proposal[0] ^= 1,
            1 => changed.request_nonce[0] ^= 1,
            2 => changed.adapter[0] ^= 1,
            3 => changed.reservation_genesis[0] ^= 1,
            _ => changed.model[0] ^= 1,
        }
        assert!(changed.validate_funding(&assignment, &funded).is_err());
    }
    assert_eq!(
        ValidationJob::decode_canonical(&job.encode_to_vec()).unwrap(),
        job
    );
    let mut unknown = job.encode_to_vec();
    unknown.extend([0x78, 1]);
    assert!(ValidationJob::decode_canonical(&unknown).is_err());
    assert!(validation_runtime(&[0; 32]).is_err());
    assert_ne!(
        validation_runtime(&job.adapter).unwrap().as_slice(),
        job.adapter
    );
    assert_ne!(
        validation_suite(),
        dainet_settlement::custody_work::custody_suite()
    );
}
