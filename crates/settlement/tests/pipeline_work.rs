//! Scope/accounting tests with synthetic identities and activation bytes.
//! No model execution or network admission is claimed by these fixtures.
use dainet_settlement::{pipeline_work::*, reference_funding::*, wire::Line};
use ed25519_dalek::SigningKey;
use prost::Message;
fn key(n: u8) -> Vec<u8> {
    SigningKey::from_bytes(&[n; 32])
        .verifying_key()
        .to_bytes()
        .to_vec()
}
fn fixture() -> (StageJob, Assignment) {
    let mut assignment = Assignment {
        genesis: vec![1; 32],
        policy: vec![2; 32],
        epoch: 1,
        model: vec![3; 32],
        runtime: pipeline_runtime(&[4; 32]).unwrap().to_vec(),
        suite: pipeline_suite().to_vec(),
        reviewers: (4..8).map(key).collect(),
        adjudicators: (8..12).map(key).collect(),
        challenge_blocks: 5,
        maximum_lifetime_blocks: 200,
        registry_policy: vec![8; 32],
    };
    assignment.reviewers.sort();
    assignment.adjudicators.sort();
    let parent = Parent {
        version: 1,
        genesis: assignment.genesis.clone(),
        reservation_genesis: vec![9; 32],
        assignment: assignment.id().unwrap(),
        model: assignment.model.clone(),
        adapter: vec![4; 32],
        payer: key(1),
        providers: vec![key(2), key(3)],
        nonce: vec![10; 32],
        prompt: "hello".into(),
        max_tokens: 4,
        hybrid: false,
        stage_ceilings: vec![10, 10],
        maximum_debit: 80,
        expires_at: 1000,
        profile: vec![12; 32],
    };
    (
        StageJob {
            version: 1,
            parent: Some(parent),
            stage: 1,
            generated: vec![],
            activation: vec![],
            prompt_tokens: 0,
            previous_result: vec![],
        },
        assignment,
    )
}
fn funded(job: &StageJob, a: &Assignment) -> Reservation {
    let p = job.validate().unwrap();
    let mut f = Funding {
        version: 3,
        genesis: p.genesis.clone(),
        payer: p.payer.clone(),
        sequence: 1,
        intent: vec![],
        assignment: p.assignment.clone(),
        job: job.commitment().unwrap().to_vec(),
        provider: job.provider().unwrap().to_vec(),
        lines: vec![],
        maximum_debit: 10,
        provider_deadline: 20,
        review_deadline: 100,
        final_deadline: 120,
        reservation_genesis: p.reservation_genesis.clone(),
    };
    f.intent = scoped_intent(&f).unwrap();
    for (role, keys) in [
        (1, vec![f.provider.clone()]),
        (2, a.reviewers.clone()),
        (3, a.adjudicators.clone()),
    ] {
        for payee in keys {
            f.lines.push(RoleLine {
                role,
                terms: Some(Line {
                    work_id: scoped_work_id(&f.intent, role, &payee).unwrap(),
                    payee,
                    policy: a.policy.clone(),
                    job_commitment: f.job.clone(),
                    maximum_units: 1,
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
fn finite_parent_ceiling_route_scope_and_hybrid_local_work_are_bound() {
    let (job, a) = fixture();
    let parent = job.parent.as_ref().unwrap();
    parent.validate_assignment(&a).unwrap();
    let reservation = funded(&job, &a);
    job.validate_funding(&a, &reservation).unwrap();
    assert_eq!(
        StageJob::decode_canonical(&job.encode_to_vec()).unwrap(),
        job
    );
    for change in 0..6 {
        let mut p = parent.clone();
        match change {
            0 => p.maximum_debit = 79,
            1 => p.stage_ceilings[0] = u64::MAX,
            2 => p.providers[1] = p.providers[0].clone(),
            3 => p.providers[0] = p.payer.clone(),
            4 => p.max_tokens = 5,
            _ => p.prompt = "x".repeat(4097),
        };
        assert!(p.validate().is_err());
    }
    let mut p = parent.clone();
    p.providers[0] = p.payer.clone();
    p.hybrid = true;
    p.stage_ceilings[0] = 0;
    p.maximum_debit = 40;
    p.validate_assignment(&a).unwrap();
    let mut hybrid = job.clone();
    hybrid.parent = Some(p);
    assert!(hybrid.validate().is_ok());
    assert!(hybrid.validate_funding(&a, &reservation).is_err());
    let mut wrong = job.clone();
    wrong.parent.as_mut().unwrap().nonce[0] ^= 1;
    assert!(wrong.validate_funding(&a, &reservation).is_err());
    wrong = job.clone();
    wrong.parent.as_mut().unwrap().providers[1] = a.reviewers[0].clone();
    assert!(wrong
        .parent
        .as_ref()
        .unwrap()
        .validate_assignment(&a)
        .is_err());
    let mut f = reservation;
    f.funding.as_mut().unwrap().maximum_debit = 11;
    assert!(job.validate_funding(&a, &f).is_err());
}
#[test]
fn stage_input_framing_predecessor_and_output_unit_cannot_be_substituted() {
    let (first, a) = fixture();
    let mut job = first.clone();
    job.stage = 2;
    job.prompt_tokens = 2;
    job.activation = vec![0; 256];
    job.previous_result = vec![11; 32];
    let reservation = funded(&job, &a);
    job.validate_funding(&a, &reservation).unwrap();
    assert_ne!(job.commitment().unwrap(), first.commitment().unwrap());
    for change in 0..7 {
        let mut bad = job.clone();
        match change {
            0 => bad.activation.pop().map(|_| ()).unwrap(),
            1 => bad.activation[..4].copy_from_slice(&f32::NAN.to_le_bytes()),
            2 => bad.prompt_tokens = 65,
            3 => bad.generated = 16u32.to_le_bytes().to_vec(),
            4 => bad.generated = vec![0; 16],
            5 => bad.previous_result.clear(),
            _ => bad.stage = 3,
        };
        assert!(bad.validate().is_err());
    }
    let mut second = job.clone();
    second.previous_result[0] ^= 1;
    assert!(second.validate_funding(&a, &reservation).is_err());
    let mut later = first;
    later.generated = 1u32.to_le_bytes().to_vec();
    assert!(later.validate().is_err());
    later.previous_result = job.commitment().unwrap().to_vec();
    later.validate().unwrap();
    let mut encoded = job.encode_to_vec();
    encoded.extend([0x78, 0x01]);
    assert!(StageJob::decode_canonical(&encoded).is_err());
    let mut extra = reservation;
    extra
        .funding
        .as_mut()
        .unwrap()
        .lines
        .iter_mut()
        .find(|l| l.role == 1)
        .unwrap()
        .terms
        .as_mut()
        .unwrap()
        .maximum_units = 2;
    assert!(job.validate_funding(&a, &extra).is_err());
}
