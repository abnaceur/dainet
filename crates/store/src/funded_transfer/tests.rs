use super::*;
use crate::manifest::{self, Artifact, Chunk};
use dainet_settlement::{
    reference_funding::{scoped_intent, scoped_work_id, Funding, RoleLine, RoleStart},
    service_work::{transfer_runtime, transfer_suite, verify_transfer_receipt, TransferChunk},
    wire::Line,
};

pub(crate) struct Fixture {
    pub(crate) payer: Identity,
    pub(crate) provider: Identity,
    pub(crate) reviewers: Vec<Identity>,
    pub(crate) assignment: Assignment,
    pub(crate) reservation: Reservation,
    pub(crate) job: TransferJob,
    pub(crate) manifest: Manifest,
    pub(crate) bytes: Vec<Vec<u8>>,
}
impl Fixture {
    pub(crate) fn new() -> Self {
        let payer = Identity::generate();
        let provider = Identity::generate();
        let data: Vec<u8> = (0..70001).map(|i| (i % 251) as u8).collect();
        let chunks: Vec<_> = data
            .chunks(32768)
            .map(|b| Chunk {
                hash: manifest::hash("dainet/chunk/v1", b),
                size: b.len() as u64,
            })
            .collect();
        let manifest = Manifest {
            version: 1,
            name: "funded-transfer-fixture".into(),
            model_version: "1".into(),
            source: "generated local storage bytes".into(),
            author: "dainet tests".into(),
            license: "Apache-2.0".into(),
            architecture: "fixture".into(),
            task: "integrity".into(),
            quantization: "none".into(),
            runtime: "none".into(),
            runtime_version: "1".into(),
            strategies: vec!["whole".into()],
            stage_boundaries: vec![],
            minimum_ram: 0,
            minimum_vram: 0,
            tested_compatibility: "storage only, not ML execution".into(),
            validation_suite: "store-v1".into(),
            chunk_size: 32768,
            artifacts: vec![Artifact {
                path: "fixture.safetensors".into(),
                hash: manifest::hash("dainet/artifact/v1", &data),
                size: data.len() as u64,
                chunks: chunks.clone(),
            }],
            merkle_root: manifest::merkle(&chunks).unwrap(),
            total_size: data.len() as u64,
            proposer: provider.public_key().to_vec(),
            remote_code: false,
            weight_format: "safetensors".into(),
        };
        let mut reviewers: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
        reviewers.sort_by_key(Identity::public_key);
        let mut assignment = Assignment {
            genesis: vec![1; 32],
            policy: vec![2; 32],
            epoch: 1,
            model: hex::decode(manifest.id().unwrap().strip_prefix("blake3:").unwrap()).unwrap(),
            runtime: transfer_runtime().to_vec(),
            suite: transfer_suite().to_vec(),
            reviewers: reviewers
                .iter()
                .map(|key| key.public_key().to_vec())
                .collect(),
            adjudicators: (0..4)
                .map(|_| Identity::generate().public_key().to_vec())
                .collect(),
            challenge_blocks: 2,
            maximum_lifetime_blocks: 100,
            registry_policy: vec![3; 32],
        };
        assignment.reviewers.sort();
        assignment.adjudicators.sort();
        let mut ordered: Vec<_> = chunks
            .iter()
            .zip(data.chunks(32768))
            .map(|(c, b)| {
                (
                    hex::decode(c.hash.strip_prefix("blake3:").unwrap()).unwrap(),
                    b.to_vec(),
                )
            })
            .collect();
        ordered.sort_by(|a, b| a.0.cmp(&b.0));
        let job = TransferJob {
            version: 1,
            genesis: assignment.genesis.clone(),
            reservation_genesis: vec![4; 32],
            assignment: assignment.id().unwrap(),
            model: assignment.model.clone(),
            payer: payer.public_key().to_vec(),
            provider: provider.public_key().to_vec(),
            recipient: payer.public_key().to_vec(),
            request_nonce: vec![5; 32],
            chunks: ordered
                .iter()
                .map(|(digest, bytes)| TransferChunk {
                    digest: digest.clone(),
                    bytes: bytes.len() as u64,
                })
                .collect(),
        };
        let mut funding = Funding {
            version: 3,
            genesis: job.genesis.clone(),
            reservation_genesis: job.reservation_genesis.clone(),
            assignment: job.assignment.clone(),
            payer: job.payer.clone(),
            provider: job.provider.clone(),
            sequence: 1,
            intent: vec![],
            job: job.commitment().unwrap().to_vec(),
            lines: vec![],
            maximum_debit: 100,
            provider_deadline: 20,
            review_deadline: 25,
            final_deadline: 30,
        };
        funding.intent = scoped_intent(&funding).unwrap();
        for (role, payees) in [
            (1, vec![job.provider.clone()]),
            (2, assignment.reviewers.clone()),
            (3, assignment.adjudicators.clone()),
        ] {
            for payee in payees {
                funding.lines.push(RoleLine {
                    role,
                    terms: Some(Line {
                        work_id: scoped_work_id(&funding.intent, role, &payee).unwrap(),
                        payee,
                        policy: assignment.policy.clone(),
                        job_commitment: funding.job.clone(),
                        maximum_units: if role == 1 { job.units().unwrap() } else { 1 },
                        price_numerator: 1,
                        price_denominator: if role == 1 { 1024 } else { 1 },
                    }),
                });
            }
        }
        let start = RoleStart {
            work_id: funding.lines[0].terms.as_ref().unwrap().work_id.clone(),
            nonce: vec![6; 32],
            height: 11,
        };
        let reservation = Reservation {
            funding: Some(funding),
            remaining: 76,
            starts: vec![start],
            ..Default::default()
        };
        Self {
            payer,
            provider,
            reviewers,
            assignment,
            reservation,
            job,
            manifest,
            bytes: ordered.into_iter().map(|(_, b)| b).collect(),
        }
    }
    fn delivery(&self) -> Result<Delivery> {
        Delivery::new(
            self.job.clone(),
            &self.assignment,
            &self.reservation,
            &self.manifest,
            12,
        )
    }
    fn complete(&self) -> Delivery {
        let mut d = self.delivery().unwrap();
        for (index, bytes) in self.bytes.iter().enumerate() {
            for (part, frame) in bytes.chunks(4096).enumerate() {
                d.push(index, (part * 4096) as u64, frame).unwrap();
            }
        }
        d
    }
}

