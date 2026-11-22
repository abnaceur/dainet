//! Actual application transitions with synthetic signed consensus headers and
//! a declaration-only model fixture. No artifact execution or ML result claim.
use super::*;
use crate::runtime_registry::{RegistryPin, RegistryTrust};
use dainet_protocol::{
    runtime::{FundedExecution, Request},
    validation::BrokerRequest,
};
use dainet_settlement::validation_work::*;
use dainet_store::manifest::{hash, merkle, Artifact, Chunk, Manifest};

pub(super) fn model(proposer: &Identity) -> Manifest {
    let mut model = Manifest {
        version: 1,
        name: "declaration-only authorization fixture".into(),
        model_version: "1".into(),
        source: "synthetic test declaration".into(),
        author: "test".into(),
        license: "Apache-2.0".into(),
        architecture: "llama".into(),
        task: "text-generation".into(),
        quantization: "bfloat16".into(),
        runtime: "smollm2-135m-instruct-v1".into(),
        runtime_version: "1".into(),
        strategies: vec!["whole".into()],
        minimum_ram: 2 * 1024 * 1024 * 1024,
        tested_compatibility: "not executed".into(),
        validation_suite: "smollm2-pinned-greedy-v1".into(),
        chunk_size: 4 * 1024 * 1024,
        total_size: 271165969,
        proposer: proposer.public_key().to_vec(),
        weight_format: "safetensors".into(),
        ..Default::default()
    };
    for (name, size) in [
        ("config.json", 861),
        ("model.safetensors", 269060552),
        ("tokenizer.json", 2104556),
    ] {
        let mut remaining = size;
        let mut chunks = vec![];
        while remaining > 0 {
            let bytes = remaining.min(model.chunk_size);
            chunks.push(Chunk {
                hash: hash(
                    "dainet/test-declared-chunk/v1",
                    format!("{name}:{remaining}").as_bytes(),
                ),
                size: bytes,
            });
            remaining -= bytes;
        }
        model.artifacts.push(Artifact {
            path: name.into(),
            hash: hash("dainet/test-declared-artifact/v1", name.as_bytes()),
            size,
            chunks,
        });
    }
    model.merkle_root = merkle(&model.chunks()).unwrap();
    model.validate().unwrap();
    model
}

