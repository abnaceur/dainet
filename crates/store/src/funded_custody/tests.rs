use super::*;
use crate::{funded_transfer::tests::Fixture, manifest, Store};
use dainet_settlement::{
    custody_work::{Answer, SignedAnswer},
    reference_funding::{scoped_intent, RoleStart},
};
use prost::Message;

struct LeaseFixture {
    base: Fixture,
    job: CustodyJob,
}
impl LeaseFixture {
    fn new() -> Self {
        let mut base = Fixture::new();
        base.assignment.runtime = wire::custody_runtime().to_vec();
        base.assignment.suite = wire::custody_suite().to_vec();
        let job = CustodyJob {
            version: 1,
            genesis: base.job.genesis.clone(),
            reservation_genesis: base.job.reservation_genesis.clone(),
            assignment: base.assignment.id().unwrap(),
            model: base.job.model.clone(),
            payer: base.job.payer.clone(),
            provider: base.job.provider.clone(),
            request_nonce: base.job.request_nonce.clone(),
            chunks: base.job.chunks.clone(),
            lease_seconds: 30,
            response_seconds: 15,
        };
        let funding = base.reservation.funding.as_mut().unwrap();
        funding.assignment = job.assignment.clone();
        funding.job = job.commitment().unwrap().to_vec();
        funding.intent = scoped_intent(funding).unwrap();
        for role in &mut funding.lines {
            let line = role.terms.as_mut().unwrap();
            line.work_id = scoped_work_id(&funding.intent, role.role, &line.payee).unwrap();
            line.job_commitment = funding.job.clone();
            if role.role == 1 {
                line.maximum_units = job.units().unwrap();
                line.price_denominator = 30 * 1024;
            }
        }
        base.reservation.starts = vec![
            RoleStart {
                work_id: scoped_work_id(&funding.intent, 1, &job.provider).unwrap(),
                nonce: vec![6; 32],
                height: 11,
            },
            RoleStart {
                work_id: scoped_work_id(&funding.intent, 2, &base.reviewers[0].public_key())
                    .unwrap(),
                nonce: vec![7; 32],
                height: 12,
            },
        ];
        base.reservation.result =
            CustodyOffer::for_started_job(&job, &base.assignment, &base.reservation)
                .unwrap()
                .commitment()
                .unwrap()
                .to_vec();
        Self { base, job }
    }
    fn observer(&self, now: u64) -> Observer {
        Observer::new(
            self.job.clone(),
            &self.base.assignment,
            &self.base.reservation,
            &self.base.manifest,
            self.base.reviewers[0].public_key(),
            12,
            now,
        )
        .unwrap()
    }
    fn answer(&self, challenge: &SignedChallenge) -> SignedAnswer {
        let chunk = challenge.selected_chunk(&self.job).unwrap();
        let answer = Answer {
            version: 1,
            challenge: challenge.commitment().to_vec(),
            chunk: chunk.digest.clone(),
            bytes: chunk.bytes,
        };
        SignedAnswer {
            signature: self
                .base
                .provider
                .sign(&wire::answer_signing_bytes(&answer))
                .to_vec(),
            answer: Some(answer),
        }
    }
    fn bytes(&self, challenge: &SignedChallenge) -> &[u8] {
        let chunk = challenge.selected_chunk(&self.job).unwrap();
        let index = self.job.chunks.iter().position(|c| c == chunk).unwrap();
        &self.base.bytes[index]
    }
}
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[test]
fn custody_stream_rejects_corruption_incomplete_data_and_clock_shortcuts() {
    let f = LeaseFixture::new();
    let at = now();
    let mut observer = f.observer(at);
    assert!(observer.begin_round(&f.base.reviewers[0], at - 1).is_err());
    assert!(observer
        .begin_round(&f.base.reviewers[0], at + 1000)
        .is_err());
    let challenge = observer.begin_round(&f.base.reviewers[0], at).unwrap();
    let answer = f.answer(&challenge);
    observer.accept_answer(&answer.encode_to_vec(), at).unwrap();
    assert!(observer.finish_round(&f.base.reviewers[0], at).is_err());
    let mut corrupt = f.bytes(&challenge).to_vec();
    corrupt[0] ^= 1;
    assert!(observer.push(0, &corrupt, at).is_err());
    assert!(observer.push(0, f.bytes(&challenge), at).is_err());
    assert!(observer.finish_round(&f.base.reviewers[0], at).is_err());
    let mut observer = f.observer(at);
    let challenge = observer.begin_round(&f.base.reviewers[0], at).unwrap();
    observer
        .accept_answer(&f.answer(&challenge).encode_to_vec(), at)
        .unwrap();
    observer.push(0, f.bytes(&challenge), at).unwrap();
    observer.finish_round(&f.base.reviewers[0], at).unwrap();
    // Advancing the caller's wall timestamp cannot bypass actual elapsed time.
    assert!(observer.begin_round(&f.base.reviewers[0], at + 15).is_err());
    assert!(observer.finish(at + 30).is_err());
    let mut observer = f.observer(at);
    let challenge = observer.begin_round(&f.base.reviewers[0], at).unwrap();
    let mut answer = f.answer(&challenge);
    answer.signature[0] ^= 1;
    assert!(observer.accept_answer(&answer.encode_to_vec(), at).is_err());
    assert!(observer
        .accept_answer(&f.answer(&challenge).encode_to_vec(), at)
        .is_err());
}

