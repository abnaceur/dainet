//! Actual application transitions with synthetic signed consensus headers and
//! a declaration-only model fixture. No artifact execution or ML result claim.
use super::*;
use crate::runtime_registry::{RegistryPin, RegistryTrust};
use dainet_protocol::{
    pipeline::BrokerRequest,
    runtime::{FundedExecution, Request},
};
use dainet_store::manifest::{hash, merkle, Artifact, Chunk, Manifest};

pub(super) fn model(proposer: &Identity) -> Manifest {
    let mut model = Manifest {
        version: 1,
        name: "declaration-only authorization fixture".into(),
        model_version: "1".into(),
        source: "synthetic test declaration".into(),
        author: "test".into(),
        license: "Apache-2.0".into(),
        architecture: "gpt2".into(),
        task: "text-generation".into(),
        quantization: "float32".into(),
        runtime: "gpt2-pipeline-v1".into(),
        runtime_version: "1".into(),
        strategies: vec!["whole".into(), "pipeline".into()],
        stage_boundaries: vec![1, 2],
        minimum_ram: 512 * 1024 * 1024,
        tested_compatibility: "not executed".into(),
        validation_suite: "gpt2-reference-v1".into(),
        chunk_size: 4096,
        total_size: 2048,
        proposer: proposer.public_key().to_vec(),
        weight_format: "safetensors".into(),
        ..Default::default()
    };
    for (name, size) in [
        ("config.json", 512),
        ("stage1.safetensors", 512),
        ("stage2.safetensors", 512),
        ("tokenizer.json", 512),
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
fn funded_pipeline_requires_original_model_and_stage_and_consumes_once() {
    let provider = Identity::generate();
    let (mut app, execution, _, _, pipeline) =
        funded_application_extended(&provider.public_key(), 8, false, true);
    let (job, certificate, model) = pipeline.unwrap();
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
    pipeline_start_signing(&app, &provider, &job);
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
            model_certificate: certificate,
        }),
    };
    let request = Request {
        version: 1,
        purpose: dainet_protocol::pipeline::BROKER_PURPOSE,
        job_id: "24".repeat(16),
        model_root: model.id().unwrap(),
        prompt: job.parent.as_ref().unwrap().prompt.clone(),
        max_tokens: 1,
        stage_input: dainet_protocol::runtime::StageInput {
            stage: 1,
            ..Default::default()
        }
        .encode_to_vec(),
        mode: "local".into(),
        device: "cpu".into(),
        certificate: envelope.encode_to_vec(),
        ..Default::default()
    };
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
    let path = directory();
    pipeline_result_signing(&path, &pin(), &app, &block, &envelope, &provider, time);
    let trust = RegistryTrust::new(&path, pin()).unwrap();
    let parsed = trust.funded_request(&request).unwrap();
    let policy = trust.funded_authority(&parsed, time).unwrap();
    parsed
        .validate_model(&policy, &model, time.unix_timestamp() as u64)
        .unwrap();
    for field in 0..5 {
        let mut changed = envelope.clone();
        match field {
            0 => changed.funding.as_mut().unwrap().start_nonce[0] ^= 1,
            1 => changed.job.as_mut().unwrap().parent.as_mut().unwrap().nonce[0] ^= 1,
            2 => changed.funding.as_mut().unwrap().work_policy[0] ^= 1,
            3 => {
                changed
                    .job
                    .as_mut()
                    .unwrap()
                    .parent
                    .as_mut()
                    .unwrap()
                    .reservation_genesis[0] ^= 1
            }
            _ => changed.funding.as_mut().unwrap().registry_proof[0] ^= 1,
        }
        let mut bad = request.clone();
        bad.certificate = changed.encode_to_vec();
        let parsed = trust.funded_request(&bad).unwrap();
        assert!(trust.funded_authority(&parsed, time).is_err());
        assert!(trust.admit_funded(&parsed, time).is_err());
    }
    let mut missing = envelope.clone();
    missing.funding.as_mut().unwrap().model_certificate.clear();
    let mut bad = request.clone();
    bad.certificate = missing.encode_to_vec();
    let parsed_missing = trust.funded_request(&bad).unwrap();
    assert!(parsed_missing
        .validate_model(&policy, &model, time.unix_timestamp() as u64)
        .is_err());
    // This records local proof/journal admission only. No worker was launched.
    trust.admit_funded(&parsed, time).unwrap();
    drop(trust);
    let trust = RegistryTrust::new(&path, pin()).unwrap();
    assert!(trust
        .admit_funded(&trust.funded_request(&request).unwrap(), time)
        .is_err());
    assert!(trust
        .funded_authority(
            &trust.funded_request(&request).unwrap(),
            (time + Duration::from_secs(31)).unwrap()
        )
        .is_err());
    fs::remove_dir_all(path).unwrap();
}