#[test]
fn exact_streamed_delivery_and_recipient_receipt_bind_funded_scope() {
    let f = Fixture::new();
    let bytes = f.complete().acknowledge(&f.payer).unwrap();
    let result = verify_transfer_receipt(&bytes, &f.job, &f.assignment, &f.reservation).unwrap();
    assert_ne!(result, [0; 32]);
    assert_eq!(f.job.units().unwrap(), 70001);
    let receipt = SignedTransferReceipt::decode(bytes.as_slice()).unwrap();
    assert_eq!(receipt.receipt.as_ref().unwrap().bytes, 70001);
    for mutation in 0..6 {
        let mut altered = receipt.clone();
        let r = altered.receipt.as_mut().unwrap();
        match mutation {
            0 => r.bytes += 1,
            1 => r.intent[0] ^= 1,
            2 => r.start_nonce[0] ^= 1,
            3 => r.work_id[0] ^= 1,
            4 => r.job[0] ^= 1,
            _ => r.version = 2,
        }
        // Even a valid recipient signature cannot substitute another funded scope.
        altered.signature = f.payer.sign(&transfer_receipt_signing_bytes(r)).to_vec();
        assert!(verify_transfer_receipt(
            &altered.encode_to_vec(),
            &f.job,
            &f.assignment,
            &f.reservation
        )
        .is_err());
    }
    let mut forged = bytes.clone();
    *forged.last_mut().unwrap() ^= 1;
    assert!(verify_transfer_receipt(&forged, &f.job, &f.assignment, &f.reservation).is_err());
    let mut trailing = bytes;
    trailing.extend_from_slice(&[0xf8, 7, 1]);
    assert!(verify_transfer_receipt(&trailing, &f.job, &f.assignment, &f.reservation).is_err());
    assert!(f.complete().acknowledge(&Identity::generate()).is_err());
    assert!(f.delivery().unwrap().acknowledge(&f.payer).is_err());
}

