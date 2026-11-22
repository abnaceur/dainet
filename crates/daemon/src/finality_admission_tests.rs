//! Real application transitions/proofs and signed synthetic consensus headers.
//! These checks establish local admission behavior, never operator independence.
use super::*;
use dainet_governance::{proposal_id, transaction_signing_bytes, wire as g};
use dainet_identity::Identity;
use dainet_public_application::{reference, OrderedBlock, Outcome, Transaction};
use dainet_settlement::{reference_funding::*, wire::Allocation};
use std::os::unix::fs::PermissionsExt;
use tendermint_testgen::{Generator, Header, LightBlock, Validator};

fn directory() -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "dainet-admission-{}",
        hex::encode(rand::random::<[u8; 16]>())
    ));
    fs::create_dir(&path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    path
}

fn append(app: &mut reference::Application, transactions: Vec<Vec<u8>>) {
    let outcomes = app
        .apply_ordered_block(
            &OrderedBlock {
                height: app.height() + 1,
                transactions,
            }
            .encode_to_vec(),
        )
        .unwrap();
    assert!(outcomes.iter().all(|outcome| *outcome == Outcome::Accepted));
}

pub(super) fn funded_application(
    provider: &[u8],
    transition: u32,
) -> (reference::Application, ProviderExecution, Identity) {
    let (app, execution, reviewer, _) = funded_application_case(provider, transition, false);
    (app, execution, reviewer)
}
#[path = "finality_validation_tests.rs"]
mod validation_tests;
type ValidationFixture = (
    dainet_settlement::validation_work::ValidationJob,
    Vec<u8>,
    dainet_store::manifest::Manifest,
);
type PipelineFixture = (
    dainet_settlement::pipeline_work::StageJob,
    Vec<u8>,
    dainet_store::manifest::Manifest,
);
#[path = "finality_pipeline_tests.rs"]
mod pipeline_tests;
fn funded_application_case(
    provider: &[u8],
    transition: u32,
    validation: bool,
) -> (
    reference::Application,
    ProviderExecution,
    Identity,
    Option<ValidationFixture>,
) {
    let (app, execution, reviewer, validation, _) =
        funded_application_extended(provider, transition, validation, false);
    (app, execution, reviewer, validation)
}
fn funded_application_extended(
    provider: &[u8],
    transition: u32,
    validation: bool,
    pipeline: bool,
) -> (
    reference::Application,
    ProviderExecution,
    Identity,
    Option<ValidationFixture>,
    Option<PipelineFixture>,
) {
    let payer = Identity::generate();
    assert!(!(validation && pipeline));
    let model = if pipeline {
        Some(pipeline_tests::model(&payer))
    } else {
        validation.then(|| validation_tests::model(&payer))
    };
    let (mut assignment, mut funding) = tests::funding_fixture(payer.public_key().to_vec());
    let mut voters: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
    voters.sort_by_key(Identity::public_key);
    assignment.reviewers = voters.iter().map(|v| v.public_key().to_vec()).collect();
    let registry = (transition >= 4).then(|| {
        assignment.runtime = dainet_reference_execution::runtime_root().to_vec();
        assignment.suite = dainet_reference_execution::suite_root().to_vec();
        if let Some(model) = &model {
            assert_eq!(transition, 8);
            assignment.model = hex::decode(&model.id().unwrap()[7..]).unwrap();
            assignment.runtime = dainet_settlement::validation_work::validation_runtime(
                &dainet_reference_execution::runtime_root(),
            )
            .unwrap()
            .to_vec();
            assignment.suite = dainet_settlement::validation_work::validation_suite().to_vec();
            if pipeline {
                assignment.runtime = dainet_settlement::pipeline_work::pipeline_runtime(
                    &dainet_reference_execution::runtime_root(),
                )
                .unwrap()
                .to_vec();
                assignment.suite = dainet_settlement::pipeline_work::pipeline_suite().to_vec();
            }
        }
        let registry =
            dainet_registry::governed::GovernedPolicy::from_policy(&dainet_registry::Policy {
                network: "funded-broker-test".into(),
                proposers: vec![payer.node_id()],
                validators: voters.iter().map(Identity::node_id).collect(),
                quorum: 3,
                allow_validation: false,
            })
            .unwrap();
        assignment.registry_policy = registry.digest().unwrap();
        registry
    });
    let genesis = reference::Genesis {
        registry,
        version: if transition >= 8 {
            9
        } else if transition >= 7 {
            8
        } else if transition >= 6 {
            7
        } else if transition >= 4 {
            6
        } else if transition >= 2 {
            5
        } else {
            4
        },
        network: vec![1; 32],
        governance: Some(g::Genesis {
            version: 2,
            network: vec![1; 32],
            policy: Some(g::Policy {
                review_blocks: 1,
                voting_blocks: 1,
                activation_delay_blocks: 1,
                min_members: 4,
                max_members: 8,
            }),
            members: voters
                .iter()
                .enumerate()
                .map(|(i, key)| g::Member {
                    operator: vec![i as u8 + 1; 32],
                    key: key.public_key().to_vec(),
                })
                .collect(),
        }),
        reservations: Some(ReservationGenesis {
            version: if transition >= 8 {
                8
            } else if transition >= 7 {
                7
            } else if transition >= 6 {
                6
            } else if transition >= 4 {
                5
            } else if transition >= 2 {
                4
            } else {
                3
            },
            assignment: Some(assignment),
            allocations: vec![Allocation {
                account: payer.public_key().to_vec(),
                amount: 1000,
            }],
        }),
    }
    .encode_to_vec();
    let mut app = reference::Application::from_genesis(&genesis).unwrap();
    let command = |app: &reference::Application, i: usize, action: g::command::Action| g::Command {
        version: 2,
        genesis_id: app.governance().genesis_id().to_vec(),
        committee_id: app.governance().committee_id(),
        epoch: app.governance().epoch(),
        issuer: voters[i].public_key().to_vec(),
        sequence: app
            .governance()
            .next_sequence(&voters[i].public_key())
            .unwrap(),
        valid_from: app.height() + 1,
        valid_until: app.height() + 10,
        action: Some(action),
    };
    let sign = |command: g::Command, i: usize| {
        Transaction {
            kind: 1,
            payload: g::Transaction {
                signature: voters[i]
                    .sign(&transaction_signing_bytes(&command))
                    .to_vec(),
                command: Some(command),
                candidate_consent: vec![],
            }
            .encode_to_vec(),
        }
        .encode_to_vec()
    };
    let proposal = command(
        &app,
        0,
        g::command::Action::Propose(g::Proposal {
            change: Some(g::proposal::Change::WorkPolicy(g::WorkPolicyApproval {
                policy_id: app.assignment().policy.clone(),
                revision: 1,
                specification_root: app.assignment().id().unwrap(),
                enabled: true,
            })),
        }),
    );
    let proposal_id = proposal_id(&proposal);
    append(&mut app, vec![sign(proposal, 0)]);
    let votes = (0..3)
        .map(|i| {
            sign(
                command(
                    &app,
                    i,
                    g::command::Action::Vote(g::Vote {
                        proposal_id: proposal_id.clone(),
                        approve: true,
                    }),
                ),
                i,
            )
        })
        .collect();
    append(&mut app, votes);
    append(&mut app, vec![]);
    append(&mut app, vec![]);
    assert!(app.policy_admits_new_work());
    let assignment = app.assignment();
    let mut execution = ProviderExecution {
        payer: payer.public_key().to_vec(),
        intent: funding.intent.clone(),
        prompt: "exact funded prompt".into(),
        maximum_output_tokens: 2,
    };
    funding.provider_deadline = 30;
    funding.review_deadline = 50;
    funding.final_deadline = 70;
    funding.genesis = assignment.genesis.clone();
    funding.assignment = assignment.id().unwrap();
    funding.provider = provider.to_vec();
    funding.reservation_genesis = app.reservations().genesis_id().to_vec();
    funding.job = ReferenceJob::new(
        &WorkPolicy {
            application_genesis: assignment.genesis.clone(),
            provider: provider.to_vec(),
            policy: assignment.policy.clone(),
            suite: assignment.suite.clone(),
            model: assignment.model.clone(),
            runtime: assignment.runtime.clone(),
            maximum_header_age_seconds: 30,
            minimum_claim_lead_blocks: 2,
        },
        execution.prompt.clone(),
        2,
    )
    .unwrap()
    .commitment()
    .to_vec();
    let validation_fixture = model.clone().filter(|_| validation).map(|model| {
        use dainet_settlement::validation_work::*;
        let policy = app.registry().unwrap().policy().unwrap();
        let proposal =
            dainet_registry::sign(&payer, &policy, &model, 1, 1, 1, "proposal-v1").unwrap();
        let job = ValidationJob {
            version: 1,
            genesis: assignment.genesis.clone(),
            reservation_genesis: funding.reservation_genesis.clone(),
            assignment: assignment.id().unwrap(),
            model: assignment.model.clone(),
            payer: payer.public_key().to_vec(),
            provider: provider.to_vec(),
            request_nonce: vec![71; 32],
            proposal: dainet_protocol::validation::proposal_commitment(&proposal)
                .unwrap()
                .to_vec(),
            proposer: payer.public_key().to_vec(),
            adapter: dainet_reference_execution::runtime_root().to_vec(),
        };
        funding.job = job.commitment().unwrap().to_vec();
        execution.prompt = PROMPT.into();
        execution.maximum_output_tokens = MAX_TOKENS;
        (job, proposal, model)
    });
    let pipeline_fixture = model.filter(|_| pipeline).map(|model| {
        use dainet_settlement::pipeline_work::{Parent, StageJob};
        let job = StageJob {
            version: 1,
            parent: Some(Parent {
                version: 1,
                genesis: assignment.genesis.clone(),
                reservation_genesis: funding.reservation_genesis.clone(),
                assignment: assignment.id().unwrap(),
                model: assignment.model.clone(),
                adapter: dainet_reference_execution::runtime_root().to_vec(),
                payer: payer.public_key().to_vec(),
                providers: vec![
                    provider.to_vec(),
                    Identity::generate().public_key().to_vec(),
                ],
                nonce: vec![71; 32],
                prompt: execution.prompt.clone(),
                max_tokens: 1,
                hybrid: false,
                stage_ceilings: vec![funding.maximum_debit; 2],
                maximum_debit: funding.maximum_debit * 2,
                expires_at: now().unwrap().1 + 600,
                profile: vec![0x42; 32],
            }),
            stage: 1,
            generated: vec![],
            activation: vec![],
            prompt_tokens: 0,
            previous_result: vec![],
        };
        funding.job = job.commitment().unwrap().to_vec();
        execution.maximum_output_tokens = 1;
        let policy = app.registry().unwrap().policy().unwrap();
        let mut records =
            vec![dainet_registry::sign(&payer, &policy, &model, 1, 1, 1, "proposal-v1").unwrap()];
        for voter in voters.iter().take(3) {
            records.push(
                dainet_registry::sign(
                    voter,
                    &policy,
                    &model,
                    2,
                    1,
                    1,
                    dainet_registry::GPT2_VALIDATION_EVIDENCE,
                )
                .unwrap(),
            );
        }
        let certificate = dainet_registry::Bundle { records }.encode_to_vec();
        dainet_registry::admitted_certificate(&policy, &model, &certificate, now().unwrap().1)
            .unwrap();
        (job, certificate, model)
    });
    let mut reviewers = assignment.reviewers.iter();
    for line in &mut funding.lines {
        let terms = line.terms.as_mut().unwrap();
        terms.job_commitment = funding.job.clone();
        if line.role == 1 {
            terms.payee = provider.to_vec();
            if validation || pipeline {
                terms.maximum_units = 1;
            }
        } else if line.role == 2 {
            terms.payee = reviewers.next().unwrap().clone();
        }
    }
    if transition >= 7 {
        funding.version = 3;
        funding.intent = scoped_intent(&funding).unwrap();
        for role in &mut funding.lines {
            let line = role.terms.as_mut().unwrap();
            line.work_id = scoped_work_id(&funding.intent, role.role, &line.payee).unwrap();
        }
        execution.intent = funding.intent.clone();
    }
    let signed = SignedFunding {
        signature: payer.sign(&signing_bytes(&funding)).to_vec(),
        funding: Some(funding),
    }
    .encode_to_vec();
    append(
        &mut app,
        vec![Transaction {
            kind: 2,
            payload: Operation {
                action: Some(operation::Action::Fund(signed)),
            }
            .encode_to_vec(),
        }
        .encode_to_vec()],
    );
    if transition > 0 {
        let mut replacement = app.assignment().clone();
        if transition >= 2 && transition != 5 {
            replacement.epoch += 1;
            replacement.model = vec![81; 32];
            replacement.runtime = vec![82; 32];
            replacement.suite = vec![83; 32];
            replacement.reviewers = (0..4)
                .map(|_| Identity::generate().public_key().to_vec())
                .collect();
            replacement.adjudicators = (0..4)
                .map(|_| Identity::generate().public_key().to_vec())
                .collect();
            replacement.reviewers.sort();
            replacement.adjudicators.sort();
        }
        let proposed = command(
            &app,
            0,
            g::command::Action::Propose(g::Proposal {
                change: Some(g::proposal::Change::WorkPolicy(g::WorkPolicyApproval {
                    policy_id: replacement.policy.clone(),
                    revision: 2,
                    specification_root: replacement.id().unwrap(),
                    enabled: transition >= 2 && transition != 5,
                })),
            }),
        );
        let id = dainet_governance::proposal_id(&proposed);
        append(&mut app, vec![sign(proposed, 0)]);
        let votes = (0..3)
            .map(|i| {
                sign(
                    command(
                        &app,
                        i,
                        g::command::Action::Vote(g::Vote {
                            proposal_id: id.clone(),
                            approve: true,
                        }),
                    ),
                    i,
                )
            })
            .collect();
        append(&mut app, votes);
        append(&mut app, vec![]);
        append(&mut app, vec![]);
        if matches!(transition, 2 | 4 | 6) {
            append(
                &mut app,
                vec![Transaction {
                    kind: 3,
                    payload: replacement.encode_to_vec(),
                }
                .encode_to_vec()],
            );
        }
    }
    (
        app,
        execution,
        voters.remove(0),
        validation_fixture,
        pipeline_fixture,
    )
}

