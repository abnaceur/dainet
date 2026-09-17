//! Generated, cryptographically signed unit fixtures. These are not public
//! network evidence or a substitute for tests against actual engine commits.
use dainet_finality_verifier::{
    decode_light_block_json, Checkpoint, ConsensusLightBlock, FinalityVerifier, TrustPolicy,
    MAX_LIGHT_BLOCK_BYTES,
};
use std::time::Duration;
use tendermint::{block::CommitSig, Hash, Time};
use tendermint_testgen::{Generator, Header, LightBlock, Validator};

fn time(second: i64) -> Time {
    Time::from_unix_timestamp(second, 0).unwrap()
}

fn validators() -> Vec<Validator> {
    ["a", "b", "c", "d"]
        .iter()
        .map(|id| Validator::new(id).voting_power(1))
        .collect()
}

fn first() -> Header {
    Header::new(&validators())
        .chain_id("dainet-finality-unit")
        .height(1)
        .time(time(1000))
        .app_hash(vec![1; 32].try_into().unwrap())
}

fn block(header: Header) -> ConsensusLightBlock {
    let next = header
        .next_validators
        .clone()
        .unwrap_or_else(|| header.validators.clone().unwrap());
    let generated = LightBlock::new_default_with_header(header)
        .next_validators(&next)
        .generate()
        .unwrap();
    ConsensusLightBlock::new(
        generated.signed_header,
        generated.validators,
        generated.next_validators,
        generated.provider,
    )
}

fn policy() -> TrustPolicy {
    TrustPolicy {
        trusting_period: Duration::from_secs(100),
        clock_drift: Duration::from_secs(2),
    }
}

fn checkpoint(block: &ConsensusLightBlock) -> Checkpoint {
    Checkpoint {
        chain_id: block.signed_header.header.chain_id.clone(),
        height: block.height().value(),
        block_hash: block.signed_header.header.hash(),
    }
}

fn verifier() -> FinalityVerifier {
    let block = block(first());
    FinalityVerifier::from_checkpoint(&checkpoint(&block), block, policy(), time(1000)).unwrap()
}

#[test]
fn authenticates_state_only_at_following_header_and_advances_committee() {
    let mut verifier = verifier();
    let mut next_validators = validators();
    next_validators[3] = Validator::new("replacement").voting_power(1);
    // A validator update emitted during FinalizeBlock(1) affects consensus(3):
    // header2 still has the old current committee, but commits the new next set.
    let second = first()
        .next()
        .next_validators(&next_validators)
        .app_hash(vec![2; 32].try_into().unwrap());
    let state = verifier.advance(block(second.clone()), time(1001)).unwrap();
    assert_eq!(state.state_height, 1);
    assert_eq!(state.proof_header_height, 2);
    assert_eq!(state.root, [2; 32]);
    assert!(verifier.verify_state_root(2, &[2; 32]).is_err());
    assert!(verifier.verify_state_root(1, &[3; 32]).is_err());
    verifier.verify_state_root(1, &[2; 32]).unwrap();
    verifier.advance(block(second.next()), time(1002)).unwrap();
    assert_eq!(verifier.checkpoint().height, 3);
}

#[test]
fn duplicate_missing_and_corrupt_votes_do_not_form_a_quorum() {
    let valid = block(first().next());
    let mut duplicate = valid.clone();
    duplicate.signed_header.commit.signatures =
        vec![duplicate.signed_header.commit.signatures[0].clone(); 4];
    let mut insufficient = valid.clone();
    insufficient.signed_header.commit.signatures[0] = CommitSig::BlockIdFlagAbsent;
    insufficient.signed_header.commit.signatures[1] = CommitSig::BlockIdFlagAbsent;
    let mut corrupt = valid;
    for sig in &mut corrupt.signed_header.commit.signatures {
        if let CommitSig::BlockIdFlagCommit { signature, .. } = sig {
            *signature = Some(vec![7; 64].try_into().unwrap());
        }
    }
    for candidate in [duplicate, insufficient, corrupt] {
        let mut verifier = verifier();
        assert!(verifier.advance(candidate, time(1001)).is_err());
        assert_eq!(verifier.checkpoint().height, 1);
    }
}