#[test]
fn corruption_replay_truncation_and_changed_authority_never_acknowledge() {
    let f = Fixture::new();
    for mutation in 0..5 {
        let mut d = f.delivery().unwrap();
        let mut bytes = f.bytes[0].clone();
        match mutation {
            0 => {
                bytes[0] ^= 1;
                assert!(d.push(0, 0, &bytes).is_err());
            }
            1 => {
                assert!(d.push(1, 0, &bytes).is_err());
            }
            2 => {
                assert!(d.push(0, 1, &bytes).is_err());
            }
            3 => {
                bytes.push(0);
                assert!(d.push(0, 0, &bytes).is_err());
            }
            _ => {
                d.push(0, 0, &bytes).unwrap();
                assert!(d.push(0, 0, &bytes).is_err());
            }
        }
        assert!(d.push(0, 0, &f.bytes[0]).is_err());
        assert!(d.acknowledge(&f.payer).is_err());
    }
    let mut d = f.delivery().unwrap();
    d.push(0, 0, &f.bytes[0][..10]).unwrap();
    assert!(d.acknowledge(&f.payer).is_err());
    for mutation in 0..9 {
        let mut job = f.job.clone();
        let mut a = f.assignment.clone();
        let mut r = f.reservation.clone();
        let mut m = f.manifest.clone();
        match mutation {
            0 => job.chunks.push(job.chunks[0].clone()),
            1 => job.provider = job.payer.clone(),
            2 => job.recipient = Identity::generate().public_key().to_vec(),
            3 => a.runtime[0] ^= 1,
            4 => r.cancelled = true,
            5 => r.starts.clear(),
            6 => r.starts[0].height = 13,
            7 => r.result = vec![7; 32],
            _ => m.name.push('x'),
        }
        assert!(Delivery::new(job, &a, &r, &m, 12).is_err());
    }
    assert!(Delivery::new(
        f.job.clone(),
        &f.assignment,
        &f.reservation,
        &f.manifest,
        20
    )
    .is_err());
    let mut encoded = f.job.encode_to_vec();
    encoded.extend_from_slice(&[0xf8, 7, 1]);
    assert!(TransferJob::decode_canonical(&encoded).is_err());
    let mut duplicate = f.job.clone();
    duplicate.chunks[1] = duplicate.chunks[0].clone();
    assert!(duplicate.units().is_err());
    let mut huge = f.job.clone();
    huge.chunks[0].bytes = u64::MAX;
    assert!(huge.units().is_err());
}