#[test]
fn funded_validation_requires_original_signed_proposal_and_consumes_once() {
    let provider = Identity::generate();
    let (mut app, execution, _, validation) =
        funded_application_case(&provider.public_key(), 8, true);
    let (job, proposal, model) = validation.unwrap();
    let funding = app
        .reservations()
        .reservations()
        .next()
        .unwrap()
        .1
        .funding
        .clone()
        .unwrap();
    let original = app
        .reservations()
        .assignment_for(&funding.assignment)
        .unwrap()
        .clone();
    let line = funding
        .lines
        .iter()
        .find(|l| l.role == 1)
        .unwrap()
        .terms
        .as_ref()
        .unwrap();
    let control = Control {
        genesis: funding.reservation_genesis.clone(),
        issuer: provider.public_key().to_vec(),
        sequence: app
            .reservations()
            .account(&provider.public_key())
            .unwrap()
            .sequence
            + 1,
        intent: funding.intent.clone(),
        action: 1,
        work_id: line.work_id.clone(),
        nonce: vec![55; 32],
        result: vec![],
    };
    append(
        &mut app,
        vec![Transaction {
            kind: 2,
            payload: Operation {
                action: Some(operation::Action::Control(SignedControl {
                    signature: provider.sign(&control_signing_bytes(&control)).to_vec(),
                    command: Some(control),
                })),
            }
            .encode_to_vec(),
        }
        .encode_to_vec()],
    );
    let (time, _) = now().unwrap();
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|k| Validator::new(k).voting_power(1))
        .collect();
    let header = Header::new(&validators)
        .chain_id(&format!("dainet-{}", hex::encode(&app.genesis_id()[..20])))
        .height(app.height() + 1)
        .time(time)
        .app_hash(app.state_root().try_into().unwrap());
    let block = LightBlock::new_default_with_header(header)
        .generate()
        .unwrap();
    let block = dainet_finality_verifier::ConsensusLightBlock::new(
        block.signed_header,
        block.validators,
        block.next_validators,
        block.provider,
    );
    let pin = || RegistryPin {
        rules: 8,
        fingerprint: "42".repeat(32),
        checkpoint: Checkpoint {
            chain_id: block.signed_header.header.chain_id.clone(),
            height: block.height().value(),
            block_hash: block.signed_header.header.hash(),
        },
        genesis: app.genesis_id().try_into().unwrap(),
        policy: original.policy.as_slice().try_into().unwrap(),
        network: "funded-broker-test".into(),
        trust_seconds: 3600,
        maximum_age: 30,
    };
    let envelope = BrokerRequest {
        version: 1,
        job: Some(job.clone()),
        proposal,
        funding: Some(FundedExecution {
            work_policy: original.policy.clone(),
            profile_fingerprint: pin().fingerprint,
            checkpoint: serde_json::to_vec(&block).unwrap(),
            payer: execution.payer.clone(),
            intent: execution.intent.clone(),
            executor: provider.public_key().to_vec(),
            work_id: line.work_id.clone(),
            start_nonce: vec![55; 32],
            role: 1,
            runtime: original.runtime.clone(),
            suite: original.suite.clone(),
            account_proof: app.inclusion_proof(1, &execution.payer).unwrap(),
            reservation_proof: app.inclusion_proof(2, &execution.intent).unwrap(),
            assignment_proof: app.funded_assignment_proof(&execution.intent).unwrap(),
            policy_proof: app.inclusion_proof(3, &original.policy).unwrap(),
            registry_proof: app.funded_registry_proof(&execution.intent).unwrap(),
            model_certificate: vec![],
        }),
    };
    let request = Request {
        version: 1,
        purpose: dainet_protocol::validation::BROKER_PURPOSE,
        job_id: "24".repeat(16),
        model_root: model.id().unwrap(),
        prompt: PROMPT.into(),
        max_tokens: MAX_TOKENS,
        mode: "local".into(),
        device: "cpu".into(),
        certificate: envelope.encode_to_vec(),
        ..Default::default()
    };
    let path = directory();
    validation_result_signing(&path, &pin(), &app, &block, &envelope, &provider, time);
    // Caller supplies selectors only. Actual proofs must be obtained through
    // the daemon's independent synchronization, never copied from this hint.
    let mut hint = envelope.clone();
    let full = hint.funding.as_ref().unwrap();
    hint.funding = Some(FundedExecution {
        profile_fingerprint: full.profile_fingerprint.clone(),
        work_policy: full.work_policy.clone(),
        payer: full.payer.clone(),
        intent: full.intent.clone(),
        executor: full.executor.clone(),
        work_id: full.work_id.clone(),
        start_nonce: full.start_nonce.clone(),
        role: full.role,
        runtime: full.runtime.clone(),
        suite: full.suite.clone(),
        ..Default::default()
    });
    let mut local = request.clone();
    local.certificate = hint.encode_to_vec();
    assert!(funded_hint(&local, &pin().fingerprint, provider.public_key()).is_ok());
    assert!(funded_hint(
        &local,
        &pin().fingerprint,
        Identity::generate().public_key()
    )
    .is_err());
    assert!(funded_hint(&request, &pin().fingerprint, provider.public_key()).is_err());
    hint.funding.as_mut().unwrap().model_certificate = vec![1];
    local.certificate = hint.encode_to_vec();
    assert!(funded_hint(&local, &pin().fingerprint, provider.public_key()).is_err());
    let trust = RegistryTrust::new(&path, pin()).unwrap();
    let parsed = trust.funded_request(&request).unwrap();
    let policy = trust.funded_authority(&parsed, time).unwrap();
    assert!(!policy.allow_validation); // Owner opt-in is a separate broker check.
    assert!(dainet_registry::admitted_certificate(&policy, &model, &[], 1).is_err());
    parsed
        .validate_model(&policy, &model, time.unix_timestamp() as u64)
        .unwrap();
    let mut wrong = model.clone();
    wrong.validation_suite = "local-owner-smollm2-v1".into();
    assert!(parsed
        .validate_model(&policy, &wrong, time.unix_timestamp() as u64)
        .is_err());
    let mut wrong_policy = policy.clone();
    wrong_policy.proposers = vec![Identity::generate().node_id()];
    assert!(parsed
        .validate_model(&wrong_policy, &model, time.unix_timestamp() as u64)
        .is_err());
    for field in 0..6 {
        let mut changed = envelope.clone();
        match field {
            0 => changed.funding.as_mut().unwrap().start_nonce[0] ^= 1,
            1 => changed.job.as_mut().unwrap().request_nonce[0] ^= 1,
            2 => changed.funding.as_mut().unwrap().work_policy[0] ^= 1,
            3 => {
                *changed.proposal.last_mut().unwrap() ^= 1;
                changed.job.as_mut().unwrap().proposal =
                    dainet_protocol::validation::proposal_commitment(&changed.proposal)
                        .unwrap()
                        .to_vec();
            }
            4 => changed.job.as_mut().unwrap().reservation_genesis[0] ^= 1,
            _ => changed.funding.as_mut().unwrap().registry_proof[0] ^= 1,
        }
        let mut bad = request.clone();
        bad.certificate = changed.encode_to_vec();
        let parsed = trust.funded_request(&bad).unwrap();
        assert!(trust.funded_authority(&parsed, time).is_err());
        assert!(trust.admit_funded(&parsed, time).is_err());
    }
    // Proof/journal authorization only; no isolated worker is launched here.
    trust.admit_funded(&parsed, time).unwrap();
    drop(trust);
    let trust = RegistryTrust::new(&path, pin()).unwrap();
    assert!(trust
        .admit_funded(&trust.funded_request(&request).unwrap(), time)
        .is_err());
    let mut new_pin = pin();
    new_pin.fingerprint = "43".repeat(32);
    let replacement = RegistryTrust::new(&path, new_pin).unwrap();
    let mut changed = envelope;
    changed.funding.as_mut().unwrap().profile_fingerprint = "43".repeat(32);
    let mut repinned = request;
    repinned.certificate = changed.encode_to_vec();
    let parsed = replacement.funded_request(&repinned).unwrap();
    assert!(replacement.funded_authority(&parsed, time).is_ok());
    assert!(replacement.admit_funded(&parsed, time).is_err());
    let original = trust.funded_request(&repinned).err();
    assert!(original.is_some()); // Repinned bytes cannot use the old profile.
    assert!(replacement
        .funded_authority(&parsed, (time + Duration::from_secs(31)).unwrap())
        .is_err());
    fs::remove_dir_all(path).unwrap();
}