fn pipeline_result_signing(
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
    let db = path.join("pipeline-result.sqlite");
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
        model: job
            .parent
            .as_ref()
            .unwrap()
            .model
            .as_slice()
            .try_into()
            .unwrap(),
        runtime: dainet_settlement::pipeline_work::pipeline_runtime(
            &job.parent.as_ref().unwrap().adapter,
        )
        .unwrap(),
        suite: dainet_settlement::pipeline_work::pipeline_suite(),
    };
    let mut verifier = open();
    assert!(verifier
        .sign_governed_pipeline_result(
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
        .sign_governed_pipeline_result(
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
        .sign_governed_pipeline_result(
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
        .sign_governed_pipeline_result(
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
    changed.parent.as_mut().unwrap().nonce[0] ^= 1;
    assert!(verifier
        .sign_governed_pipeline_result(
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
        .sign_governed_pipeline_result(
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
            .sign_governed_pipeline_result(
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
        .sign_governed_pipeline_result(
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

fn pipeline_start_signing(
    app: &reference::Application,
    provider: &Identity,
    job: &dainet_settlement::pipeline_work::StageJob,
) {
    let parent = job.validate().unwrap();
    let funding = app
        .reservations()
        .reservations()
        .next()
        .unwrap()
        .1
        .funding
        .as_ref()
        .unwrap();
    let assignment = app
        .reservations()
        .assignment_for(&funding.assignment)
        .unwrap();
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
    let pin = Checkpoint {
        chain_id: block.signed_header.header.chain_id.clone(),
        height: block.height().value(),
        block_hash: block.signed_header.header.hash(),
    };
    let path = directory();
    let bytes = serde_json::to_vec(&block).unwrap();
    let open = || {
        DurableVerifier::open(
            &path.join("pipeline-start.sqlite"),
            &pin,
            &bytes,
            TrustPolicy {
                trusting_period: Duration::from_secs(3600),
                clock_drift: Duration::from_secs(2),
            },
            time,
        )
        .unwrap()
    };
    let query = ReferenceQuery {
        application_genesis: app.genesis_id().try_into().unwrap(),
        payer: parent.payer.as_slice().try_into().unwrap(),
        intent: funding.intent.as_slice().try_into().unwrap(),
        policy: assignment.policy.as_slice().try_into().unwrap(),
        maximum_header_age_seconds: 30,
    };
    let account = app.inclusion_proof(1, &parent.payer).unwrap();
    let reservation = app.inclusion_proof(2, &funding.intent).unwrap();
    let assignment_proof = app.funded_assignment_proof(&funding.intent).unwrap();
    let policy = app.inclusion_proof(3, &assignment.policy).unwrap();
    let provider_account = app.inclusion_proof(1, &provider.public_key()).unwrap();
    let proofs = || GovernedRoleStartProofs {
        reference: ReferenceProofs {
            account: &account,
            reservation: &reservation,
            assignment: &assignment_proof,
            policy: &policy,
        },
        role_account: &provider_account,
    };
    let mut verifier = open();
    let mut changed = job.clone();
    changed.parent.as_mut().unwrap().nonce[0] ^= 1;
    assert!(verifier
        .sign_governed_pipeline_start(&changed, provider, &query, proofs(), time)
        .is_err());
    assert!(verifier
        .sign_governed_pipeline_start(job, &Identity::generate(), &query, proofs(), time)
        .is_err());
    let signed = verifier
        .sign_governed_pipeline_start(job, provider, &query, proofs(), time)
        .unwrap()
        .bytes()
        .to_vec();
    drop(verifier);
    assert_eq!(
        open()
            .sign_governed_pipeline_start(job, provider, &query, proofs(), time)
            .unwrap()
            .bytes(),
        signed
    );
    let mut advanced = app.clone();
    append(&mut advanced, vec![signed]);
    let r = advanced.reservations().reservations().next().unwrap().1;
    assert_eq!(
        r.starts
            .iter()
            .filter(|s| s.work_id
                == scoped_work_id(&funding.intent, 1, &provider.public_key()).unwrap())
            .count(),
        1
    );
    assert!(r.result.is_empty() && r.remaining > 0);
    fs::remove_dir_all(path).unwrap();
}