#[test]
fn streamed_receipt_settles_once_from_finite_hold_and_survives_checkpoint() {
    use dainet_settlement::reference_funding::{
        self as rf, operation, Control, Decision, DecisionCertificate, DecisionVote, Operation,
        ReservationBook, ReservationGenesis, SignedControl, SignedFunding,
    };
    use dainet_settlement::wire::{Allocation, OrderedBlock};
    fn block(book: &mut ReservationBook, transactions: Vec<Vec<u8>>) -> Vec<anyhow::Result<()>> {
        book.apply_ordered_block(
            &OrderedBlock {
                height: book.height() + 1,
                transactions,
            }
            .encode_to_vec(),
        )
        .unwrap()
    }
    fn control(
        book: &ReservationBook,
        funding: &Funding,
        key: &Identity,
        action: u32,
        result: Vec<u8>,
    ) -> Vec<u8> {
        let line = funding
            .lines
            .iter()
            .filter_map(|l| l.terms.as_ref())
            .find(|l| l.payee == key.public_key())
            .unwrap();
        let command = Control {
            genesis: book.genesis_id().to_vec(),
            issuer: key.public_key().to_vec(),
            sequence: book.account(&key.public_key()).unwrap().sequence + 1,
            intent: funding.intent.clone(),
            action,
            work_id: line.work_id.clone(),
            nonce: vec![6; 32],
            result,
        };
        Operation {
            action: Some(operation::Action::Control(SignedControl {
                signature: key.sign(&rf::control_signing_bytes(&command)).to_vec(),
                command: Some(command),
            })),
        }
        .encode_to_vec()
    }
    let mut f = Fixture::new();
    let genesis = ReservationGenesis {
        version: 7,
        assignment: Some(f.assignment.clone()),
        allocations: vec![Allocation {
            account: f.job.payer.clone(),
            amount: 100,
        }],
    }
    .encode_to_vec();
    let base = ReservationBook::from_genesis(&genesis).unwrap();
    let mut book = base.clone();
    f.job.reservation_genesis = book.genesis_id().to_vec();
    let mut funding = f.reservation.funding.clone().unwrap();
    funding.reservation_genesis = f.job.reservation_genesis.clone();
    funding.job = f.job.commitment().unwrap().to_vec();
    funding.intent = scoped_intent(&funding).unwrap();
    for role in &mut funding.lines {
        let l = role.terms.as_mut().unwrap();
        l.work_id = scoped_work_id(&funding.intent, role.role, &l.payee).unwrap();
        l.job_commitment = funding.job.clone();
    }
    let funded = Operation {
        action: Some(operation::Action::Fund(
            SignedFunding {
                funding: Some(funding.clone()),
                signature: f.payer.sign(&rf::signing_bytes(&funding)).to_vec(),
            }
            .encode_to_vec(),
        )),
    }
    .encode_to_vec();
    assert!(block(&mut book, vec![funded.clone()])[0].is_ok());
    assert_eq!(book.account(&f.job.payer).unwrap().available, 24);
    let start = control(&book, &funding, &f.provider, 1, vec![]);
    assert!(block(&mut book, vec![start.clone()])[0].is_ok());
    f.reservation = book.reservations().next().unwrap().1.clone();
    let receipt = f.complete().acknowledge(&f.payer).unwrap();
    let result = verify_transfer_receipt(&receipt, &f.job, &f.assignment, &f.reservation).unwrap();
    let result_tx = control(&book, &funding, &f.provider, 3, result.to_vec());
    assert!(block(&mut book, vec![result_tx])[0].is_ok());
    let starts = f
        .reviewers
        .iter()
        .take(3)
        .map(|key| control(&book, &funding, key, 1, vec![]))
        .collect();
    assert!(block(&mut book, starts).iter().all(Result::is_ok));
    let decision = Decision {
        version: 1,
        phase: 1,
        genesis: book.genesis_id().to_vec(),
        intent: funding.intent.clone(),
        assignment: funding.assignment.clone(),
        assignment_epoch: f.assignment.epoch,
        job: funding.job.clone(),
        suite: f.assignment.suite.clone(),
        provider_work_id: funding.lines[0].terms.as_ref().unwrap().work_id.clone(),
        provider_start_nonce: vec![6; 32],
        provider_result: result.to_vec(),
        expected_result: result.to_vec(),
        accepted: true,
        provider_units: f.job.units().unwrap(),
        challenge: vec![],
    };
    let votes = f
        .reviewers
        .iter()
        .take(3)
        .map(|key| {
            // Each assigned reviewer independently rechecks the exact recipient evidence.
            assert_eq!(
                verify_transfer_receipt(
                    &receipt,
                    &f.job,
                    &f.assignment,
                    book.reservations().next().unwrap().1
                )
                .unwrap(),
                result
            );
            let line = funding
                .lines
                .iter()
                .filter_map(|l| l.terms.as_ref())
                .find(|l| l.payee == key.public_key())
                .unwrap();
            DecisionVote {
                key: key.public_key().to_vec(),
                work_id: line.work_id.clone(),
                start_nonce: vec![6; 32],
                signature: key
                    .sign(&rf::decision_vote_signing_bytes(
                        &decision,
                        &line.work_id,
                        &[6; 32],
                    ))
                    .to_vec(),
            }
        })
        .collect();
    let cert = Operation {
        action: Some(operation::Action::Review(DecisionCertificate {
            decision: Some(decision),
            votes,
        })),
    }
    .encode_to_vec();
    assert!(block(&mut book, vec![cert.clone()])[0].is_ok());
    while book.reservations().next().unwrap().1.remaining > 0 {
        block(&mut book, vec![]);
    }
    assert_eq!(book.account(&f.job.provider).unwrap().available, 68);
    assert_eq!(book.account(&f.job.payer).unwrap().available, 29);
    assert_eq!(book.accounts().map(|a| a.available).sum::<u64>(), 100);
    book.check_conservation().unwrap();
    let checkpoint = book.local_checkpoint();
    book = base
        .restore_local_checkpoint(&checkpoint, &book.state_root())
        .unwrap();
    let accounts: Vec<_> = book.accounts().cloned().collect();
    assert!(block(&mut book, vec![funded, start, cert])
        .iter()
        .all(Result::is_err));
    assert_eq!(accounts, book.accounts().cloned().collect::<Vec<_>>());
    book.check_conservation().unwrap();
    assert!(f
        .job
        .validate_funding(&f.assignment, book.reservations().next().unwrap().1)
        .is_ok());
    assert!(Delivery::new(
        f.job,
        &f.assignment,
        book.reservations().next().unwrap().1,
        &f.manifest,
        book.height()
    )
    .is_err());
}
