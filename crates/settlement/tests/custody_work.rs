//! Signature/scope fixtures. These do not claim an executed storage lease.
use dainet_settlement::{
    custody_work::*, reference_funding::*, service_work::TransferChunk, wire::Line,
};
use ed25519_dalek::{Signer, SigningKey};
use prost::Message;

fn key(n: u8) -> Vec<u8> {
    SigningKey::from_bytes(&[n; 32])
        .verifying_key()
        .to_bytes()
        .to_vec()
}
fn fixture() -> (CustodyJob, Assignment, Reservation, CustodyOffer) {
    let mut assignment = Assignment {
        genesis: vec![1; 32],
        policy: vec![2; 32],
        epoch: 1,
        model: vec![3; 32],
        runtime: custody_runtime().to_vec(),
        suite: custody_suite().to_vec(),
        reviewers: (3..7).map(key).collect(),
        adjudicators: (7..11).map(key).collect(),
        challenge_blocks: 5,
        maximum_lifetime_blocks: 200,
        registry_policy: vec![8; 32],
    };
    assignment.reviewers.sort();
    assignment.adjudicators.sort();
    let mut chunks = [
        b"first storage chunk".as_slice(),
        b"different second chunk".as_slice(),
    ]
    .into_iter()
    .map(|b| TransferChunk {
        digest: blake3::derive_key("dainet/chunk/v1", b).to_vec(),
        bytes: b.len() as u64,
    })
    .collect::<Vec<_>>();
    chunks.sort_by(|a, b| a.digest.cmp(&b.digest));
    let job = CustodyJob {
        version: 1,
        genesis: assignment.genesis.clone(),
        reservation_genesis: vec![9; 32],
        assignment: assignment.id().unwrap(),
        model: assignment.model.clone(),
        payer: key(1),
        provider: key(2),
        request_nonce: vec![10; 32],
        chunks,
        lease_seconds: 30,
        response_seconds: 15,
    };
    let mut funding = Funding {
        version: 3,
        genesis: job.genesis.clone(),
        payer: job.payer.clone(),
        sequence: 1,
        intent: vec![],
        assignment: job.assignment.clone(),
        job: job.commitment().unwrap().to_vec(),
        provider: job.provider.clone(),
        lines: vec![],
        maximum_debit: 10000,
        provider_deadline: 20,
        review_deadline: 100,
        final_deadline: 120,
        reservation_genesis: job.reservation_genesis.clone(),
    };
    funding.intent = scoped_intent(&funding).unwrap();
    for (role, keys) in [
        (1, vec![key(2)]),
        (2, assignment.reviewers.clone()),
        (3, assignment.adjudicators.clone()),
    ] {
        for payee in keys {
            funding.lines.push(RoleLine {
                role,
                terms: Some(Line {
                    work_id: scoped_work_id(&funding.intent, role, &payee).unwrap(),
                    payee,
                    policy: assignment.policy.clone(),
                    job_commitment: funding.job.clone(),
                    maximum_units: if role == 1 { job.units().unwrap() } else { 1 },
                    price_numerator: 1,
                    price_denominator: 1,
                }),
            });
        }
    }
    let starts = vec![
        RoleStart {
            work_id: scoped_work_id(&funding.intent, 1, &job.provider).unwrap(),
            nonce: vec![46; 32],
            height: 2,
        },
        RoleStart {
            work_id: scoped_work_id(&funding.intent, 2, &key(3)).unwrap(),
            nonce: vec![47; 32],
            height: 4,
        },
    ];
    let mut reservation = Reservation {
        funding: Some(funding),
        remaining: 10000,
        starts,
        ..Default::default()
    };
    let offer = CustodyOffer::for_started_job(&job, &assignment, &reservation).unwrap();
    reservation.result = offer.commitment().unwrap().to_vec();
    (job, assignment, reservation, offer)
}
fn round(job: &CustodyJob, offer: &CustodyOffer, index: u32, nonce: u8) -> Round {
    round_by(job, offer, index, nonce, 3)
}
fn round_by(job: &CustodyJob, offer: &CustodyOffer, index: u32, nonce: u8, identity: u8) -> Round {
    let witness = SigningKey::from_bytes(&[identity; 32]);
    let provider = SigningKey::from_bytes(&[2; 32]);
    let challenge = Challenge {
        version: 1,
        offer: Some(offer.clone()),
        witness: key(identity),
        work_id: scoped_work_id(&offer.intent, 2, &key(identity)).unwrap(),
        start_nonce: vec![47; 32],
        started_at: 1000,
        round: index,
        nonce: vec![nonce; 32],
        issued_at: 1000 + job.lease_seconds * u64::from(index) / 2,
    };
    let signed = SignedChallenge {
        signature: witness
            .sign(&challenge_signing_bytes(&challenge))
            .to_bytes()
            .to_vec(),
        challenge: Some(challenge),
    };
    let chunk = signed.selected_chunk(job).unwrap();
    let answer = Answer {
        version: 1,
        challenge: signed.commitment().to_vec(),
        chunk: chunk.digest.clone(),
        bytes: chunk.bytes,
    };
    let signed_answer = SignedAnswer {
        signature: provider
            .sign(&answer_signing_bytes(&answer))
            .to_bytes()
            .to_vec(),
        answer: Some(answer),
    };
    let mut round = Round {
        acknowledged_at: signed.challenge.as_ref().unwrap().issued_at + 1,
        challenge: Some(signed),
        answer: Some(signed_answer),
        acknowledgment: vec![],
    };
    round.acknowledgment = witness
        .sign(&acknowledgment_signing_bytes(&round))
        .to_bytes()
        .to_vec();
    round
}
fn observation(job: &CustodyJob, offer: &CustodyOffer) -> Observation {
    Observation {
        version: 1,
        rounds: (0..3).map(|i| round(job, offer, i, 20 + i as u8)).collect(),
    }
}
#[test]
fn custody_is_exact_byte_seconds_and_cannot_reuse_transfer_or_inference_authority() {
    let (job, assignment, reservation, _) = fixture();
    assert_eq!(
        job.units().unwrap(),
        job.chunks.iter().map(|c| c.bytes).sum::<u64>() * 30
    );
    job.validate_funding(&assignment, &reservation).unwrap();
    assert_ne!(
        job.commitment().unwrap(),
        job.content().commitment().unwrap()
    );
    assert!(job
        .content()
        .validate_funding(&assignment, &reservation)
        .is_err());
    assert_eq!(
        CustodyJob::decode_canonical(&job.encode_to_vec()).unwrap(),
        job
    );
    for seconds in [0, 29, 301, u64::MAX] {
        let mut bad = job.clone();
        bad.lease_seconds = seconds;
        assert!(bad.units().is_err());
    }
    let mut bad = job.clone();
    bad.provider = bad.payer.clone();
    assert!(bad.units().is_err());
    let mut bad = job.clone();
    bad.chunks.push(bad.chunks[0].clone());
    assert!(bad.units().is_err());
    let mut bad = job.clone();
    bad.chunks[0].bytes = MAX_CHUNK_BYTES + 1;
    assert!(bad.units().is_err());
    let mut changed = assignment.clone();
    changed.runtime = dainet_settlement::service_work::transfer_runtime().to_vec();
    assert!(job.validate_funding(&changed, &reservation).is_err());
    let mut bytes = job.encode_to_vec();
    bytes.extend_from_slice(&[88, 1]);
    assert!(CustodyJob::decode_canonical(&bytes).is_err());
}
#[test]
fn custody_requires_three_distinct_signed_rounds_spanning_the_lease() {
    let (job, assignment, reservation, offer) = fixture();
    let observation = observation(&job, &offer);
    observation
        .verify_funding(&job, &assignment, &reservation)
        .unwrap();
    assert_eq!(
        Observation::decode_canonical(&observation.encode_to_vec(), &job).unwrap(),
        observation
    );
    let mut bad = observation.clone();
    bad.rounds.remove(0);
    assert!(bad.verify(&job).is_err());
    let mut bad = observation.clone();
    bad.rounds[2] = round(&job, &offer, 2, 20);
    assert!(bad.verify(&job).is_err());
    let mut bad = observation.clone();
    bad.rounds.swap(0, 1);
    assert!(bad.verify(&job).is_err());
    let mut bad = observation.clone();
    bad.rounds[2].acknowledgment[0] ^= 1;
    assert!(bad.verify(&job).is_err());
    let mut bad = observation.clone();
    bad.rounds[1]
        .answer
        .as_mut()
        .unwrap()
        .answer
        .as_mut()
        .unwrap()
        .bytes += 1;
    assert!(bad.verify(&job).is_err());
    let mut early = observation.rounds[2].challenge.clone().unwrap();
    let c = early.challenge.as_mut().unwrap();
    c.issued_at -= 1;
    early.signature = SigningKey::from_bytes(&[3; 32])
        .sign(&challenge_signing_bytes(c))
        .to_bytes()
        .to_vec();
    assert!(early.verify(&job).is_err());
    let mut late = observation.rounds[0].clone();
    late.acknowledged_at += job.response_seconds;
    late.acknowledgment = SigningKey::from_bytes(&[3; 32])
        .sign(&acknowledgment_signing_bytes(&late))
        .to_bytes()
        .to_vec();
    assert!(late.verify(&job).is_err());
    let mut substituted = reservation.clone();
    substituted.starts[1].nonce[0] ^= 1;
    assert!(observation
        .verify_funding(&job, &assignment, &substituted)
        .is_err());
    let mut substituted = reservation.clone();
    substituted.result[0] ^= 1;
    assert!(observation
        .verify_funding(&job, &assignment, &substituted)
        .is_err());
}