#[test]
fn actual_stored_bytes_are_observed_in_three_rounds_over_thirty_seconds() {
    let f = LeaseFixture::new();
    let at = now();
    let path = std::env::temp_dir().join(format!(
        "dainet-custody-observation-{}",
        hex::encode(rand::random::<[u8; 16]>())
    ));
    let mut store = Store::open(&path, 1024 * 1024).unwrap();
    store
        .add_manifest(&f.base.manifest.clone().sign(&f.base.provider).unwrap())
        .unwrap();
    for (chunk, bytes) in f.job.chunks.iter().zip(&f.base.bytes) {
        for (index, frame) in bytes.chunks(crate::RANGE).enumerate() {
            store
                .append(
                    &format!("blake3:{}", hex::encode(&chunk.digest)),
                    (index * crate::RANGE) as u64,
                    frame,
                )
                .unwrap();
        }
    }
    let lease = manifest::hash("local-custody-test-lease", b"lease");
    let leased = f
        .job
        .chunks
        .iter()
        .map(|c| (format!("blake3:{}", hex::encode(&c.digest)), c.bytes))
        .collect::<Vec<_>>();
    store
        .lease_chunks(&f.base.manifest.id().unwrap(), &lease, &leased, at + 90, at)
        .unwrap();
    assert!(store.gc(at).unwrap().is_empty());
    let mut observer = f.observer(at);
    let start = Instant::now();
    for index in 0..3 {
        let due = Duration::from_millis(index * 15020);
        if let Some(wait) = due.checked_sub(start.elapsed()) {
            std::thread::sleep(wait);
        }
        let challenge = observer.begin_round(&f.base.reviewers[0], now()).unwrap();
        let chunk = challenge.selected_chunk(&f.job).unwrap();
        let hash = format!("blake3:{}", hex::encode(&chunk.digest));
        observer
            .accept_answer(&f.answer(&challenge).encode_to_vec(), now())
            .unwrap();
        let mut offset = 0;
        while offset < chunk.bytes {
            let frame = store.range(&hash, offset).unwrap();
            observer.push(offset, &frame, now()).unwrap();
            offset += frame.len() as u64;
        }
        observer.finish_round(&f.base.reviewers[0], now()).unwrap();
    }
    let observation = observer.finish(now()).unwrap();
    observation
        .verify_funding(&f.job, &f.base.assignment, &f.base.reservation)
        .unwrap();
    assert!(start.elapsed() >= Duration::from_secs(30));
    store.release_chunk_lease(&lease).unwrap();
    assert_eq!(store.gc(now()).unwrap().len(), 3);
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
    println!("CUSTODY_ACTUAL_BYTES_THREE_ROUNDS_30_SECONDS_PASS; library storage/timing only, no finalized admission or public payment");
}