#[test]
fn exactly_two_thirds_is_insufficient() {
    let validators = ["a", "b", "c", "d", "e", "f"]
        .iter()
        .map(|id| Validator::new(id).voting_power(1))
        .collect::<Vec<_>>();
    let first = first().validators(&validators);
    let initial = block(first.clone());
    let mut verifier =
        FinalityVerifier::from_checkpoint(&checkpoint(&initial), initial, policy(), time(1000))
            .unwrap();
    let mut two_thirds = block(first.next());
    two_thirds.signed_header.commit.signatures[0] = CommitSig::BlockIdFlagAbsent;
    two_thirds.signed_header.commit.signatures[1] = CommitSig::BlockIdFlagAbsent;
    assert!(verifier.advance(two_thirds, time(1001)).is_err());
    let mut quorum = block(first.next());
    quorum.signed_header.commit.signatures[0] = CommitSig::BlockIdFlagAbsent;
    verifier.advance(quorum, time(1001)).unwrap();
}

#[test]
fn tampered_root_foreign_chain_skipped_replayed_and_broken_links_reject_atomically() {
    let second = first().next();
    let mut tampered = block(second.clone());
    tampered.signed_header.header.app_hash = vec![99; 32].try_into().unwrap();
    let foreign = block(second.clone().chain_id("other-network"));
    let broken = block(second.clone().last_block_id_hash(Hash::Sha256([9; 32])));
    for candidate in [
        tampered,
        foreign,
        broken,
        block(second.next()),
        block(first()),
    ] {
        let mut verifier = verifier();
        assert!(verifier.advance(candidate, time(1002)).is_err());
        assert_eq!(verifier.checkpoint().height, 1);
        verifier.advance(block(second.clone()), time(1002)).unwrap();
    }
}

#[test]
fn validator_substitution_address_forgery_and_power_changes_reject() {
    let valid = block(first().next());
    let mut wrong_address = valid.clone();
    wrong_address.validators.validators[0].address = wrong_address.validators.validators[1].address;
    let mut wrong_power = valid.clone();
    wrong_power.validators.validators[0].power = 3u32.into();
    let mut wrong_next = valid.clone();
    wrong_next.next_validators.validators.pop();
    let mut wrong_total = valid;
    wrong_total.validators.total_voting_power = 99u32.into();
    for candidate in [wrong_address, wrong_power, wrong_next, wrong_total] {
        assert!(verifier().advance(candidate, time(1001)).is_err());
    }
    let foreign = ["w", "x", "y", "z"]
        .iter()
        .map(|id| Validator::new(id).voting_power(1))
        .collect::<Vec<_>>();
    assert!(verifier()
        .advance(block(first().next().validators(&foreign)), time(1001))
        .is_err());
    let mut weak = block(first().next());
    let pub_key = tendermint::PublicKey::from_raw_ed25519(&[0; 32]).unwrap();
    weak.validators.validators[0].pub_key = pub_key;
    weak.validators.validators[0].address = tendermint::account::Id::from(pub_key);
    assert!(verifier().advance(weak, time(1001)).is_err());
}

#[test]
fn no_implicit_trust_from_provider_and_no_expired_or_future_checkpoint() {
    let candidate = block(first());
    let mut wrong = checkpoint(&candidate);
    wrong.block_hash = Hash::Sha256([4; 32]);
    assert!(
        FinalityVerifier::from_checkpoint(&wrong, candidate.clone(), policy(), time(1000)).is_err()
    );
    for now in [time(900), time(1100), time(1200)] {
        assert!(FinalityVerifier::from_checkpoint(
            &checkpoint(&candidate),
            candidate.clone(),
            policy(),
            now
        )
        .is_err());
    }
    assert!(FinalityVerifier::from_checkpoint(
        &checkpoint(&candidate),
        candidate,
        TrustPolicy {
            trusting_period: Duration::ZERO,
            clock_drift: Duration::ZERO,
        },
        time(1000)
    )
    .is_err());
}