// The digest below is an explicit synthetic result claim. This verifies signing,
// authorization, durable conflict prevention and application acceptance, not ML.
fn validation_result_signing(
    path: &std::path::Path,
    pin: &RegistryPin,
    app: &reference::Application,
    block: &dainet_finality_verifier::ConsensusLightBlock,
    envelope: &BrokerRequest,
    provider: &Identity,
    at: tendermint::Time,
) {
    use dainet_finality_verifier::{
        journal::GovernedResultProofs,
        reference_runtime::{FundedRuntimeProofs, FundedRuntimeScope},
    };
    let job = envelope.job.as_ref().unwrap();
    let evidence = envelope.funding.as_ref().unwrap();
    let bytes = serde_json::to_vec(block).unwrap();
    let db = path.join("validation-result.sqlite");
    let open = || {
        DurableVerifier::open(
            &db,
            &pin.checkpoint,
            &bytes,
            TrustPolicy {
                trusting_period: Duration::from_secs(3600),
                clock_drift: Duration::from_secs(2),
            },
            at,
        )
        .unwrap()
    };
    let query = ReferenceQuery {
        application_genesis: pin.genesis,
        payer: evidence.payer.as_slice().try_into().unwrap(),
        intent: evidence.intent.as_slice().try_into().unwrap(),
        policy: pin.policy,
        maximum_header_age_seconds: 30,
    };
    let provider_proof = app.inclusion_proof(1, &provider.public_key()).unwrap();
    let proofs = || ReferenceProofs {
        account: &evidence.account_proof,
        reservation: &evidence.reservation_proof,
        assignment: &evidence.assignment_proof,
        policy: &evidence.policy_proof,
    };
    let result_proofs = || GovernedResultProofs {
        reference: proofs(),
        provider_account: &provider_proof,
    };
    let scope = FundedRuntimeScope {
        executor: provider.public_key(),
        work_id: evidence.work_id.as_slice().try_into().unwrap(),
        start_nonce: [55; 32],
        role: 1,
        job: job.commitment().unwrap(),
        model: job.model.as_slice().try_into().unwrap(),
        runtime: validation_runtime(&job.adapter).unwrap(),
        suite: validation_suite(),
    };
    let mut verifier = open();
    assert!(verifier
        .sign_governed_validation_result(
            job,
            [81; 32],
            [55; 32],
            provider,
            &query,
            result_proofs(),
            at
        )
        .is_err());
    verifier
        .admit_funded_runtime_for_rules(
            8,
            &query,
            &pin.network,
            &scope,
            FundedRuntimeProofs {
                reference: proofs(),
                registry: &evidence.registry_proof,
            },
            at,
        )
        .unwrap();
    assert!(verifier
        .admit_funded_runtime_for_rules(
            8,
            &query,
            &pin.network,
            &scope,
            FundedRuntimeProofs {
                reference: proofs(),
                registry: &evidence.registry_proof
            },
            at
        )
        .is_err());
    assert!(verifier
        .sign_governed_validation_result(
            job,
            [81; 32],
            [54; 32],
            provider,
            &query,
            result_proofs(),
            at
        )
        .is_err());
    assert!(verifier
        .sign_governed_validation_result(
            job,
            [0; 32],
            [55; 32],
            provider,
            &query,
            result_proofs(),
            at
        )
        .is_err());
    assert!(verifier
        .sign_governed_validation_result(
            job,
            [81; 32],
            [55; 32],
            &Identity::generate(),
            &query,
            result_proofs(),
            at
        )
        .is_err());
    let mut changed = job.clone();
    changed.request_nonce[0] ^= 1;
    assert!(verifier
        .sign_governed_validation_result(
            &changed,
            [81; 32],
            [55; 32],
            provider,
            &query,
            result_proofs(),
            at
        )
        .is_err());
    let signed = verifier
        .sign_governed_validation_result(
            job,
            [81; 32],
            [55; 32],
            provider,
            &query,
            result_proofs(),
            at,
        )
        .unwrap()
        .bytes()
        .to_vec();
    drop(verifier);
    let mut verifier = open();
    assert_eq!(
        verifier
            .sign_governed_validation_result(
                job,
                [81; 32],
                [55; 32],
                provider,
                &query,
                result_proofs(),
                at
            )
            .unwrap()
            .bytes(),
        signed
    );
    assert!(verifier
        .sign_governed_validation_result(
            job,
            [82; 32],
            [55; 32],
            provider,
            &query,
            result_proofs(),
            at
        )
        .is_err());
    let mut advanced = app.clone();
    append(&mut advanced, vec![signed]);
    let reservation = advanced.reservations().reservations().next().unwrap().1;
    assert_eq!(reservation.result, vec![81; 32]);
    assert!(reservation.remaining > 0); // A signed provider claim does not settle or pay.
}