fn first_contact_case(transition: u32) {
    let path = directory();
    let identity = Identity::load_or_create(&path.join("identity.key")).unwrap();
    let account = identity.public_key();
    let (app, execution, reviewer) = funded_application(&account, transition);
    let (time, _) = now().unwrap();
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|id| Validator::new(id).voting_power(1))
        .collect();
    let chain = format!("dainet-{}", hex::encode(&app.genesis_id()[..20]));
    let header = Header::new(&validators)
        .chain_id(&chain)
        .height(app.height() + 1)
        .time(time)
        .app_hash(app.state_root().try_into().unwrap());
    let generated = LightBlock::new_default_with_header(header.clone())
        .generate()
        .unwrap();
    let block = dainet_finality_verifier::ConsensusLightBlock::new(
        generated.signed_header,
        generated.validators,
        generated.next_validators,
        generated.provider,
    );
    let value = serde_json::to_value(&block).unwrap();
    let mut config = Config::system();
    config.data_dir = path.clone();
    config.mode = "public-testnet".into();
    config.trusted_profile_fingerprint = Some("ab".repeat(32));
    config.network_profile = Some(NetworkProfile {
        schema_version: if transition >= 7 {
            6
        } else if transition >= 6 {
            5
        } else if transition >= 4 {
            4
        } else if transition >= 2 {
            3
        } else {
            1
        },
        kind: "invited-testnet".into(),
        network_id: if transition >= 4 {
            "funded-broker-test"
        } else {
            "admission-fixture"
        }
        .into(),
        genesis_hash: hex::encode(app.genesis_id()),
        chain_id: chain,
        checkpoint_height: block.height().value(),
        trusted_checkpoint: block.signed_header.header.hash().to_string(),
        trust_period_seconds: 86_400,
        maximum_header_age_seconds: 30,
        reservation_genesis: hex::encode(app.reservations().genesis_id()),
        work_policy: hex::encode(&app.assignment().policy),
        protocol: "/dainet/identify/6".into(),
        bootstrap: vec![],
        relays: vec![],
        finality_sources: vec![],
        finality_peers: vec![],
        registry_policy: None,
        invited_nodes: vec![],
    });
    if transition >= 4 {
        let profile = config.network_profile.as_mut().unwrap();
        let registry = app.registry().unwrap().policy().unwrap();
        profile.registry_policy = Some(registry.id().unwrap());
        profile.trusted_checkpoint = profile.trusted_checkpoint.to_lowercase();
        profile.finality_peers = (0..2).map(|_| Identity::generate().node_id()).collect();
        profile.bootstrap = profile
            .finality_peers
            .iter()
            .map(|node| {
                format!(
                    "/ip4/127.0.0.1/tcp/30333/p2p/{}",
                    dainet_p2p::node_peer(node).unwrap()
                )
            })
            .collect();
        config.trusted_profile_fingerprint = Some(profile.fingerprint().unwrap());
        config.registry = Some(registry);
        crate::runtime_registry::RegistryPin::from_config(&config).unwrap();
    }
    let current_registry_proof = if transition >= 4 {
        hex::encode(
            app.inclusion_proof(6, &app.assignment().registry_policy)
                .unwrap(),
        )
    } else {
        String::new()
    };
    let account_proof = hex::encode(app.inclusion_proof(1, &account).unwrap());
    let assignment_proof = hex::encode(app.inclusion_proof(4, &app.assignment().policy).unwrap());
    let policy_proof = hex::encode(app.inclusion_proof(3, &app.assignment().policy).unwrap());
    let mut bundle = Bundle {
        catalog_proof: String::new(),
        catalog_slots: vec![],
        registry_proof: current_registry_proof.clone(),
        schema_version: 2,
        checkpoint_light_block: value.clone(),
        light_block: None,
        light_blocks: vec![value],
        account_proof: account_proof.clone(),
        assignment_proof: assignment_proof.clone(),
        policy_proof: policy_proof.clone(),
        views: vec![],
    };
    // Both witnesses are signed unit fixtures, not independently operated peers.
    verify_and_persist(&config, &[bundle.clone(), bundle.clone()], account, None).unwrap();
    // A witness can commit one block while the other is answering. Its later
    // state proofs must not be used under the common earlier authenticated head.
    let mut next_app = app.clone();
    append(&mut next_app, vec![]);
    let next_generated = LightBlock::new_default_with_header(
        header
            .next()
            .time((time + Duration::from_secs(1)).unwrap())
            .app_hash(next_app.state_root().try_into().unwrap()),
    )
    .generate()
    .unwrap();
    let next = dainet_finality_verifier::ConsensusLightBlock::new(
        next_generated.signed_header,
        next_generated.validators,
        next_generated.next_validators,
        next_generated.provider,
    );
    let mut longer = bundle.clone();
    longer
        .light_blocks
        .push(serde_json::to_value(next).unwrap());
    longer.account_proof = hex::encode(next_app.inclusion_proof(1, &account).unwrap());
    longer.assignment_proof = hex::encode(
        next_app
            .inclusion_proof(4, &app.assignment().policy)
            .unwrap(),
    );
    longer.policy_proof = hex::encode(
        next_app
            .inclusion_proof(3, &app.assignment().policy)
            .unwrap(),
    );
    if transition >= 4 {
        longer.registry_proof = hex::encode(
            next_app
                .inclusion_proof(6, &app.assignment().registry_policy)
                .unwrap(),
        );
    }
    verify_and_persist(&config, &[longer.clone(), bundle.clone()], account, None).unwrap();
    let common = settlement_state(&config).unwrap().unwrap();
    assert_eq!(common.height, app.height());
    // Repeating a fresh current head must also succeed without a new block.
    verify_and_persist(&config, &[bundle.clone(), longer], account, None).unwrap();
    let mut hints = config.clone();
    hints.network_profile.as_mut().unwrap().checkpoint_height = 2;
    assert_eq!(
        finality_height_hint(&hints, hints.network_profile.as_ref().unwrap()),
        block.height().value()
    );
    hints.trusted_profile_fingerprint = Some("cd".repeat(32));
    assert_eq!(
        finality_height_hint(&hints, hints.network_profile.as_ref().unwrap()),
        3
    );
    let snapshot = fs::read(path.join("public-finality.json")).unwrap();
    let admission = ReservationAdmission::Dispatch {
        execution: execution.clone(),
        expires_at: now().unwrap().1 + 60,
    };
    assert!(verify_and_persist(
        &config,
        &[bundle.clone(), bundle.clone()],
        account,
        Some(&admission)
    )
    .is_err());
    assert!(!path.join("public-finality-watch.json").exists());
    bundle.views.push(View {
        payer: hex::encode(&execution.payer),
        intent: hex::encode(&execution.intent),
        policy: config.network_profile.as_ref().unwrap().work_policy.clone(),
        payer_account_proof: hex::encode(app.inclusion_proof(1, &execution.payer).unwrap()),
        account_proof,
        reservation_proof: hex::encode(app.inclusion_proof(2, &execution.intent).unwrap()),
        assignment_proof: hex::encode(app.funded_assignment_proof(&execution.intent).unwrap()),
        policy_proof,
        registry_proof: if transition >= 4 {
            hex::encode(app.funded_registry_proof(&execution.intent).unwrap())
        } else {
            String::new()
        },
    });
    let mut corrupted = bundle.clone();
    corrupted.views[0].reservation_proof = "ff".repeat(40);
    assert!(verify_and_persist(
        &config,
        &[corrupted.clone(), corrupted],
        account,
        Some(&admission)
    )
    .is_err());
    let mut wrong_prompt = execution.clone();
    wrong_prompt.prompt.push('!');
    assert!(verify_and_persist(
        &config,
        &[bundle.clone(), bundle.clone()],
        account,
        Some(&ReservationAdmission::Dispatch {
            execution: wrong_prompt,
            expires_at: now().unwrap().1 + 60
        })
    )
    .is_err());
    let mut wrong_tokens = execution.clone();
    wrong_tokens.maximum_output_tokens += 1;
    assert!(verify_and_persist(
        &config,
        &[bundle.clone(), bundle.clone()],
        account,
        Some(&ReservationAdmission::Dispatch {
            execution: wrong_tokens,
            expires_at: now().unwrap().1 + 60
        })
    )
    .is_err());
    let expired = ReservationAdmission::Dispatch {
        execution: match &admission {
            ReservationAdmission::Dispatch { execution, .. } => execution.clone(),
            _ => unreachable!(),
        },
        expires_at: now().unwrap().1,
    };
    assert!(verify_and_persist(
        &config,
        &[bundle.clone(), bundle.clone()],
        account,
        Some(&expired)
    )
    .is_err());
    assert!(!path.join("public-finality-watch.json").exists());
    assert_eq!(
        fs::read(path.join("public-finality.json")).unwrap(),
        snapshot
    );
    verify_and_persist(
        &config,
        &[bundle.clone(), bundle.clone()],
        account,
        Some(&admission),
    )
    .unwrap();
    assert_eq!(watched(&config, &account).unwrap(), vec![admission.watch()]);
    if transition == 7 {
        // Reused transport bytes still have to prove the CURRENT durable head.
        // Use an isolated verifier so advancing it cannot alter this fixture's
        // subsequent original-funded-authority assertions.
        let isolated = directory();
        fs::copy(path.join("identity.key"), isolated.join("identity.key")).unwrap();
        let mut separate = config.clone();
        separate.data_dir = isolated.clone();
        verify_and_persist(&separate, &[bundle.clone(), bundle.clone()], account, None).unwrap();
        recent::remember(&separate, account, &bundle);
        let cached = recent::get(&separate, account).unwrap();
        let view = &cached.views[0];
        let query = ReferenceQuery {
            application_genesis: app.genesis_id().try_into().unwrap(),
            payer: execution.payer.as_slice().try_into().unwrap(),
            intent: execution.intent.as_slice().try_into().unwrap(),
            policy: hex32(&view.policy, "test policy").unwrap(),
            maximum_header_age_seconds: 30,
        };
        let proofs = reference_proofs(view).unwrap();
        let check = || {
            let profile = separate.network_profile.as_ref().unwrap();
            let mut verifier = open_verifier(
                &separate,
                &isolated.join("public-finality.sqlite3"),
                &checkpoint(profile).unwrap(),
                &serde_json::to_vec(&cached.checkpoint_light_block).unwrap(),
                TrustPolicy {
                    trusting_period: Duration::from_secs(86400),
                    clock_drift: Duration::from_secs(2),
                },
                now().unwrap().0,
            )
            .unwrap();
            verifier.reference_snapshot_for_rules(
                7,
                &query,
                ReferenceProofs {
                    account: &proofs.account,
                    reservation: &proofs.reservation,
                    assignment: &proofs.assignment,
                    policy: &proofs.policy,
                },
                now().unwrap().0,
            )
        };
        check().expect("current cached proof must verify");
        let generated = LightBlock::new_default_with_header(
            header
                .next()
                .time((time + Duration::from_nanos(1)).unwrap())
                .app_hash(next_app.state_root().try_into().unwrap()),
        )
        .generate()
        .unwrap();
        let next = dainet_finality_verifier::ConsensusLightBlock::new(
            generated.signed_header,
            generated.validators,
            generated.next_validators,
            generated.provider,
        );
        let mut advanced = bundle.clone();
        advanced.views.clear();
        advanced
            .light_blocks
            .push(serde_json::to_value(next).unwrap());
        advanced.account_proof = hex::encode(next_app.inclusion_proof(1, &account).unwrap());
        advanced.assignment_proof = hex::encode(
            next_app
                .inclusion_proof(4, &app.assignment().policy)
                .unwrap(),
        );
        advanced.policy_proof = hex::encode(
            next_app
                .inclusion_proof(3, &app.assignment().policy)
                .unwrap(),
        );
        advanced.registry_proof = hex::encode(
            next_app
                .inclusion_proof(6, &app.assignment().registry_policy)
                .unwrap(),
        );
        verify_and_persist(&separate, &[advanced.clone(), advanced], account, None).unwrap();
        assert!(
            check().is_err(),
            "old cached proofs must not authorize after the durable head advances"
        );
        fs::remove_dir_all(isolated).unwrap();
    }

    let state = settlement_state(&config).unwrap().unwrap();
    assert_eq!(state.reservations.len(), 1);
    assert_eq!(state.policy_enabled, matches!(transition, 0 | 2 | 4 | 6));
    if matches!(transition, 4 | 6) {
        let current = current_registry(&config).unwrap();
        assert_eq!(current, *app.registry().unwrap());
        let mut registry = dainet_registry::Registry::open(
            &path.join("registry.sqlite"),
            config.registry.clone().unwrap(),
        )
        .unwrap();
        let authority_config = config.clone();
        registry.set_authority_reader(move || current_registry(&authority_config));
        assert_eq!(
            registry.current_policy().unwrap().id().unwrap(),
            current.policy().unwrap().id().unwrap()
        );
        // A missing/substituted current registry proof must not use initial pins
        // as current authority, even though old funded proofs remain authentic.
        let mut missing = bundle.clone();
        missing.registry_proof.clear();
        verify_and_persist(&config, &[missing.clone(), missing], account, None).unwrap();
        assert!(!settlement_state(&config).unwrap().unwrap().policy_enabled);
        assert!(registry.current_policy().is_err());
        verify_and_persist(&config, &[bundle.clone(), bundle.clone()], account, None).unwrap();
        let mut wrong = bundle.clone();
        wrong.registry_proof = wrong.assignment_proof.clone();
        assert!(verify_and_persist(&config, &[wrong.clone(), wrong], account, None).is_err());
        let saved = fs::read(path.join("public-finality-status.json")).unwrap();
        fs::write(
            path.join("public-finality-status.json"),
            br#"{"schema_version":1,"status":"unavailable"}"#,
        )
        .unwrap();
        assert!(registry.current_policy().is_err());
        fs::write(path.join("public-finality-status.json"), saved).unwrap();
    }
    if transition == 5 {
        assert!(current_registry(&config).is_err());
        assert!(state.registry.is_some());
    }
    let funding = state.reservations[0].funding.as_ref().unwrap();
    assert_eq!(state.assignment_for(funding).unwrap().epoch, 1);
    if matches!(transition, 2 | 4 | 6) {
        assert_eq!(state.assignment.epoch, 2);
        assert!(crate::public_dispatch::validate_funded_request(
            state.height,
            &state.assignment,
            &state.reservations[0],
            match &admission {
                ReservationAdmission::Dispatch { execution, .. } => execution,
                _ => unreachable!(),
            },
            30
        )
        .is_err());
        let mut replaced = bundle.clone();
        replaced.views[0].assignment_proof = replaced.assignment_proof.clone();
        assert!(verify_and_persist(
            &config,
            &[replaced.clone(), replaced],
            account,
            Some(&admission)
        )
        .is_err());
    }
    if matches!(transition, 2 | 4 | 6) {
        provider_signing_across_rotation(
            &config,
            &app,
            &identity,
            &header,
            &bundle,
            &reviewer,
            match &admission {
                ReservationAdmission::Dispatch { execution, .. } => execution,
                _ => unreachable!(),
            },
        );
    }
    // Exercise the real management reader against the projection just written
    // by verification, including registry and per-hold assignment history.
    let cache = path.join("management-cache");
    fs::create_dir(&cache).unwrap();
    fs::set_permissions(&cache, fs::Permissions::from_mode(0o700)).unwrap();
    let store = std::sync::Arc::new(std::sync::Mutex::new(
        dainet_store::Store::open(&cache, 1_073_741_824).unwrap(),
    ));
    let engine = crate::runtime_client::Engine::new(
        config.clone(),
        None,
        store,
        Identity::load(&path.join("identity.key")).unwrap(),
        None,
    )
    .unwrap();
    let displayed: serde_json::Value =
        serde_json::from_slice(&crate::management::credits(&engine).unwrap()).unwrap();
    assert_eq!(displayed["public_account"]["status"], "finalized");
    assert_eq!(
        displayed["public_account"]["policy_enabled"],
        state.policy_enabled
    );
    assert_eq!(displayed["public_account"]["spendable"], false);
    assert_eq!(
        displayed["public_account"]["reservations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    if transition >= 4 {
        let snapshot_path = path.join("public-finality.json");
        let saved = fs::read(&snapshot_path).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        for field in 0..3 {
            let mut bad = value.clone();
            match field {
                0 => bad["registry"] = serde_json::json!("00"),
                1 => bad["reservations"][0]["assignment"] = serde_json::json!(""),
                _ => bad["reservations"][0]["payer"] = serde_json::json!("ff".repeat(32)),
            }
            fs::write(&snapshot_path, serde_json::to_vec(&bad).unwrap()).unwrap();
            assert!(crate::management::credits(&engine).is_err());
        }
        fs::write(&snapshot_path, saved).unwrap();
    }
    drop(engine);
    // Funding authority belongs to the payer; account display belongs to this
    // provider. Neither authentic proof may substitute for the other identity.
    let view = &bundle.views[0];
    let payer = hex32(&view.payer, "payer").unwrap();
    assert_ne!(payer, account);
    let verify_account = |proof: &[u8], key: &[u8; 32]| {
        dainet_public_application::reference::proof::verify_account_for_rules(
            proof,
            &app.genesis_id().try_into().unwrap(),
            app.height(),
            &app.state_root().try_into().unwrap(),
            key,
            config
                .network_profile
                .as_ref()
                .unwrap()
                .reference_rules()
                .unwrap(),
        )
    };
    let proofs = reference_proofs(view).unwrap();
    assert!(verify_account(&proofs.account, &payer).is_ok());
    assert!(verify_account(&proofs.account, &account).is_err());
    let local_proof = hex::decode(&view.account_proof).unwrap();
    assert!(verify_account(&local_proof, &account).is_ok());
    assert!(verify_account(&local_proof, &payer).is_err());
    let mut legacy = view.clone();
    legacy.payer_account_proof.clear();
    assert!(verify_account(&reference_proofs(&legacy).unwrap().account, &payer).is_err());

    // The proof is authentic but an unrelated artifact sender still cannot join.
    let artifact = Artifact {
        kind: 2,
        payer: state.reservations[0]
            .funding
            .as_ref()
            .unwrap()
            .payer
            .clone(),
        intent: state.reservations[0]
            .funding
            .as_ref()
            .unwrap()
            .intent
            .clone(),
        ..Default::default()
    };
    assert!(crate::settlement_worker::validate_inbound_state(
        &state.reservations[0],
        &state.assignment,
        &identity.peer_id().unwrap(),
        &artifact,
        &Identity::generate().public_key()
    )
    .is_err());
    // A new contributor needs a verifiable zero account before it has earned.
    // An absent reservation still must never admit a dispatch or create a hold.
    let newcomer_path = directory();
    let newcomer = Identity::load_or_create(&newcomer_path.join("identity.key")).unwrap();
    let mut newcomer_config = config.clone();
    newcomer_config.data_dir = newcomer_path.clone();
    let mut absent = bundle.clone();
    absent.account_proof = hex::encode(app.state_proof(1, &newcomer.public_key()).unwrap());
    absent.views.clear();
    let missing = vec![91; 32];
    absent.views.push(View {
        payer: hex::encode(newcomer.public_key()),
        intent: hex::encode(&missing),
        policy: config.network_profile.as_ref().unwrap().work_policy.clone(),
        account_proof: absent.account_proof.clone(),
        payer_account_proof: absent.account_proof.clone(),
        reservation_proof: hex::encode(app.state_proof(2, &missing).unwrap()),
        assignment_proof: absent.assignment_proof.clone(),
        policy_proof: absent.policy_proof.clone(),
        registry_proof: current_registry_proof,
    });
    verify_and_persist(
        &newcomer_config,
        &[absent.clone(), absent.clone()],
        newcomer.public_key(),
        None,
    )
    .unwrap();
    let zero = settlement_state(&newcomer_config).unwrap().unwrap();
    assert_eq!((zero.available, zero.sequence), (0, 0));
    assert!(zero.reservations.is_empty());
    assert!(verify_and_persist(
        &newcomer_config,
        &[absent.clone(), absent.clone()],
        newcomer.public_key(),
        Some(&ReservationAdmission::Dispatch {
            execution: ProviderExecution {
                payer: newcomer.public_key().to_vec(),
                intent: missing,
                prompt: "unfunded".into(),
                maximum_output_tokens: 1
            },
            expires_at: now().unwrap().1 + 60,
        })
    )
    .is_err());
    let before = fs::read(newcomer_path.join("public-finality.json")).unwrap();
    absent.account_proof = bundle.account_proof; // Another account is not proof of absence.
    assert!(verify_and_persist(
        &newcomer_config,
        &[absent.clone(), absent],
        newcomer.public_key(),
        None
    )
    .is_err());
    assert_eq!(
        fs::read(newcomer_path.join("public-finality.json")).unwrap(),
        before
    );
    assert!(!newcomer_path.join("public-finality-watch.json").exists());
    fs::remove_dir_all(newcomer_path).unwrap();
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn watch_updates_preserve_concurrent_edits_and_the_full_64_entry_bound() {
    let path = directory();
    let mut config = Config::system();
    config.data_dir = path.clone();
    std::thread::scope(|scope| {
        for n in 0..64_u8 {
            let config = &config;
            scope.spawn(move || watch_reservation(config, &[1; 32], &[2; 32], &[n; 32]).unwrap());
        }
    });
    assert_eq!(watched(&config, &[1; 32]).unwrap().len(), 64);
    assert!(watch_reservation(&config, &[1; 32], &[2; 32], &[64; 32]).is_err());
    watch_reservation(&config, &[1; 32], &[2; 32], &[0; 32]).unwrap();
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn first_contact_requires_inclusion_and_exact_funded_participation_before_watching() {
    first_contact_case(0);
}
#[test]
fn retired_policy_still_projects_and_admits_existing_funded_work() {
    first_contact_case(1);
}
#[test]
fn rotated_and_pending_assignments_preserve_funded_scope_and_reject_current_substitution() {
    first_contact_case(2);
    first_contact_case(3);
}

#[test]
fn governed_registry_profile_projects_current_authority_and_preserves_funded_signing() {
    first_contact_case(4);
    first_contact_case(5);
}

// Real signed authorization and one-use admission, without invoking ML. Header
// fixtures are synthetic and are not public consensus/paid-execution evidence.
fn provider_signing_across_rotation(
    config: &Config,
    app: &reference::Application,
    identity: &Identity,
    header: &Header,
    bundle: &Bundle,
    reviewer: &Identity,
    execution: &ProviderExecution,
) {
    use dainet_finality_verifier::journal::GovernedResultProofs;
    let profile = config.network_profile.as_ref().unwrap();
    let rules = profile.reference_rules().unwrap();
    let (at, _) = now().unwrap();
    let initial = serde_json::to_vec(&bundle.checkpoint_light_block).unwrap();
    let path = config.data_dir.join("provider-rules.sqlite");
    let mut verifier = DurableVerifier::open(
        &path,
        &checkpoint(profile).unwrap(),
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(86_400),
            clock_drift: Duration::from_secs(2),
        },
        at,
    )
    .unwrap();
    let state = settlement_state(config).unwrap().unwrap();
    let funding = state.reservations[0].funding.as_ref().unwrap();
    let a = state.assignment_for(funding).unwrap();
    let policy = WorkPolicy {
        application_genesis: a.genesis.clone(),
        provider: identity.public_key().to_vec(),
        policy: a.policy.clone(),
        suite: a.suite.clone(),
        model: a.model.clone(),
        runtime: a.runtime.clone(),
        maximum_header_age_seconds: 30,
        minimum_claim_lead_blocks: 2,
    };
    let line = funding
        .lines
        .iter()
        .find(|r| r.role == 1)
        .unwrap()
        .terms
        .as_ref()
        .unwrap();
    let offer = WorkOffer {
        intent: funding.intent.as_slice().try_into().unwrap(),
        payer: funding.payer.as_slice().try_into().unwrap(),
        work_id: line.work_id.as_slice().try_into().unwrap(),
        price_numerator: line.price_numerator,
        price_denominator: line.price_denominator,
    };
    let job = || {
        ReferenceJob::new(
            &policy,
            execution.prompt.clone(),
            execution.maximum_output_tokens,
        )
        .unwrap()
    };
    let query = ReferenceQuery {
        application_genesis: app.genesis_id().try_into().unwrap(),
        payer: offer.payer,
        intent: offer.intent,
        policy: a.policy.as_slice().try_into().unwrap(),
        maximum_header_age_seconds: 30,
    };
    let payer = app.inclusion_proof(1, &offer.payer).unwrap();
    let provider = app.inclusion_proof(1, &identity.public_key()).unwrap();
    let hold = app.inclusion_proof(2, &offer.intent).unwrap();
    let assignment = app.funded_assignment_proof(&offer.intent).unwrap();
    let approval = app.inclusion_proof(3, &query.policy).unwrap();
    let proofs = || GovernedStartProofs {
        reference: ReferenceProofs {
            account: &payer,
            reservation: &hold,
            assignment: &assignment,
            policy: &approval,
        },
        provider_account: &provider,
    };
    assert!(verifier
        .prepare_governed_reference_start(&policy, &offer, job(), &query, proofs(), at)
        .is_err());
    let mut ticket = verifier
        .prepare_governed_reference_start_for_rules(
            rules,
            &policy,
            &offer,
            job(),
            &query,
            proofs(),
            at,
        )
        .unwrap();
    let signed = verifier
        .sign_governed_reference_start(&ticket, identity, at)
        .unwrap();
    assert!(verifier
        .admit_governed_reference_start(&mut ticket, &query, proofs(), at)
        .is_err());
    let mut next_app = app.clone();
    append(&mut next_app, vec![signed.bytes().to_vec()]);
    let next_time = (at + Duration::from_secs(1)).unwrap();
    let next_header = header
        .next()
        .time(next_time)
        .app_hash(next_app.state_root().try_into().unwrap());
    let generated = LightBlock::new_default_with_header(next_header.clone())
        .generate()
        .unwrap();
    let next = dainet_finality_verifier::ConsensusLightBlock::new(
        generated.signed_header,
        generated.validators,
        generated.next_validators,
        generated.provider,
    );
    let bytes = serde_json::to_vec(&next).unwrap();
    verifier
        .advance_with_witness(&bytes, &bytes, next_time)
        .unwrap();
    let payer = next_app.inclusion_proof(1, &offer.payer).unwrap();
    let provider = next_app.inclusion_proof(1, &identity.public_key()).unwrap();
    let hold = next_app.inclusion_proof(2, &offer.intent).unwrap();
    let assignment = next_app.funded_assignment_proof(&offer.intent).unwrap();
    let approval = next_app.inclusion_proof(3, &query.policy).unwrap();
    let reference = || ReferenceProofs {
        account: &payer,
        reservation: &hold,
        assignment: &assignment,
        policy: &approval,
    };
    let grant = verifier
        .admit_governed_reference_start(
            &mut ticket,
            &query,
            GovernedStartProofs {
                reference: reference(),
                provider_account: &provider,
            },
            next_time,
        )
        .unwrap();
    assert!(verifier
        .admit_governed_reference_start(
            &mut ticket,
            &query,
            GovernedStartProofs {
                reference: reference(),
                provider_account: &provider
            },
            next_time
        )
        .is_err());
    let result = verifier
        .sign_governed_reference_result(
            &grant,
            identity,
            [99; 32],
            &query,
            GovernedResultProofs {
                reference: reference(),
                provider_account: &provider,
            },
            next_time,
        )
        .unwrap();
    append(&mut next_app, vec![result.bytes().to_vec()]);
    assert_eq!(
        next_app
            .reservations()
            .reservations()
            .next()
            .unwrap()
            .1
            .result,
        vec![99; 32]
    );
    let at_result = (next_time + Duration::from_secs(1)).unwrap();
    let generated = LightBlock::new_default_with_header(
        next_header
            .next()
            .time(at_result)
            .app_hash(next_app.state_root().try_into().unwrap()),
    )
    .generate()
    .unwrap();
    let result_header = dainet_finality_verifier::ConsensusLightBlock::new(
        generated.signed_header,
        generated.validators,
        generated.next_validators,
        generated.provider,
    );
    let bytes = serde_json::to_vec(&result_header).unwrap();
    verifier
        .advance_with_witness(&bytes, &bytes, at_result)
        .unwrap();
    let payer = next_app.inclusion_proof(1, &offer.payer).unwrap();
    let role_account = next_app.inclusion_proof(1, &reviewer.public_key()).unwrap();
    let hold = next_app.inclusion_proof(2, &offer.intent).unwrap();
    let assignment = next_app.funded_assignment_proof(&offer.intent).unwrap();
    let approval = next_app.inclusion_proof(3, &query.policy).unwrap();
    let work_id = funding
        .lines
        .iter()
        .filter_map(|r| r.terms.as_ref())
        .find(|line| line.payee == reviewer.public_key())
        .unwrap()
        .work_id
        .as_slice()
        .try_into()
        .unwrap();
    let start = verifier
        .sign_governed_reference_role_start_for_rules(
            rules,
            2,
            work_id,
            reviewer,
            &query,
            dainet_finality_verifier::reference_role::GovernedRoleStartProofs {
                reference: ReferenceProofs {
                    account: &payer,
                    reservation: &hold,
                    assignment: &assignment,
                    policy: &approval,
                },
                role_account: &role_account,
            },
            at_result,
        )
        .unwrap();
    append(&mut next_app, vec![start.bytes().to_vec()]);
    assert_eq!(
        next_app
            .reservations()
            .reservations()
            .next()
            .unwrap()
            .1
            .starts
            .len(),
        2
    );
    drop(verifier);
}

#[test]
fn closed_hold_authority_is_atomic_immutable_and_survives_assignment_rotation_restart() {
    let path = directory();
    let identity = Identity::generate();
    let (mut app, _, _) = funded_application(&identity.public_key(), 2);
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
    while app.height() < funding.final_deadline {
        append(&mut app, vec![]);
    }
    let reservation = app
        .reservations()
        .reservations()
        .next()
        .unwrap()
        .1
        .encode_to_vec();
    let db_path = path.join("jobs.sqlite3");
    let mut journal = dainet_scheduler::Journal::open(&db_path).unwrap();
    let db = rusqlite::Connection::open(&db_path).unwrap();
    db.execute_batch("CREATE TRIGGER fail_assignment_archive BEFORE INSERT ON settlement_closed_assignments BEGIN SELECT RAISE(ABORT,'simulated write failure'); END;").unwrap();
    assert!(journal
        .close_settlement_with_assignment(&funding.intent, app.height(), &reservation, &original)
        .is_err());
    assert!(journal
        .closed_public_reservation(&funding.intent)
        .unwrap()
        .is_none());
    db.execute_batch("DROP TRIGGER fail_assignment_archive")
        .unwrap();
    journal
        .close_settlement_with_assignment(&funding.intent, app.height(), &reservation, &original)
        .unwrap();
    journal
        .close_settlement_with_assignment(&funding.intent, app.height(), &reservation, &original)
        .unwrap();
    assert!(journal
        .close_settlement_with_assignment(
            &funding.intent,
            app.height(),
            &reservation,
            app.assignment()
        )
        .is_err());
    assert!(db
        .execute(
            "UPDATE settlement_closed_assignments SET assignment=X'01'",
            []
        )
        .is_err());
    assert!(db
        .execute("DELETE FROM settlement_closed_assignments", [])
        .is_err());
    drop(db);
    drop(journal);
    let state = SettlementState {
        current: vec![],
        registry: None,
        height: app.height(),
        available: 0,
        sequence: 0,
        policy_enabled: true,
        assignment: app.assignment().clone(),
        reservations: vec![],
        assignments: std::collections::BTreeMap::new(),
    };
    let mut config = Config::system();
    config.data_dir = path.clone();
    assert_eq!(
        historical_assignment(&config, &state, &funding).unwrap(),
        original
    );
    let mut changed = funding;
    changed.provider = Identity::generate().public_key().to_vec();
    assert!(historical_assignment(&config, &state, &changed).is_err());
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn broker_binds_actual_funded_request_and_consumes_it_once_across_restart() {
    broker_retention_case(4);
}
#[test]
fn broker_terminal_retirement_retries_cleanup_and_preserves_cross_profile_ancestry() {
    broker_retention_case(7);
}
#[test]
fn catalog_broker_binds_policy_and_preserves_terminal_ancestry() {
    broker_retention_case(8);
}
fn broker_retention_case(transition: u32) {
    use crate::runtime_registry::{RegistryPin, RegistryTrust};
    use dainet_protocol::runtime::{FundedExecution, Request};
    let provider = Identity::generate();
    let (mut app, execution, _) = funded_application(&provider.public_key(), transition);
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
    let command = Control {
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
                    signature: provider.sign(&control_signing_bytes(&command)).to_vec(),
                    command: Some(command),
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
    let mut header = Header::new(&validators)
        .chain_id(&format!("dainet-{}", hex::encode(&app.genesis_id()[..20])))
        .height(app.height() + 1)
        .time(time)
        .app_hash(app.state_root().try_into().unwrap());
    let block = LightBlock::new_default_with_header(header.clone())
        .generate()
        .unwrap();
    let block = dainet_finality_verifier::ConsensusLightBlock::new(
        block.signed_header,
        block.validators,
        block.next_validators,
        block.provider,
    );
    let genesis: [u8; 32] = app.genesis_id().try_into().unwrap();
    let pin = || RegistryPin {
        rules: if transition >= 7 { transition } else { 5 },
        fingerprint: "42".repeat(32),
        checkpoint: Checkpoint {
            chain_id: block.signed_header.header.chain_id.clone(),
            height: block.height().value(),
            block_hash: block.signed_header.header.hash(),
        },
        genesis,
        policy: original.policy.as_slice().try_into().unwrap(),
        network: "funded-broker-test".into(),
        trust_seconds: 3600,
        maximum_age: 30,
    };
    let evidence = FundedExecution {
        work_policy: if transition == 8 {
            original.policy.clone()
        } else {
            vec![]
        },
        profile_fingerprint: "42".repeat(32),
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
    };
    let request = Request {
        version: 1,
        purpose: 4,
        job_id: "24".repeat(16),
        model_root: format!("blake3:{}", hex::encode(&original.model)),
        prompt: execution.prompt,
        max_tokens: execution.maximum_output_tokens,
        mode: "local".into(),
        device: "cpu".into(),
        certificate: evidence.encode_to_vec(),
        ..Default::default()
    };
    let path = directory();
    let trust = RegistryTrust::new(&path, pin()).unwrap();
    let mut changed_policy = evidence.clone();
    changed_policy.work_policy = vec![90; 32];
    let mut changed_request = request.clone();
    changed_request.certificate = changed_policy.encode_to_vec();
    if transition == 8 {
        let changed = trust.funded_request(&changed_request).unwrap();
        assert!(trust.funded_authority(&changed, time).is_err());
        assert!(trust.admit_funded(&changed, time).is_err());
        changed_policy.work_policy.clear();
        changed_request.certificate = changed_policy.encode_to_vec();
        assert!(trust.funded_request(&changed_request).is_err());
    } else {
        assert!(trust.funded_request(&changed_request).is_err());
    }
    let parsed = trust.funded_request(&request).unwrap();
    assert_eq!(
        trust.funded_authority(&parsed, time).unwrap().id().unwrap(),
        app.registry().unwrap().policy().unwrap().id().unwrap()
    );
    let mut bad = request.clone();
    bad.prompt.push('!');
    let changed = trust.funded_request(&bad).unwrap();
    assert!(trust.funded_authority(&changed, time).is_err());
    assert!(trust.admit_funded(&changed, time).is_err());
    // This checks proof and journal integration only. No worker is launched;
    // serve() separately requires the original model certificate and installation.
    trust.admit_funded(&parsed, time).unwrap();
    drop(trust);
    let trust = RegistryTrust::new(&path, pin()).unwrap();
    bad = request.clone();
    bad.job_id = "25".repeat(16);
    assert!(trust
        .admit_funded(&trust.funded_request(&bad).unwrap(), time)
        .is_err());
    let mut replacement_pin = pin();
    replacement_pin.fingerprint = "43".repeat(32);
    let replacement = RegistryTrust::new(&path, replacement_pin).unwrap();
    let mut evidence = evidence;
    evidence.profile_fingerprint = "43".repeat(32);
    bad.certificate = evidence.encode_to_vec();
    let repinned = replacement.funded_request(&bad).unwrap();
    assert!(replacement.funded_authority(&repinned, time).is_ok());
    assert!(replacement.admit_funded(&repinned, time).is_err());
    if transition >= 7 {
        use dainet_protocol::runtime::{RegistryUpdate, WorkRetirementProof};
        let hints = trust
            .retirement_hints(&serde_json::to_vec(&block).unwrap(), time)
            .unwrap();
        assert_eq!(hints.len(), 1);
        assert_eq!(hints[0].intent, hex::encode(&funding.intent));
        let namespace = path.join("execution-history").join(hex::encode(genesis));
        let mut key = funding.intent.clone();
        key.extend_from_slice(&line.work_id);
        let marker = namespace.join(hex::encode(blake3::derive_key(
            "dainet/broker-runtime-tombstone/v1",
            &key,
        )));
        let saved_marker = fs::read(&marker).unwrap();
        let mut at = time;
        let mut last = None;
        while app.height() < funding.final_deadline {
            append(&mut app, vec![]);
            at = (at + Duration::from_secs(1)).unwrap();
            header = header
                .next()
                .time(at)
                .app_hash(app.state_root().try_into().unwrap());
            let next = LightBlock::new_default_with_header(header.clone())
                .generate()
                .unwrap();
            let next = dainet_finality_verifier::ConsensusLightBlock::new(
                next.signed_header,
                next.validators,
                next.next_validators,
                next.provider,
            );
            let bytes = serde_json::to_vec(&next).unwrap();
            let mut update = RegistryUpdate {
                profile_fingerprint: pin().fingerprint,
                checkpoint: serde_json::to_vec(&block).unwrap(),
                primary: vec![bytes.clone()],
                witness: vec![bytes],
                assignment: app.inclusion_proof(4, &app.assignment().policy).unwrap(),
                policy: app.inclusion_proof(3, &app.assignment().policy).unwrap(),
                registry: app
                    .inclusion_proof(6, &app.assignment().registry_policy)
                    .unwrap(),
                catalog: if transition == 8 {
                    app.inclusion_proof(7, app.genesis_id()).unwrap()
                } else {
                    vec![]
                },
                catalog_slots: if transition == 8 {
                    app.reservations()
                        .current_assignments()
                        .map(|a| dainet_protocol::runtime::RegistrySlotProofs {
                            assignment: app.inclusion_proof(4, &a.policy).unwrap(),
                            policy: app.inclusion_proof(3, &a.policy).unwrap(),
                            registry: app.inclusion_proof(6, &a.registry_policy).unwrap(),
                        })
                        .collect()
                } else {
                    vec![]
                },
                retirements: vec![WorkRetirementProof {
                    intent: funding.intent.clone(),
                    reservation: app.state_proof(2, &funding.intent).unwrap(),
                }],
            };
            if app.height() == funding.final_deadline {
                let mut jobs = dainet_scheduler::Journal::open(&path.join("jobs.sqlite3")).unwrap();
                jobs.enable_scoped_retention(&genesis, &provider).unwrap();
                jobs.register_scoped_settlement(&funding, app.height())
                    .unwrap();
                let terminal = app
                    .reservations()
                    .reservations()
                    .find(|(intent, _)| *intent == &funding.intent)
                    .unwrap()
                    .1;
                jobs.close_settlement_with_assignment(
                    &funding.intent,
                    app.height(),
                    &terminal.encode_to_vec(),
                    &original,
                )
                .unwrap();
                jobs.retain_terminal_proof_for_rules(
                    transition,
                    &provider,
                    dainet_scheduler::TerminalEvidence {
                        genesis: &genesis,
                        height: app.height(),
                        root: &app.state_root().try_into().unwrap(),
                        intent: &funding.intent.as_slice().try_into().unwrap(),
                        proof: &update.retirements[0].reservation,
                    },
                )
                .unwrap();
                assert_eq!(
                    jobs.closed_public_reservations().unwrap(),
                    vec![terminal.encode_to_vec()]
                );
                assert!(!jobs
                    .terminal_watch_complete(
                        &funding.intent.as_slice().try_into().unwrap(),
                        app.height()
                    )
                    .unwrap());
                assert!(jobs
                    .terminal_watch_complete(
                        &funding.intent.as_slice().try_into().unwrap(),
                        app.height() + 65
                    )
                    .unwrap());
                // Simulate an interrupted external cleanup. The signed outbox
                // must survive after authorization retirement has committed.
                fs::write(&marker, b"incomplete marker").unwrap();
                assert!(trust.update(&update.encode_to_vec(), at).is_err());
                assert!(namespace.join("floor.json").exists());
                assert!(trust
                    .retirement_hints(&update.checkpoint, at)
                    .unwrap()
                    .is_empty());
                fs::write(&marker, &saved_marker).unwrap();
                update.retirements.clear();
            }
            trust.update(&update.encode_to_vec(), at).unwrap();
            last = Some(update);
        }
        assert!(!marker.exists());
        // The old independently opened profile still sees a valid old funded
        // proof, but cannot prove the newly persisted global descendant floor.
        assert!(replacement.funded_authority(&repinned, time).is_ok());
        assert!(replacement.admit_funded(&repinned, time).is_err());
        let restored = RegistryTrust::new(&path, pin()).unwrap();
        restored.update(&last.unwrap().encode_to_vec(), at).unwrap();
        assert!(!marker.exists());
    }
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn funded_local_hints_cannot_supply_authority_or_impersonate_executor() {
    use dainet_protocol::runtime::{FundedExecution, Request};
    let local = Identity::generate().public_key();
    let fingerprint = "42".repeat(32);
    let hint = FundedExecution {
        profile_fingerprint: fingerprint.clone(),
        payer: Identity::generate().public_key().to_vec(),
        intent: vec![7; 32],
        executor: local.to_vec(),
        work_id: vec![8; 32],
        start_nonce: vec![9; 32],
        role: 1,
        runtime: dainet_reference_execution::runtime_root().to_vec(),
        suite: dainet_reference_execution::suite_root().to_vec(),
        ..Default::default()
    };
    let request = Request {
        version: 1,
        purpose: 4,
        mode: "local".into(),
        device: "cpu".into(),
        prompt: "funded".into(),
        max_tokens: 2,
        model_root: format!("blake3:{}", "03".repeat(32)),
        certificate: hint.encode_to_vec(),
        ..Default::default()
    };
    assert_eq!(funded_hint(&request, &fingerprint, local).unwrap(), hint);
    for field in 0..12 {
        let mut bad = hint.clone();
        match field {
            0 => bad.checkpoint = vec![1],
            1 => bad.account_proof = vec![1],
            2 => bad.reservation_proof = vec![1],
            3 => bad.assignment_proof = vec![1],
            4 => bad.policy_proof = vec![1],
            5 => bad.registry_proof = vec![1],
            6 => bad.model_certificate = vec![1],
            7 => bad.executor = Identity::generate().public_key().to_vec(),
            8 => bad.profile_fingerprint = "43".repeat(32),
            9 => bad.runtime[0] ^= 1,
            10 => bad.role = 0,
            _ => {
                bad.work_id.pop();
            }
        }
        let mut changed = request.clone();
        changed.certificate = bad.encode_to_vec();
        assert!(funded_hint(&changed, &fingerprint, local).is_err());
    }
    let mut changed = request.clone();
    changed.certificate.push(0);
    assert!(funded_hint(&changed, &fingerprint, local).is_err());
    changed = request;
    changed.mode = "community".into();
    assert!(funded_hint(&changed, &fingerprint, local).is_err());
}

#[test]
fn scheduler_archives_terminal_scopes_without_losing_pending_work_or_reopening_retired_writes() {
    scheduler_retention_case(7);
}
#[test]
fn catalog_scheduler_retention_preserves_pending_work_and_signed_archive_recovery() {
    scheduler_retention_case(8);
}
fn scheduler_retention_case(rules: u32) {
    // Real rules-7 Merkle absence proofs with storage-only request fixtures.
    // These scopes were never funded or executed; the outcomes are not balances.
    let owner = Identity::generate();
    let (mut app, _, _) = funded_application(&owner.public_key(), rules);
    let template = app
        .reservations()
        .reservations()
        .next()
        .unwrap()
        .1
        .funding
        .clone()
        .unwrap();
    while app.height() <= template.final_deadline + 65 {
        append(&mut app, vec![]);
    }
    let genesis: [u8; 32] = app.genesis_id().try_into().unwrap();
    let root: [u8; 32] = app.state_root().try_into().unwrap();
    let path = directory();
    let journal_path = path.join("jobs.sqlite3");
    let mut jobs = dainet_scheduler::Journal::open(&journal_path).unwrap();
    jobs.enable_scoped_retention(&genesis, &owner).unwrap();
    let mut scopes = Vec::new();
    for n in 1_u64..=300 {
        let mut funding = template.clone();
        funding.sequence = n;
        funding.intent = scoped_intent(&funding).unwrap();
        for role in &mut funding.lines {
            let line = role.terms.as_mut().unwrap();
            line.work_id = scoped_work_id(&funding.intent, role.role, &line.payee).unwrap();
        }
        // Sequence 1 otherwise repeats the genuinely funded template.
        if funding.intent == template.intent {
            funding.sequence = 1001;
            funding.intent = scoped_intent(&funding).unwrap();
            for role in &mut funding.lines {
                let line = role.terms.as_mut().unwrap();
                line.work_id = scoped_work_id(&funding.intent, role.role, &line.payee).unwrap();
            }
        }
        scopes.push(funding);
    }
    scopes.sort_by(|a, b| a.intent.cmp(&b.intent));
    let pending = &scopes[0];
    let running = &scopes[1];
    for (index, funding) in scopes.iter().enumerate() {
        jobs.approve_public_request(
            &funding.intent,
            b"storage plan",
            b"storage request",
            &funding.encode_to_vec(),
        )
        .unwrap();
        if index != 0 {
            jobs.finish_public_request(&funding.intent, b"storage-only completed outcome")
                .unwrap();
        }
        let proof = app.absence_proof(2, &funding.intent).unwrap();
        jobs.retain_terminal_proof_for_rules(
            rules,
            &owner,
            dainet_scheduler::TerminalEvidence {
                genesis: &genesis,
                height: app.height(),
                root: &root,
                intent: &funding.intent.as_slice().try_into().unwrap(),
                proof: &proof,
            },
        )
        .unwrap();
    }
    jobs.enqueue_dispatch(&running.payer, &running.intent, b"storage dispatch", 1)
        .unwrap();
    jobs.claim_dispatch().unwrap().unwrap();
    let mut stale = dainet_scheduler::Journal::open(&journal_path).unwrap();
    assert_eq!(
        jobs.archive_terminal_settlements(&owner, &genesis, app.height())
            .unwrap(),
        32
    );
    assert_eq!(
        jobs.archive_terminal_settlements(&owner, &genesis, app.height())
            .unwrap(),
        10
    );
    assert_eq!(
        jobs.archive_terminal_settlements(&owner, &genesis, app.height())
            .unwrap(),
        0
    );
    assert!(jobs
        .public_request(&pending.intent)
        .unwrap()
        .outcome
        .is_empty());
    assert!(jobs.public_request(&running.intent).is_ok());
    assert!(!jobs
        .terminal_watch_complete(&pending.intent.as_slice().try_into().unwrap(), app.height())
        .unwrap());
    let archived = &scopes[2];
    assert!(jobs.public_request(&archived.intent).is_err());
    assert!(stale
        .approve_public_request(
            &archived.intent,
            b"storage plan",
            b"storage request",
            &archived.encode_to_vec()
        )
        .is_err());
    assert!(stale
        .enqueue_dispatch(&archived.payer, &archived.intent, b"storage dispatch", 2)
        .is_err());
    assert!(stale
        .stage_provider_completion(
            &archived.intent,
            &dainet_protocol::settlement::ProviderCompletion {
                result_transaction: vec![1],
                evidence_artifact: vec![2]
            },
            2
        )
        .is_err());
    assert!(stale
        .register_scoped_settlement(archived, app.height() - 1)
        .is_err());
    assert!(stale
        .enable_scoped_retention(&genesis, &Identity::generate())
        .is_err());
    let mut next = archived.clone();
    next.provider_deadline = app.height() + 10;
    next.review_deadline = app.height() + 20;
    next.final_deadline = app.height() + 30;
    next.intent = scoped_intent(&next).unwrap();
    for role in &mut next.lines {
        let line = role.terms.as_mut().unwrap();
        line.work_id = scoped_work_id(&next.intent, role.role, &line.payee).unwrap();
    }
    stale
        .approve_public_request(
            &next.intent,
            b"new plan",
            b"new request",
            &next.encode_to_vec(),
        )
        .unwrap();
    let invalid = [0_u8; 32];
    assert!(stale
        .retain_terminal_proof_for_rules(
            rules,
            &owner,
            dainet_scheduler::TerminalEvidence {
                genesis: &genesis,
                height: app.height(),
                root: &invalid,
                intent: &next.intent.as_slice().try_into().unwrap(),
                proof: &app.absence_proof(2, &next.intent).unwrap()
            }
        )
        .is_err());
    drop(jobs);
    drop(stale);
    let mut jobs = dainet_scheduler::Journal::open(&journal_path).unwrap();
    let mut archive = Vec::new();
    let summary = jobs
        .export_settlement_archives(&genesis, &owner.public_key(), &mut archive)
        .unwrap();
    assert_eq!(summary.records, 32);
    let verified = dainet_scheduler::verify_settlement_archive(
        &mut archive.as_slice(),
        &genesis,
        &owner.public_key(),
    )
    .unwrap();
    assert_eq!(verified.checksum, summary.checksum);
    assert!(dainet_scheduler::verify_settlement_archive(
        &mut archive.as_slice(),
        &genesis,
        &Identity::generate().public_key()
    )
    .is_err());
    assert!(dainet_scheduler::verify_settlement_archive(
        &mut archive.as_slice(),
        &[99; 32],
        &owner.public_key()
    )
    .is_err());
    let mut damaged = archive.clone();
    *damaged.last_mut().unwrap() ^= 1;
    assert!(dainet_scheduler::verify_settlement_archive(
        &mut damaged.as_slice(),
        &genesis,
        &owner.public_key()
    )
    .is_err());
    archive.push(0);
    assert!(dainet_scheduler::verify_settlement_archive(
        &mut archive.as_slice(),
        &genesis,
        &owner.public_key()
    )
    .is_err());
    drop(jobs);
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn equivalent_quorum_rules_keep_historical_signing_and_management_scope() {
    first_contact_case(6);
}

#[test]
fn scoped_rules_keep_historical_signing_and_management_scope() {
    first_contact_case(7);
}