#[test]
fn stale_trust_future_headers_and_clock_rollback_fail_closed() {
    assert!(verifier()
        .advance(block(first().next()), time(1100))
        .is_err());
    assert!(verifier()
        .advance(block(first().next().time(time(1010))), time(1001))
        .is_err());
    let mut verifier = verifier();
    verifier.advance(block(first().next()), time(1005)).unwrap();
    assert!(verifier
        .advance(block(first().next().next()), time(1004))
        .is_err());
    assert_eq!(verifier.checkpoint().height, 2);
}

#[test]
fn decoding_is_bounded_and_commit_height_and_shape_are_checked() {
    let valid = block(first());
    let encoded = serde_json::to_vec(&valid).unwrap();
    assert_eq!(decode_light_block_json(&encoded).unwrap(), valid);
    assert!(decode_light_block_json(&vec![b' '; MAX_LIGHT_BLOCK_BYTES + 1]).is_err());
    assert!(decode_light_block_json(b"{}").is_err());
    let mut wrong = valid.clone();
    wrong.signed_header.commit.height = 2u32.into();
    assert!(
        FinalityVerifier::from_checkpoint(&checkpoint(&wrong), wrong, policy(), time(1000))
            .is_err()
    );
    let mut wrong = valid;
    wrong.signed_header.header.app_hash = vec![1; 31].try_into().unwrap();
    assert!(
        FinalityVerifier::from_checkpoint(&checkpoint(&wrong), wrong, policy(), time(1000))
            .is_err()
    );
}