#[test]
fn historical_custody_requires_exact_assigned_observation_quorum_and_matching_votes() {
    let (job, assignment, mut reservation, offer) = fixture();
    let mut reviews = vec![];
    for identity in 3..6 {
        let witness = SigningKey::from_bytes(&[identity; 32]);
        let work = scoped_work_id(&offer.intent, 2, &key(identity)).unwrap();
        if identity != 3 {
            reservation.starts.push(RoleStart {
                work_id: work.clone(),
                nonce: vec![47; 32],
                height: 4,
            });
        }
        let observation = Observation {
            version: 1,
            rounds: (0..3)
                .map(|i| round_by(&job, &offer, i, 20 + i as u8, identity))
                .collect(),
        };
        let decision = Decision {
            version: 1,
            phase: 1,
            genesis: job.reservation_genesis.clone(),
            intent: offer.intent.clone(),
            assignment: job.assignment.clone(),
            assignment_epoch: assignment.epoch,
            job: job.commitment().unwrap().to_vec(),
            suite: custody_suite().to_vec(),
            provider_work_id: offer.work_id.clone(),
            provider_start_nonce: offer.start_nonce.clone(),
            provider_result: offer.commitment().unwrap().to_vec(),
            expected_result: offer.commitment().unwrap().to_vec(),
            accepted: true,
            provider_units: job.units().unwrap(),
            challenge: vec![],
        };
        let vote = DecisionVote {
            key: key(identity),
            work_id: work.clone(),
            start_nonce: vec![47; 32],
            signature: witness
                .sign(&decision_vote_signing_bytes(&decision, &work, &[47; 32]))
                .to_bytes()
                .to_vec(),
        };
        let evidence = ReviewEvidence {
            version: 1,
            job: Some(job.clone()),
            observation: Some(observation),
            certificate: Some(DecisionCertificate {
                decision: Some(decision),
                votes: vec![vote],
            }),
        };
        evidence.verify_funding(&assignment, &reservation).unwrap();
        assert_eq!(
            ReviewEvidence::decode_canonical(&evidence.encode_to_vec()).unwrap(),
            evidence
        );
        reviews.push(evidence);
    }
    assert_eq!(
        verify_historical_quorum(&job, &assignment, &reservation, &reviews).unwrap(),
        offer.commitment().unwrap()
    );
    assert!(verify_historical_quorum(&job, &assignment, &reservation, &reviews[..2]).is_err());
    let mut repeated = reviews.clone();
    repeated[2] = repeated[0].clone();
    assert!(verify_historical_quorum(&job, &assignment, &reservation, &repeated).is_err());
    let mut forged = reviews.clone();
    forged[0].certificate.as_mut().unwrap().votes[0].signature[0] ^= 1;
    assert!(verify_historical_quorum(&job, &assignment, &reservation, &forged).is_err());
    let mut substituted = reviews.clone();
    substituted[0].certificate = reviews[1].certificate.clone();
    assert!(verify_historical_quorum(&job, &assignment, &reservation, &substituted).is_err());
    let mut no_start = reservation.clone();
    no_start.starts.pop();
    assert!(verify_historical_quorum(&job, &assignment, &no_start, &reviews).is_err());
    // This is historical verification only: current lifecycle is not rewritten
    // to trick an active-review verifier, and fresh samples are not substituted.
    reservation.challenge = vec![77; 32];
    verify_historical_quorum(&job, &assignment, &reservation, &reviews).unwrap();
}