fn private_directory(label: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::temp_dir().join(format!("dainet-trust-{label}-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    path
}
#[test]
fn durable_restart_stale_writer_expiry_and_pin_substitution_fail_closed() {
    use dainet_finality_verifier::journal::DurableVerifier;
    let directory = private_directory("restart");
    let path = directory.join("trust.sqlite");
    let initial = block(first());
    let pin = checkpoint(&initial);
    let bytes = serde_json::to_vec(&initial).unwrap();
    let mut a = DurableVerifier::open(&path, &pin, &bytes, policy(), time(1000)).unwrap();
    let mut stale = DurableVerifier::open(&path, &pin, &bytes, policy(), time(1000)).unwrap();
    let second = serde_json::to_vec(&block(first().next())).unwrap();
    a.advance_with_witness(&second, &second, time(1001))
        .unwrap();
    assert!(stale
        .advance_with_witness(&second, &second, time(1001))
        .is_err());
    assert!(stale.verify_state_root(0, &[1; 32], time(1001)).is_err());
    drop(stale);
    drop(a);
    let resumed = DurableVerifier::open(&path, &pin, &bytes, policy(), time(1002)).unwrap();
    assert_eq!(resumed.checkpoint().height, 2);
    resumed.verify_state_root(1, &[1; 32], time(1002)).unwrap();
    assert!(resumed.verify_state_root(1, &[1; 32], time(999)).is_err());
    assert!(resumed.verify_state_root(1, &[1; 32], time(1200)).is_err());
    drop(resumed);
    assert!(DurableVerifier::open(&path, &pin, &bytes, policy(), time(1200)).is_err());
    let mut wrong = pin.clone();
    wrong.block_hash = Hash::Sha256([9; 32]);
    assert!(DurableVerifier::open(&path, &wrong, &bytes, policy(), time(1002)).is_err());
    let mut changed = policy();
    changed.trusting_period = Duration::from_secs(1000);
    assert!(DurableVerifier::open(&path, &pin, &bytes, changed, time(1002)).is_err());
    std::fs::remove_dir_all(directory).unwrap();
}
#[test]
fn valid_conflicting_witnesses_latch_across_restart_but_invalid_bytes_do_not() {
    use dainet_finality_verifier::journal::DurableVerifier;
    let directory = private_directory("fork");
    let path = directory.join("trust.sqlite");
    let initial = block(first());
    let pin = checkpoint(&initial);
    let bytes = serde_json::to_vec(&initial).unwrap();
    let mut v = DurableVerifier::open(&path, &pin, &bytes, policy(), time(1000)).unwrap();
    let valid = serde_json::to_vec(&block(first().next())).unwrap();
    assert!(v.advance_with_witness(&valid, b"{}", time(1001)).is_err());
    v.verify_state_root(0, &[1; 32], time(1001)).unwrap();
    // Cryptographically signed contradictory commits model a compromised quorum.
    let fork = serde_json::to_vec(&block(
        first().next().app_hash(vec![9; 32].try_into().unwrap()),
    ))
    .unwrap();
    assert!(v.advance_with_witness(&valid, &fork, time(1001)).is_err());
    assert_eq!(v.checkpoint().height, 1);
    assert!(v.verify_state_root(0, &[1; 32], time(1001)).is_err());
    assert!(v.advance_with_witness(&valid, &valid, time(1001)).is_err());
    drop(v);
    assert!(DurableVerifier::open(&path, &pin, &bytes, policy(), time(1001)).is_err());
    let db = rusqlite::Connection::open(&path).unwrap();
    let count: u64 = db
        .query_row("SELECT COUNT(*) FROM conflict", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
    assert!(db.execute("DELETE FROM conflict", []).is_err());
    drop(db);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn additive_work_schema_preserves_existing_v1_checkpoint_history() {
    use dainet_finality_verifier::journal::DurableVerifier;
    let directory = private_directory("work-migration");
    let path = directory.join("trust.sqlite");
    let initial = block(first());
    let pin = checkpoint(&initial);
    let bytes = serde_json::to_vec(&initial).unwrap();
    let mut v = DurableVerifier::open(&path, &pin, &bytes, policy(), time(1000)).unwrap();
    let second = serde_json::to_vec(&block(first().next())).unwrap();
    v.advance_with_witness(&second, &second, time(1001))
        .unwrap();
    let head = v.checkpoint().block_hash;
    drop(v);
    // Reconstruct the prior v1 schema by removing only the empty added tables.
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("DROP TABLE signed_funding; DROP TABLE signed_results; DROP TABLE signed_starts; DROP TABLE start_preparations; DROP TABLE work_clock; DROP TABLE work_policy; DROP TABLE work_starts; PRAGMA user_version=1;")
        .unwrap();
    drop(db);
    let v = DurableVerifier::open(&path, &pin, &bytes, policy(), time(1002)).unwrap();
    assert_eq!(v.checkpoint().block_hash, head);
    v.verify_state_root(1, &[1; 32], time(1002)).unwrap();
    drop(v);
    let db = rusqlite::Connection::open(&path).unwrap();
    let version: u32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 7);
    drop(db);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn authorization_clock_floor_survives_restart_and_rejects_older_queries() {
    use dainet_finality_verifier::journal::DurableVerifier;
    let directory = private_directory("clock-floor");
    let path = directory.join("trust.sqlite");
    let initial = block(first());
    let pin = checkpoint(&initial);
    let bytes = serde_json::to_vec(&initial).unwrap();
    let mut v = DurableVerifier::open(&path, &pin, &bytes, policy(), time(1000)).unwrap();
    v.begin_work_check(time(1005)).unwrap();
    assert!(v.begin_work_check(time(1002)).is_err());
    assert!(v.verify_state_root(0, &[1; 32], time(1002)).is_err());
    let second = serde_json::to_vec(&block(first().next())).unwrap();
    assert!(v
        .advance_with_witness(&second, &second, time(1002))
        .is_err());
    drop(v);
    assert!(DurableVerifier::open(&path, &pin, &bytes, policy(), time(1002)).is_err());
    let v = DurableVerifier::open(&path, &pin, &bytes, policy(), time(1005)).unwrap();
    v.verify_state_root(0, &[1; 32], time(1005)).unwrap();
    drop(v);
    std::fs::remove_dir_all(directory).unwrap();
}
