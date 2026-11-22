//! Actual application proofs with signed synthetic headers; not live/public evidence.
use dainet_finality_verifier::{
    journal::DurableVerifier,
    reference::{ReferenceProofs, ReferenceQuery},
    reference_funding::{FundingAuthorization, FundingProofs},
    Checkpoint, ConsensusLightBlock, TrustPolicy,
};
use dainet_governance::{proposal_id, transaction_signing_bytes, wire as g};
use dainet_identity::Identity;
use dainet_public_application::{
    reference::{Application, Genesis},
    OrderedBlock, Transaction,
};
use dainet_settlement::{
    reference_funding::*,
    wire::{Allocation, Line},
};
use prost::Message;
use std::{fs, os::unix::fs::PermissionsExt, time::Duration};
use tendermint::Time;
use tendermint_testgen::{Generator, Header, LightBlock, Validator};
fn time(n: i64) -> Time {
    Time::from_unix_timestamp(n, 0).unwrap()
}

fn scope_funding_v3(funding: &mut Funding) {
    funding.version = 3;
    funding.intent = scoped_intent(funding).unwrap();
    for role in &mut funding.lines {
        let line = role.terms.as_mut().unwrap();
        line.work_id = scoped_work_id(&funding.intent, role.role, &line.payee).unwrap();
    }
}

#[test]
fn absence_authenticates_zero_accounts_and_rejects_omitted_or_mixed_neighbors() {
    use dainet_public_application::reference::proof;
    #[derive(Clone, PartialEq, Message)]
    struct WireAbsence {
        #[prost(uint32, tag = "1")]
        version: u32,
        #[prost(uint32, tag = "2")]
        kind: u32,
        #[prost(bytes = "vec", tag = "3")]
        key: Vec<u8>,
        #[prost(bytes = "vec", optional, tag = "4")]
        left: Option<Vec<u8>>,
        #[prost(bytes = "vec", optional, tag = "5")]
        right: Option<Vec<u8>>,
    }
    let (app, query, _, _) = setup(4);
    let root: [u8; 32] = app.state_root().try_into().unwrap();
    for kind in [1, 2] {
        for key in [[0; 32], [255; 32], Identity::generate().public_key()] {
            let bytes = app.absence_proof(kind, &key).unwrap();
            proof::verify_absence_for_rules(
                &bytes,
                &query.application_genesis,
                app.height(),
                &root,
                kind,
                &key,
                3,
            )
            .unwrap();
            if kind == 1 {
                let zero = proof::verify_account_for_rules(
                    &bytes,
                    &query.application_genesis,
                    app.height(),
                    &root,
                    &key,
                    3,
                )
                .unwrap();
                assert_eq!((zero.available, zero.sequence), (0, 0));
                assert!(app.reservations().account(&key).is_none());
            }
            assert!(proof::verify_absence_for_rules(
                &bytes,
                &query.application_genesis,
                app.height() + 1,
                &root,
                kind,
                &key,
                3
            )
            .is_err());
            assert!(proof::verify_absence_for_rules(
                &bytes,
                &[9; 32],
                app.height(),
                &root,
                kind,
                &key,
                3
            )
            .is_err());
            assert!(proof::verify_absence_for_rules(
                &bytes,
                &query.application_genesis,
                app.height(),
                &[9; 32],
                kind,
                &key,
                3
            )
            .is_err());
        }
    }
    assert!(app.absence_proof(1, &query.payer).is_err());
    assert!(app.absence_proof(2, &query.intent).is_err());
    let bytes = app.absence_proof(1, &[255; 32]).unwrap();
    let original = WireAbsence::decode(bytes.as_slice()).unwrap();
    for change in 0..5 {
        let mut bad = original.clone();
        match change {
            0 => std::mem::swap(&mut bad.left, &mut bad.right),
            1 => bad.left = None,
            2 => bad.right = None,
            3 => bad.key = query.payer.to_vec(),
            _ => {
                bad.left = Some(
                    app.inclusion_proof(1, &app.reservations().accounts().next().unwrap().key)
                        .unwrap(),
                )
            }
        }
        assert!(proof::verify_absence_for_rules(
            &bad.encode_to_vec(),
            &query.application_genesis,
            app.height(),
            &root,
            1,
            &bad.key,
            3
        )
        .is_err());
    }
    app.reservations().check_conservation().unwrap();
}
fn setup(version: u32) -> (Application, ReferenceQuery, Identity, Funding) {
    setup_runtime(version, 0)
}
fn setup_runtime(
    version: u32,
    runtime_role: u32,
) -> (Application, ReferenceQuery, Identity, Funding) {
    let (app, query, key, funding, _) = setup_service(version, runtime_role, false);
    (app, query, key, funding)
}
struct TransferFixture {
    custody: Option<dainet_settlement::custody_work::CustodyJob>,
    job: dainet_settlement::service_work::TransferJob,
    model: dainet_store::manifest::Manifest,
    manifest: Vec<u8>,
    certificate: Vec<u8>,
    revocation: Vec<u8>,
    payer: Identity,
    reviewers: Vec<Identity>,
    adjudicators: Vec<Identity>,
}
fn transfer_content(
    payer: &Identity,
    voters: &[Identity],
    description: &dainet_registry::governed::GovernedPolicy,
) -> (dainet_store::manifest::Manifest, Vec<u8>, Vec<u8>, Vec<u8>) {
    use dainet_store::manifest::{hash, merkle, Artifact, Chunk, Manifest};
    let chunk = Chunk {
        hash: hash("dainet/chunk/v1", b"x"),
        size: 1,
    };
    let model = Manifest {
        version: 1,
        name: "transfer-auth-fixture".into(),
        model_version: "1".into(),
        source: "generated security fixture".into(),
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
        tested_compatibility: "synthetic admission for authorization tests; not ML validation"
            .into(),
        validation_suite: "store-v1".into(),
        chunk_size: 4096,
        artifacts: vec![Artifact {
            path: "fixture.safetensors".into(),
            hash: hash("dainet/artifact/v1", b"x"),
            size: 1,
            chunks: vec![chunk.clone()],
        }],
        merkle_root: merkle(&[chunk]).unwrap(),
        total_size: 1,
        proposer: payer.public_key().to_vec(),
        remote_code: false,
        weight_format: "safetensors".into(),
    };
    let manifest = model.clone().sign(payer).unwrap();
    let policy = description.policy().unwrap();
    let mut records =
        vec![dainet_registry::sign(payer, &policy, &model, 1, 1, 100, "proposal-v1").unwrap()];
    for key in voters.iter().take(3) {
        records.push(
            dainet_registry::sign(
                key,
                &policy,
                &model,
                2,
                1,
                100,
                "tiny-gpt2-greedy-v1:3,3,3,3",
            )
            .unwrap(),
        );
    }
    let certificate = dainet_registry::Bundle { records }.encode_to_vec();
    let revocation =
        dainet_registry::sign(&voters[0], &policy, &model, 4, 2, 101, "owner-revoked-v1").unwrap();
    (model, manifest, certificate, revocation)
}
fn setup_service(
    version: u32,
    runtime_role: u32,
    transfer: bool,
) -> (
    Application,
    ReferenceQuery,
    Identity,
    Funding,
    Option<TransferFixture>,
) {
    setup_service_kind(version, runtime_role, u32::from(transfer))
}
fn setup_service_kind(
    version: u32,
    runtime_role: u32,
    service: u32,
) -> (
    Application,
    ReferenceQuery,
    Identity,
    Funding,
    Option<TransferFixture>,
) {
    let transfer = service > 0;
    let mut voters: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
    voters.sort_by_key(Identity::public_key);
    let payer = Identity::generate();
    let provider = Identity::generate();
    let mut adjudicator_keys: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
    adjudicator_keys.sort_by_key(Identity::public_key);
    let adjudicators: Vec<_> = adjudicator_keys
        .iter()
        .map(|k| k.public_key().to_vec())
        .collect();
    let registry = (version >= 6).then(|| {
        dainet_registry::governed::GovernedPolicy::from_policy(&dainet_registry::Policy {
            network: "registry-client-test".into(),
            proposers: vec![payer.node_id()],
            validators: voters.iter().map(Identity::node_id).collect(),
            quorum: 3,
            allow_validation: false,
        })
        .unwrap()
    });
    let transfer_content =
        transfer.then(|| transfer_content(&payer, &voters, registry.as_ref().unwrap()));
    let a = Assignment {
        genesis: vec![1; 32],
        policy: vec![2; 32],
        epoch: 1,
        model: transfer_content
            .as_ref()
            .map(|(model, _, _, _)| hex::decode(&model.id().unwrap()[7..]).unwrap())
            .unwrap_or_else(|| vec![3; 32]),
        runtime: if service == 2 {
            dainet_settlement::custody_work::custody_runtime().to_vec()
        } else if transfer {
            dainet_settlement::service_work::transfer_runtime().to_vec()
        } else {
            vec![4; 32]
        },
        suite: if service == 2 {
            dainet_settlement::custody_work::custody_suite().to_vec()
        } else if transfer {
            dainet_settlement::service_work::transfer_suite().to_vec()
        } else {
            vec![5; 32]
        },
        reviewers: voters.iter().map(|k| k.public_key().to_vec()).collect(),
        adjudicators,
        challenge_blocks: 2,
        maximum_lifetime_blocks: 100,
        registry_policy: registry
            .as_ref()
            .map(|p| p.digest().unwrap())
            .unwrap_or_default(),
    };
    let genesis = Genesis {
        registry,
        version,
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
                .map(|(i, k)| g::Member {
                    operator: vec![i as u8 + 1; 32],
                    key: k.public_key().to_vec(),
                })
                .collect(),
        }),
        reservations: Some(ReservationGenesis {
            version: match version {
                9 => 8,
                8 => 7,
                7 => 6,
                6 => 5,
                3 => 2,
                4 => 3,
                5 => 4,
                _ => 1,
            },
            assignment: Some(a),
            allocations: vec![Allocation {
                account: payer.public_key().to_vec(),
                amount: 100,
            }],
        }),
    }
    .encode_to_vec();
    let mut app = Application::from_genesis(&genesis).unwrap();
    let command = |app: &Application, i: usize, action: g::command::Action| g::Command {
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
    let signed = |cmd: g::Command, i: usize| {
        Transaction {
            kind: 1,
            payload: g::Transaction {
                signature: voters[i].sign(&transaction_signing_bytes(&cmd)).to_vec(),
                command: Some(cmd),
                candidate_consent: vec![],
            }
            .encode_to_vec(),
        }
        .encode_to_vec()
    };
    let append = |app: &mut Application, transactions| {
        app.apply_ordered_block(
            &OrderedBlock {
                height: app.height() + 1,
                transactions,
            }
            .encode_to_vec(),
        )
        .unwrap()
    };
    let proposal = command(
        &app,
        0,
        g::command::Action::Propose(g::Proposal {
            change: Some(g::proposal::Change::WorkPolicy(g::WorkPolicyApproval {
                policy_id: vec![2; 32],
                revision: 1,
                specification_root: app.assignment().id().unwrap(),
                enabled: true,
            })),
        }),
    );
    let id = proposal_id(&proposal);
    append(&mut app, vec![signed(proposal, 0)]);
    let votes = (0..3)
        .map(|i| {
            signed(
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
    let a = app.assignment();
    let mut lines = Vec::new();
    for (role, keys) in [
        (1, vec![provider.public_key().to_vec()]),
        (2, a.reviewers.clone()),
        (3, a.adjudicators.clone()),
    ] {
        for payee in keys {
            lines.push(RoleLine {
                role,
                terms: Some(Line {
                    work_id: vec![lines.len() as u8 + 1; 32],
                    payee,
                    policy: a.policy.clone(),
                    job_commitment: vec![6; 32],
                    maximum_units: 1,
                    price_numerator: 2,
                    price_denominator: 1,
                }),
            });
        }
    }
    let mut funding = Funding {
        version: if version >= 4 { 2 } else { 1 },
        genesis: a.genesis.clone(),
        payer: payer.public_key().to_vec(),
        sequence: 1,
        intent: vec![7; 32],
        assignment: a.id().unwrap(),
        job: vec![6; 32],
        provider: provider.public_key().to_vec(),
        lines,
        maximum_debit: 18,
        provider_deadline: if runtime_role > 0 { 35 } else { 15 },
        review_deadline: if runtime_role > 0 { 45 } else { 25 },
        final_deadline: if runtime_role > 0 { 55 } else { 35 },
        reservation_genesis: app.reservations().genesis_id().to_vec(),
    };
    let transfer_job = transfer.then(|| dainet_settlement::service_work::TransferJob {
        version: 1,
        genesis: a.genesis.clone(),
        reservation_genesis: app.reservations().genesis_id().to_vec(),
        assignment: a.id().unwrap(),
        model: a.model.clone(),
        payer: payer.public_key().to_vec(),
        provider: provider.public_key().to_vec(),
        recipient: payer.public_key().to_vec(),
        request_nonce: vec![44; 32],
        chunks: vec![dainet_settlement::service_work::TransferChunk {
            digest: blake3::derive_key("dainet/chunk/v1", b"x").to_vec(),
            bytes: 1,
        }],
    });
    let custody = (service == 2).then(|| {
        let t = transfer_job.as_ref().unwrap();
        dainet_settlement::custody_work::CustodyJob {
            version: 1,
            genesis: t.genesis.clone(),
            reservation_genesis: t.reservation_genesis.clone(),
            assignment: t.assignment.clone(),
            model: t.model.clone(),
            payer: t.payer.clone(),
            provider: t.provider.clone(),
            request_nonce: t.request_nonce.clone(),
            chunks: t.chunks.clone(),
            lease_seconds: 30,
            response_seconds: 15,
        }
    });
    if let Some(job) = &transfer_job {
        funding.job = custody
            .as_ref()
            .map_or_else(|| job.commitment(), |job| job.commitment())
            .unwrap()
            .to_vec();
        if let Some(job) = &custody {
            let line = funding.lines[0].terms.as_mut().unwrap();
            line.maximum_units = job.units().unwrap();
            line.price_denominator = line.maximum_units;
        }
        for line in &mut funding.lines {
            line.terms.as_mut().unwrap().job_commitment = funding.job.clone();
        }
    }
    if version == 9 && service > 0 && runtime_role == 0 {
        // A second delayed governance publication advances five extra heights.
        funding.provider_deadline += 10;
        funding.review_deadline += 10;
        funding.final_deadline += 10;
    }
    if version >= 8 {
        scope_funding_v3(&mut funding);
    }
    let original_funding = funding.clone();
    let provider_result = custody
        .as_ref()
        .map(|job| {
            dainet_settlement::custody_work::CustodyOffer {
                version: 1,
                job: job.commitment().unwrap().to_vec(),
                intent: funding.intent.clone(),
                work_id: funding.lines[0].terms.as_ref().unwrap().work_id.clone(),
                start_nonce: vec![55; 32],
            }
            .commitment()
            .unwrap()
            .to_vec()
        })
        .unwrap_or_else(|| vec![66; 32]);
    let tx = SignedFunding {
        signature: payer.sign(&signing_bytes(&funding)).to_vec(),
        funding: Some(funding),
    };
    let mut transactions = vec![Transaction {
        kind: 2,
        payload: if version >= 3 {
            Operation {
                action: Some(operation::Action::Fund(tx.encode_to_vec())),
            }
            .encode_to_vec()
        } else {
            tx.encode_to_vec()
        },
    }
    .encode_to_vec()];
    if version >= 3 && (!transfer || runtime_role > 0) {
        for (sequence, action) in [(1, 1), (2, 3)] {
            if runtime_role == 1 && action == 3 {
                continue;
            }
            let c = Control {
                genesis: app.reservations().genesis_id().to_vec(),
                issuer: provider.public_key().to_vec(),
                sequence: sequence
                    + if version >= 8 {
                        (app.height() + 1) * 128
                    } else {
                        0
                    },
                intent: original_funding.intent.clone(),
                action,
                work_id: original_funding.lines[0]
                    .terms
                    .as_ref()
                    .unwrap()
                    .work_id
                    .clone(),
                nonce: vec![55; 32],
                result: if action == 3 {
                    provider_result.clone()
                } else {
                    vec![]
                },
            };
            transactions.push(
                Transaction {
                    kind: 2,
                    payload: Operation {
                        action: Some(operation::Action::Control(SignedControl {
                            signature: provider.sign(&control_signing_bytes(&c)).to_vec(),
                            command: Some(c),
                        })),
                    }
                    .encode_to_vec(),
                }
                .encode_to_vec(),
            );
        }
    }
    assert!(append(&mut app, transactions)
        .iter()
        .all(|r| *r == dainet_public_application::Outcome::Accepted));
    if runtime_role >= 2 {
        let control = |app: &Application, signer: &Identity, action, work_id, nonce, result| {
            let command = Control {
                genesis: app.reservations().genesis_id().to_vec(),
                issuer: signer.public_key().to_vec(),
                sequence: app
                    .reservations()
                    .account(&signer.public_key())
                    .unwrap()
                    .sequence
                    + 1,
                intent: original_funding.intent.clone(),
                action,
                work_id,
                nonce,
                result,
            };
            Transaction {
                kind: 2,
                payload: Operation {
                    action: Some(operation::Action::Control(SignedControl {
                        signature: signer.sign(&control_signing_bytes(&command)).to_vec(),
                        command: Some(command),
                    })),
                }
                .encode_to_vec(),
            }
            .encode_to_vec()
        };
        let line = |key: &[u8]| {
            original_funding
                .lines
                .iter()
                .filter_map(|l| l.terms.as_ref())
                .find(|l| l.payee == key)
                .unwrap()
        };
        let starts = voters
            .iter()
            .map(|key| {
                control(
                    &app,
                    key,
                    1,
                    line(&key.public_key()).work_id.clone(),
                    vec![88; 32],
                    vec![],
                )
            })
            .collect();
        assert!(append(&mut app, starts)
            .iter()
            .all(|r| *r == dainet_public_application::Outcome::Accepted));
        if runtime_role == 3 {
            let decision = Decision {
                version: 1,
                phase: 1,
                genesis: app.reservations().genesis_id().to_vec(),
                intent: original_funding.intent.clone(),
                assignment: original_funding.assignment.clone(),
                assignment_epoch: 1,
                job: original_funding.job.clone(),
                suite: app.assignment().suite.clone(),
                provider_work_id: original_funding.lines[0]
                    .terms
                    .as_ref()
                    .unwrap()
                    .work_id
                    .clone(),
                provider_start_nonce: vec![55; 32],
                provider_result: provider_result.clone(),
                expected_result: provider_result.clone(),
                accepted: true,
                provider_units: custody.as_ref().map_or(1, |j| j.units().unwrap()),
                challenge: vec![],
            };
            let votes = voters
                .iter()
                .take(3)
                .map(|key| {
                    let work_id = line(&key.public_key()).work_id.clone();
                    let nonce = vec![88; 32];
                    DecisionVote {
                        key: key.public_key().to_vec(),
                        signature: key
                            .sign(&decision_vote_signing_bytes(&decision, &work_id, &nonce))
                            .to_vec(),
                        work_id,
                        start_nonce: nonce,
                    }
                })
                .collect();
            let mut txs = vec![
                Transaction {
                    kind: 2,
                    payload: Operation {
                        action: Some(operation::Action::Review(DecisionCertificate {
                            decision: Some(decision),
                            votes,
                        })),
                    }
                    .encode_to_vec(),
                }
                .encode_to_vec(),
                control(&app, &payer, 4, vec![], vec![], vec![77; 32]),
            ];
            txs.extend(adjudicator_keys.iter().map(|key| {
                control(
                    &app,
                    key,
                    1,
                    line(&key.public_key()).work_id.clone(),
                    vec![99; 32],
                    vec![],
                )
            }));
            assert!(append(&mut app, txs)
                .iter()
                .all(|r| *r == dainet_public_application::Outcome::Accepted));
        }
    }
    if version >= 5 {
        let mut replacement = app.assignment().clone();
        let registry = app.registry().cloned().map(|mut registry| {
            registry.validators = (0..4)
                .map(|_| Identity::generate().public_key().to_vec())
                .collect();
            registry.validators.sort();
            registry.quorum = 2;
            replacement.registry_policy = registry.digest().unwrap();
            registry
        });
        replacement.epoch += 1;
        replacement.model = vec![91; 32];
        replacement.suite = vec![92; 32];
        replacement.reviewers = (0..4)
            .map(|_| Identity::generate().public_key().to_vec())
            .collect();
        replacement.reviewers.sort();
        let proposal = command(
            &app,
            0,
            g::command::Action::Propose(g::Proposal {
                change: Some(g::proposal::Change::WorkPolicy(g::WorkPolicyApproval {
                    policy_id: replacement.policy.clone(),
                    revision: 2,
                    specification_root: replacement.id().unwrap(),
                    enabled: true,
                })),
            }),
        );
        let id = proposal_id(&proposal);
        assert_eq!(
            append(&mut app, vec![signed(proposal, 0)]),
            vec![dainet_public_application::Outcome::Accepted]
        );
        let votes = (0..3)
            .map(|i| {
                signed(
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
        assert_eq!(
            append(
                &mut app,
                vec![Transaction {
                    kind: 3,
                    payload: replacement.encode_to_vec()
                }
                .encode_to_vec()]
            ),
            vec![dainet_public_application::Outcome::Accepted]
        );
        if let Some(registry) = registry {
            assert!(!app.policy_admits_new_work());
            assert_eq!(
                append(
                    &mut app,
                    vec![Transaction {
                        kind: 4,
                        payload: registry.encode_to_vec()
                    }
                    .encode_to_vec()]
                ),
                vec![dainet_public_application::Outcome::Accepted]
            );
        }
    }
    if runtime_role > 0 {
        let proposal = command(
            &app,
            0,
            g::command::Action::Propose(g::Proposal {
                change: Some(g::proposal::Change::WorkPolicy(g::WorkPolicyApproval {
                    policy_id: app.assignment().policy.clone(),
                    revision: 3,
                    specification_root: app.assignment().id().unwrap(),
                    enabled: false,
                })),
            }),
        );
        let id = proposal_id(&proposal);
        append(&mut app, vec![signed(proposal, 0)]);
        let votes = (0..3)
            .map(|i| {
                signed(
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
        assert!(!app.policy_admits_new_work());
    }
    if version == 9 && runtime_role == 0 {
        let mut second = app.assignment().clone();
        second.policy = vec![80; 32];
        second.epoch = 1;
        second.model = vec![81; 32];
        second.runtime = vec![82; 32];
        second.suite = vec![83; 32];
        let proposal = command(
            &app,
            0,
            g::command::Action::Propose(g::Proposal {
                change: Some(g::proposal::Change::WorkPolicy(g::WorkPolicyApproval {
                    policy_id: second.policy.clone(),
                    revision: 1,
                    specification_root: second.id().unwrap(),
                    enabled: true,
                })),
            }),
        );
        let id = proposal_id(&proposal);
        assert_eq!(
            append(&mut app, vec![signed(proposal, 0)]),
            vec![dainet_public_application::Outcome::Accepted]
        );
        let activation = app
            .governance()
            .proposals()
            .find(|p| p.id == id)
            .unwrap()
            .activation;
        let votes = (0..3)
            .map(|i| {
                signed(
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
        assert_eq!(
            append(&mut app, votes),
            vec![dainet_public_application::Outcome::Accepted; 3]
        );
        while app.height() < activation {
            append(&mut app, vec![]);
        }
        assert_eq!(
            append(
                &mut app,
                vec![Transaction {
                    kind: 3,
                    payload: second.encode_to_vec()
                }
                .encode_to_vec()]
            ),
            vec![dainet_public_application::Outcome::Accepted]
        );
        assert!(app.policy_admits_new_work_for(&second.policy));
    }
    let q = ReferenceQuery {
        application_genesis: app.genesis_id().try_into().unwrap(),
        payer: payer.public_key(),
        intent: original_funding.intent.as_slice().try_into().unwrap(),
        policy: [2; 32],
        maximum_header_age_seconds: 5,
    };
    if let Some(job) = transfer_job {
        let (model, manifest, certificate, revocation) = transfer_content.unwrap();
        (
            app,
            q,
            provider,
            original_funding,
            Some(TransferFixture {
                custody,
                job,
                model,
                manifest,
                certificate,
                revocation,
                payer,
                reviewers: voters,
                adjudicators: adjudicator_keys,
            }),
        )
    } else {
        (app, q, payer, original_funding, None)
    }
}
fn snapshot_case(version: u32) {
    let rules = version - 1;
    let (mut app, mut query, _, _) = setup(version);
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|s| Validator::new(s).voting_power(1))
        .collect();
    let header = Header::new(&validators)
        .chain_id(&format!(
            "dainet-{}",
            hex::encode(&query.application_genesis[..20])
        ))
        .height(app.height() + 1)
        .time(time(100))
        .app_hash(app.state_root().try_into().unwrap());
    let b = LightBlock::new_default_with_header(header.clone())
        .generate()
        .unwrap();
    let initial =
        ConsensusLightBlock::new(b.signed_header, b.validators, b.next_validators, b.provider);
    let pin = Checkpoint {
        chain_id: initial.signed_header.header.chain_id.clone(),
        height: app.height() + 1,
        block_hash: initial.signed_header.header.hash(),
    };
    let initial = serde_json::to_vec(&initial).unwrap();
    let dir = std::env::temp_dir().join(format!(
        "dainet-reference-client-{}",
        hex::encode(query.payer)
    ));
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let path = dir.join("trust.sqlite");
    let policy = TrustPolicy {
        trusting_period: Duration::from_secs(100),
        clock_drift: Duration::from_secs(1),
    };
    let mut v = DurableVerifier::open(&path, &pin, &initial, policy, time(100)).unwrap();
    let account = app.inclusion_proof(1, &query.payer).unwrap();
    let reservation = app.inclusion_proof(2, &query.intent).unwrap();
    let assignment = app.funded_assignment_proof(&query.intent).unwrap();
    let approval = app.inclusion_proof(3, &query.policy).unwrap();
    let proofs = || ReferenceProofs {
        account: &account,
        reservation: &reservation,
        assignment: &assignment,
        policy: &approval,
    };
    assert!(v
        .reference_snapshot_for_rules(3, &query, proofs(), time(101))
        .is_err());
    assert!(v
        .reference_snapshot_for_rules(if rules == 1 { 2 } else { 1 }, &query, proofs(), time(101))
        .is_err());
    if version >= 3 {
        assert!(v.reference_snapshot(&query, proofs(), time(101)).is_err());
    } else {
        assert!(v.reference_snapshot(&query, proofs(), time(101)).is_ok());
    }
    let observed = v
        .reference_snapshot_for_rules(rules, &query, proofs(), time(101))
        .unwrap();
    assert_eq!(observed.finalized().state_height, app.height());
    assert_eq!(observed.account().available, 82);
    assert_eq!(observed.reservation().remaining, 18);
    if version >= 3 {
        assert_eq!(observed.reservation().starts.len(), 1);
        assert_eq!(observed.reservation().starts[0].nonce, vec![55; 32]);
        assert_eq!(observed.reservation().result, vec![66; 32]);
    }
    assert_eq!(observed.policy_enabled(), version < 5);
    if version >= 5 {
        assert_ne!(observed.assignment(), app.assignment());
        assert_eq!(observed.assignment().epoch, 1);
        let current = app.inclusion_proof(4, &query.policy).unwrap();
        assert!(v
            .reference_snapshot_for_rules(
                rules,
                &query,
                ReferenceProofs {
                    assignment: &current,
                    ..proofs()
                },
                time(101)
            )
            .is_err());
    } else {
        assert_eq!(observed.assignment(), app.assignment());
    }
    assert!(v
        .reference_snapshot_for_rules(rules, &query, proofs(), time(100))
        .is_err());
    assert!(v
        .reference_snapshot_for_rules(rules, &query, proofs(), time(105))
        .is_err());
    query.application_genesis[0] ^= 1;
    assert!(v
        .reference_snapshot_for_rules(rules, &query, proofs(), time(102))
        .is_err());
    query.application_genesis[0] ^= 1;
    assert!(v
        .reference_snapshot_for_rules(
            rules,
            &query,
            ReferenceProofs {
                account: &reservation,
                ..proofs()
            },
            time(102)
        )
        .is_err());
    drop(v);
    assert!(DurableVerifier::open(&path, &pin, &initial, policy, time(100)).is_err());
    let mut v = DurableVerifier::open(&path, &pin, &initial, policy, time(102)).unwrap();
    assert!(v
        .reference_snapshot_for_rules(rules, &query, proofs(), time(102))
        .is_ok());
    let mut stale = DurableVerifier::open(&path, &pin, &initial, policy, time(102)).unwrap();
    app.apply_ordered_block(
        &OrderedBlock {
            height: app.height() + 1,
            transactions: vec![],
        }
        .encode_to_vec(),
    )
    .unwrap();
    let b = LightBlock::new_default_with_header(
        header
            .next()
            .time(time(103))
            .app_hash(app.state_root().try_into().unwrap()),
    )
    .generate()
    .unwrap();
    let next = serde_json::to_vec(&ConsensusLightBlock::new(
        b.signed_header,
        b.validators,
        b.next_validators,
        b.provider,
    ))
    .unwrap();
    v.advance_with_witness(&next, &next, time(103)).unwrap();
    assert!(stale
        .reference_snapshot_for_rules(rules, &query, proofs(), time(103))
        .is_err());
    assert!(v
        .reference_snapshot_for_rules(rules, &query, proofs(), time(103))
        .is_err());
    let account = app.inclusion_proof(1, &query.payer).unwrap();
    let reservation = app.inclusion_proof(2, &query.intent).unwrap();
    let assignment = app.funded_assignment_proof(&query.intent).unwrap();
    let approval = app.inclusion_proof(3, &query.policy).unwrap();
    let snapshot = v
        .reference_snapshot_for_rules(
            rules,
            &query,
            ReferenceProofs {
                account: &account,
                reservation: &reservation,
                assignment: &assignment,
                policy: &approval,
            },
            time(103),
        )
        .unwrap();
    assert_eq!(snapshot.finalized().state_height, app.height());
    drop(stale);
    drop(v);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn durable_reference_snapshot_binds_finality_freshness_and_clock_floor() {
    snapshot_case(2);
}
#[test]
fn durable_reference_controls_require_explicit_rules_and_fresh_headers() {
    snapshot_case(3);
}

#[test]
fn rotated_funded_snapshot_requires_history_and_preserves_durable_finality_checks() {
    snapshot_case(5);
}

fn funding_signing_case(version: u32) {
    let rules = version - 1;
    let (mut app, query, payer, mut funding) = setup(version);
    funding.assignment = app.assignment().id().unwrap();
    let mut reviewers = app.assignment().reviewers.iter();
    let mut adjudicators = app.assignment().adjudicators.iter();
    for role in &mut funding.lines {
        if role.role == 2 {
            role.terms.as_mut().unwrap().payee = reviewers.next().unwrap().clone();
        }
        if role.role == 3 {
            role.terms.as_mut().unwrap().payee = adjudicators.next().unwrap().clone();
        }
    }
    funding.sequence = 2;
    funding.intent = vec![77; 32];
    funding.job = vec![88; 32];
    for (index, role) in funding.lines.iter_mut().enumerate() {
        let line = role.terms.as_mut().unwrap();
        line.work_id = vec![index as u8 + 80; 32];
        line.job_commitment = funding.job.clone();
    }
    if version == 9 {
        // Adding the independently approved slot advances ordered heights.
        // The new quote must use deadlines relative to that newer head.
        funding.provider_deadline = app.height() + 10;
        funding.review_deadline = app.height() + 20;
        funding.final_deadline = app.height() + 30;
    }
    if version >= 8 {
        scope_funding_v3(&mut funding);
    }
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|name| Validator::new(name).voting_power(1))
        .collect();
    let mut header = Header::new(&validators)
        .chain_id(&format!(
            "dainet-{}",
            hex::encode(&query.application_genesis[..20])
        ))
        .height(app.height() + 1)
        .time(time(100))
        .app_hash(app.state_root().try_into().unwrap());
    let block = LightBlock::new_default_with_header(header.clone())
        .generate()
        .unwrap();
    let initial = ConsensusLightBlock::new(
        block.signed_header,
        block.validators,
        block.next_validators,
        block.provider,
    );
    let pin = Checkpoint {
        chain_id: initial.signed_header.header.chain_id.clone(),
        height: initial.height().value(),
        block_hash: initial.signed_header.header.hash(),
    };
    let initial = serde_json::to_vec(&initial).unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dainet-funding-authorization-{}",
        hex::encode(payer.public_key())
    ));
    fs::create_dir(&directory).unwrap();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    let mut verifier = DurableVerifier::open(
        &directory.join("trust.sqlite"),
        &pin,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(100),
            clock_drift: Duration::from_secs(1),
        },
        time(100),
    )
    .unwrap();
    let account = app.inclusion_proof(1, &query.payer).unwrap();
    let assignment = app.inclusion_proof(4, &query.policy).unwrap();
    let policy = app.inclusion_proof(3, &query.policy).unwrap();
    let registry = app
        .registry()
        .map(|p| app.inclusion_proof(6, &p.digest().unwrap()).unwrap())
        .unwrap_or_default();
    let authorize = |funding| FundingAuthorization {
        genesis: query.application_genesis,
        reservation_genesis: app.reservations().genesis_id().try_into().unwrap(),
        work_policy: query.policy,
        maximum_header_age_seconds: 5,
        funding,
        proofs: FundingProofs {
            registry: &registry,
            account: &account,
            assignment: &assignment,
            policy: &policy,
        },
    };
    if rules >= 5 {
        use dainet_finality_verifier::reference::{CurrentReferenceProofs, CurrentReferenceQuery};
        let query = CurrentReferenceQuery {
            application_genesis: query.application_genesis,
            policy: query.policy,
            maximum_header_age_seconds: 5,
        };
        let current = |registry| CurrentReferenceProofs {
            assignment: &assignment,
            policy: &policy,
            registry,
        };
        assert!(!verifier
            .reference_current_for_rules(rules, &query, current(&[]), time(101))
            .unwrap()
            .policy_enabled());
        let oldest = app
            .registries()
            .find(|(id, _)| *id != &app.assignment().registry_policy)
            .unwrap()
            .0;
        let historical = app.inclusion_proof(6, oldest).unwrap();
        assert!(verifier
            .reference_current_for_rules(rules, &query, current(&historical), time(101))
            .is_err());
        let observed = verifier
            .reference_current_for_rules(rules, &query, current(&registry), time(101))
            .unwrap();
        assert!(observed.policy_enabled());
        assert_eq!(observed.registry().unwrap(), app.registry().unwrap());
        assert_eq!(observed.finalized().state_height, app.height());
        assert!(verifier
            .reference_current_for_rules(4, &query, current(&registry), time(101))
            .is_err());
        assert!(verifier
            .reference_current_for_rules(rules, &query, current(&registry), time(106))
            .is_err());
        let mut missing = authorize(funding.clone());
        missing.proofs.registry = &[];
        assert!(verifier
            .authorize_funding_for_rules(rules, &payer, missing, time(101))
            .is_err());
        let mut substituted = authorize(funding.clone());
        substituted.proofs.registry = &historical;
        assert!(verifier
            .authorize_funding_for_rules(rules, &payer, substituted, time(101))
            .is_err());
    }
    let signed = verifier
        .authorize_funding_for_rules(rules, &payer, authorize(funding.clone()), time(101))
        .unwrap();
    assert_eq!(
        verifier
            .authorize_funding_for_rules(rules, &payer, authorize(funding.clone()), time(102))
            .unwrap(),
        signed
    );
    if version == 9 {
        let second = app
            .reservations()
            .current_assignment_for(&[80; 32])
            .unwrap();
        let mut other = funding.clone();
        other.assignment = second.id().unwrap();
        for role in &mut other.lines {
            role.terms.as_mut().unwrap().policy = second.policy.clone();
        }
        scope_funding_v3(&mut other);
        // Terms are independently valid at the same account sequence; the shared
        // durable sequence exclusion, not a mismatched proof, must reject them.
        ValidatedFunding::verify_unsigned_decision_for_rules(
            rules,
            other.clone(),
            second,
            app.height(),
        )
        .unwrap();
        let assignment_proof = app.inclusion_proof(4, &second.policy).unwrap();
        let policy_proof = app.inclusion_proof(3, &second.policy).unwrap();
        let other_authorization = FundingAuthorization {
            genesis: query.application_genesis,
            reservation_genesis: app.reservations().genesis_id().try_into().unwrap(),
            work_policy: second.policy.as_slice().try_into().unwrap(),
            maximum_header_age_seconds: 5,
            funding: other,
            proofs: FundingProofs {
                registry: &registry,
                account: &account,
                assignment: &assignment_proof,
                policy: &policy_proof,
            },
        };
        let error = verifier
            .authorize_funding_for_rules(rules, &payer, other_authorization, time(102))
            .unwrap_err();
        assert!(error.to_string().contains("sequence"), "{error}");
    }
    let hold = app.inclusion_proof(2, &query.intent).unwrap();
    let funded_assignment = app.funded_assignment_proof(&query.intent).unwrap();
    let cancel_proofs = || ReferenceProofs {
        account: &account,
        reservation: &hold,
        assignment: &funded_assignment,
        policy: &policy,
    };
    // Funding and cancellation compete for the same payer sequence.
    assert!(verifier
        .sign_reference_cancellation_for_rules(rules, &payer, &query, cancel_proofs(), time(102))
        .is_err());
    let cancel_path = directory.join("cancel.sqlite");
    let mut cancel_verifier = DurableVerifier::open(
        &cancel_path,
        &pin,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(100),
            clock_drift: Duration::from_secs(1),
        },
        time(100),
    )
    .unwrap();
    assert!(cancel_verifier
        .sign_reference_cancellation_for_rules(
            rules,
            &Identity::generate(),
            &query,
            cancel_proofs(),
            time(101)
        )
        .is_err());
    assert!(cancel_verifier
        .sign_reference_cancellation_for_rules(
            rules,
            &payer,
            &query,
            ReferenceProofs {
                account: &account,
                reservation: b"invalid",
                assignment: &assignment,
                policy: &policy,
            },
            time(101)
        )
        .is_err());
    let cancelled = cancel_verifier
        .sign_reference_cancellation_for_rules(rules, &payer, &query, cancel_proofs(), time(101))
        .unwrap();
    assert_eq!(cancelled.command.as_ref().unwrap().sequence, 2);
    assert_eq!(cancelled.command.as_ref().unwrap().action, 2);
    assert!(cancel_verifier
        .authorize_funding_for_rules(rules, &payer, authorize(funding.clone()), time(102))
        .is_err());
    drop(cancel_verifier);
    let mut cancel_verifier = DurableVerifier::open(
        &cancel_path,
        &pin,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(100),
            clock_drift: Duration::from_secs(1),
        },
        time(102),
    )
    .unwrap();
    assert_eq!(
        cancel_verifier
            .sign_reference_cancellation_for_rules(
                rules,
                &payer,
                &query,
                cancel_proofs(),
                time(102)
            )
            .unwrap(),
        cancelled
    );
    assert!(cancel_verifier
        .sign_reference_cancellation_for_rules(rules, &payer, &query, cancel_proofs(), time(105))
        .is_err());
    drop(cancel_verifier);
    let mut cancelled_app = app.clone();
    cancelled_app
        .apply_ordered_block(
            &OrderedBlock {
                height: app.height() + 1,
                transactions: vec![Transaction {
                    kind: 2,
                    payload: Operation {
                        action: Some(operation::Action::Control(cancelled)),
                    }
                    .encode_to_vec(),
                }
                .encode_to_vec()],
            }
            .encode_to_vec(),
        )
        .unwrap();
    assert_eq!(
        verifier.signed_reference_funding(&payer, &funding).unwrap(),
        Some(signed.clone())
    );
    let mut changed_terms = funding.clone();
    changed_terms.maximum_debit += 1;
    assert!(verifier
        .signed_reference_funding(&payer, &changed_terms)
        .is_err());
    assert!(verifier
        .signed_reference_funding(&Identity::generate(), &funding)
        .is_err());
    let mut conflict = funding.clone();
    conflict.intent = vec![99; 32];
    assert!(verifier
        .authorize_funding_for_rules(rules, &payer, authorize(conflict), time(102))
        .is_err());
    assert!(verifier
        .authorize_funding_for_rules(
            rules,
            &payer,
            authorize(
                SignedFunding::decode(signed.as_slice())
                    .unwrap()
                    .funding
                    .unwrap()
            ),
            time(105)
        )
        .is_err());
    drop(verifier);
    let seal = std::sync::Arc::new(Identity::generate());
    let mut reopened = DurableVerifier::open_with_identity(
        &directory.join("trust.sqlite"),
        &pin,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(100),
            clock_drift: Duration::from_secs(1),
        },
        time(105),
        seal.clone(),
    )
    .unwrap();
    assert_eq!(
        reopened.signed_reference_funding(&payer, &funding).unwrap(),
        Some(signed)
    );
    if version >= 8 {
        use dainet_finality_verifier::journal::WorkRetirement;
        let path = directory.join("trust.sqlite");
        let absent = app.absence_proof(2, &funding.intent).unwrap();
        let request = |proof| WorkRetirement {
            genesis: query.application_genesis,
            intent: funding.intent.as_slice().try_into().unwrap(),
            reservation_proof: proof,
            maximum_header_age_seconds: 5,
        };
        assert!(reopened
            .retire_scoped_work_for_rules(rules, request(&absent), time(104))
            .is_err());
        let mut at = 105;
        while app.height() < funding.final_deadline {
            app.apply_ordered_block(
                &OrderedBlock {
                    height: app.height() + 1,
                    transactions: vec![],
                }
                .encode_to_vec(),
            )
            .unwrap();
            at += 1;
            header = header
                .next()
                .time(time(at))
                .app_hash(app.state_root().try_into().unwrap());
            let block = LightBlock::new_default_with_header(header.clone())
                .generate()
                .unwrap();
            let bytes = serde_json::to_vec(&ConsensusLightBlock::new(
                block.signed_header,
                block.validators,
                block.next_validators,
                block.provider,
            ))
            .unwrap();
            reopened
                .advance_with_witness(&bytes, &bytes, time(at))
                .unwrap();
        }
        let mut stale = DurableVerifier::open_with_identity(
            &path,
            &pin,
            &initial,
            TrustPolicy {
                trusting_period: Duration::from_secs(100),
                clock_drift: Duration::from_secs(1),
            },
            time(at),
            seal.clone(),
        )
        .unwrap();
        assert!(reopened
            .retire_scoped_work_for_rules(rules, request(&absent), time(at))
            .is_err());
        let absent = app.absence_proof(2, &funding.intent).unwrap();
        if version == 9 {
            assert!(reopened
                .retire_scoped_work(request(&absent), time(at))
                .is_err());
        }
        assert!(reopened
            .retire_scoped_work_for_rules(rules, request(&absent), time(at))
            .unwrap());
        assert!(!stale
            .retire_scoped_work_for_rules(rules, request(&absent), time(at))
            .unwrap());
        assert_eq!(
            reopened.signed_reference_funding(&payer, &funding).unwrap(),
            None
        );
        // The other remembered scope was actually funded; a terminal inclusion
        // retires it without confusing its result with the absent funding above.
        for scope in reopened.pending_work_retirements().unwrap() {
            let proof = app.state_proof(2, &scope.intent).unwrap();
            assert!(reopened
                .retire_scoped_work_for_rules(
                    rules,
                    WorkRetirement {
                        genesis: query.application_genesis,
                        intent: scope.intent.as_slice().try_into().unwrap(),
                        reservation_proof: &proof,
                        maximum_header_age_seconds: 5
                    },
                    time(at)
                )
                .unwrap());
        }
        assert!(reopened.pending_work_retirements().unwrap().is_empty());
        drop(stale);
        drop(reopened);
        let reopen = |key| {
            DurableVerifier::open_with_identity(
                &path,
                &pin,
                &initial,
                TrustPolicy {
                    trusting_period: Duration::from_secs(100),
                    clock_drift: Duration::from_secs(1),
                },
                time(at),
                key,
            )
        };
        assert!(reopen(std::sync::Arc::new(Identity::generate())).is_err());
        reopened = reopen(seal.clone()).unwrap();
        let pending = reopened.pending_work_cleanup().unwrap();
        assert_eq!(pending.len(), 2);
        for item in pending {
            assert_eq!(item.header_height, reopened.checkpoint().height);
            reopened
                .acknowledge_work_cleanup(&item.funding.intent.as_slice().try_into().unwrap())
                .unwrap();
        }
        drop(reopened);
        reopened = reopen(seal.clone()).unwrap();
        assert!(reopened.pending_work_cleanup().unwrap().is_empty());
        // Storage-capacity fixture: these never-authorized expired scopes use
        // actual fresh absence proofs; this is not executed or paid work.
        for index in 0..33 {
            let mut scope = funding.clone();
            scope.job = vec![index + 100; 32];
            for role in &mut scope.lines {
                role.terms.as_mut().unwrap().job_commitment = scope.job.clone();
            }
            scope_funding_v3(&mut scope);
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute(
                "INSERT INTO work_scopes VALUES(?1,?2,?3)",
                rusqlite::params![scope.intent, scope.encode_to_vec(), scope.final_deadline],
            )
            .unwrap();
            drop(db);
            let proof = app.absence_proof(2, &scope.intent).unwrap();
            assert!(reopened
                .retire_scoped_work_for_rules(
                    rules,
                    WorkRetirement {
                        genesis: query.application_genesis,
                        intent: scope.intent.as_slice().try_into().unwrap(),
                        reservation_proof: &proof,
                        maximum_header_age_seconds: 5,
                    },
                    time(at)
                )
                .unwrap());
            reopened
                .acknowledge_work_cleanup(&scope.intent.as_slice().try_into().unwrap())
                .unwrap();
        }
        assert_eq!(
            reopened.signed_reference_funding(&payer, &funding).unwrap(),
            None
        );
        let db = rusqlite::Connection::open(&path).unwrap();
        let metadata: Vec<u8> = db
            .query_row("SELECT payload FROM pin WHERE id=1", [], |r| r.get(0))
            .unwrap();
        drop(db);
        let mut archive = Vec::new();
        let exported = reopened.export_work_archives(&mut archive).unwrap();
        let verified = dainet_finality_verifier::journal::verify_work_archive(
            &mut archive.as_slice(),
            &seal.public_key(),
            &metadata,
        )
        .unwrap();
        assert_eq!(verified.digest, exported.digest);
        assert_eq!(verified.records, exported.records);
        assert_eq!(verified.records, 32);
        let mut damaged = archive.clone();
        *damaged.last_mut().unwrap() ^= 1;
        assert!(dainet_finality_verifier::journal::verify_work_archive(
            &mut damaged.as_slice(),
            &seal.public_key(),
            &metadata
        )
        .is_err());
        assert!(dainet_finality_verifier::journal::verify_work_archive(
            &mut archive.as_slice(),
            &Identity::generate().public_key(),
            &metadata
        )
        .is_err());
        assert!(dainet_finality_verifier::journal::verify_work_archive(
            &mut archive.as_slice(),
            &seal.public_key(),
            b"other pin"
        )
        .is_err());
        damaged = archive.clone();
        damaged.push(0);
        assert!(dainet_finality_verifier::journal::verify_work_archive(
            &mut damaged.as_slice(),
            &seal.public_key(),
            &metadata
        )
        .is_err());
        drop(reopened);
        let db = rusqlite::Connection::open(&path).unwrap();
        let records: u64 = db
            .query_row("SELECT count(*) FROM work_archives", [], |r| r.get(0))
            .unwrap();
        assert!(records >= 1);
        db.execute_batch("DROP TRIGGER work_archive_no_update; UPDATE work_archives SET signature=zeroblob(64) WHERE ordinal=(SELECT max(ordinal) FROM work_archives);").unwrap();
        drop(db);
        assert!(reopen(seal).is_err());
    } else {
        drop(reopened);
    }
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn fresh_funding_signing_reserves_sequence_and_rejects_cached_or_conflicting_spend() {
    funding_signing_case(4);
}
#[test]
fn current_assignment_funding_and_historical_cancellation_share_durable_sequence_exclusion() {
    funding_signing_case(5);
}

#[test]
fn expired_unfunded_authorization_retires_only_with_fresh_absence_and_survives_restart() {
    use dainet_finality_verifier::reference_funding::FundingRetirement;
    let (mut app, query, payer, mut funding) = setup(4);
    funding.sequence = 2;
    funding.intent = vec![77; 32];
    for (index, role) in funding.lines.iter_mut().enumerate() {
        role.terms.as_mut().unwrap().work_id = vec![index as u8 + 80; 32];
    }
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|name| Validator::new(name).voting_power(1))
        .collect();
    let mut header = Header::new(&validators)
        .chain_id(&format!(
            "dainet-{}",
            hex::encode(&query.application_genesis[..20])
        ))
        .height(app.height() + 1)
        .time(time(100))
        .app_hash(app.state_root().try_into().unwrap());
    let encode = |header| {
        let block = LightBlock::new_default_with_header(header)
            .generate()
            .unwrap();
        ConsensusLightBlock::new(
            block.signed_header,
            block.validators,
            block.next_validators,
            block.provider,
        )
    };
    let initial = encode(header.clone());
    let pin = Checkpoint {
        chain_id: initial.signed_header.header.chain_id.clone(),
        height: initial.height().value(),
        block_hash: initial.signed_header.header.hash(),
    };
    let initial = serde_json::to_vec(&initial).unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dainet-expired-funding-{}",
        hex::encode(payer.public_key())
    ));
    fs::create_dir(&directory).unwrap();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    let path = directory.join("trust.sqlite");
    let policy = TrustPolicy {
        trusting_period: Duration::from_secs(100),
        clock_drift: Duration::from_secs(1),
    };
    let mut verifier = DurableVerifier::open(&path, &pin, &initial, policy, time(100)).unwrap();
    let authorize = |v: &mut DurableVerifier, app: &Application, terms: Funding, at| {
        v.authorize_funding(
            &payer,
            FundingAuthorization {
                genesis: query.application_genesis,
                reservation_genesis: app.reservations().genesis_id().try_into().unwrap(),
                work_policy: query.policy,
                maximum_header_age_seconds: 5,
                funding: terms,
                proofs: FundingProofs {
                    registry: &[],
                    account: &app.state_proof(1, &query.payer).unwrap(),
                    assignment: &app.inclusion_proof(4, &query.policy).unwrap(),
                    policy: &app.inclusion_proof(3, &query.policy).unwrap(),
                },
            },
            time(at),
        )
    };
    let signed = authorize(&mut verifier, &app, funding.clone(), 101).unwrap();
    let retire =
        |v: &mut DurableVerifier, app: &Application, terms: &Funding, absent: &[u8], at| {
            v.retire_expired_funding(
                &payer,
                FundingRetirement {
                    genesis: query.application_genesis,
                    expected: terms,
                    account_proof: &app.state_proof(1, &query.payer).unwrap(),
                    absence_proof: absent,
                    maximum_header_age_seconds: 5,
                },
                time(at),
            )
        };
    let old_absence = app.absence_proof(2, &funding.intent).unwrap();
    assert!(retire(&mut verifier, &app, &funding, &old_absence, 101).is_err());
    let mut stale = DurableVerifier::open(&path, &pin, &initial, policy, time(101)).unwrap();
    for height in 6..=funding.final_deadline {
        app.apply_ordered_block(
            &OrderedBlock {
                height,
                transactions: vec![],
            }
            .encode_to_vec(),
        )
        .unwrap();
        header = header
            .next()
            .time(time(95 + height as i64))
            .app_hash(app.state_root().try_into().unwrap());
        let bytes = serde_json::to_vec(&encode(header.clone())).unwrap();
        verifier
            .advance_with_witness(&bytes, &bytes, time(95 + height as i64))
            .unwrap();
    }
    let absent = app.absence_proof(2, &funding.intent).unwrap();
    assert!(retire(&mut stale, &app, &funding, &absent, 131).is_err());
    assert!(retire(&mut verifier, &app, &funding, &old_absence, 131).is_err());
    assert!(retire(&mut verifier, &app, &funding, b"", 131).is_err());
    assert!(retire(
        &mut verifier,
        &app,
        &funding,
        &app.inclusion_proof(2, &query.intent).unwrap(),
        131
    )
    .is_err());
    let mut changed = funding.clone();
    changed.maximum_debit += 1;
    assert!(retire(&mut verifier, &app, &changed, &absent, 131).is_err());
    assert_eq!(
        retire(&mut verifier, &app, &funding, &absent, 131).unwrap(),
        35
    );
    assert_eq!(
        retire(&mut verifier, &app, &funding, &absent, 131).unwrap(),
        35
    );
    assert_eq!(
        verifier.signed_reference_funding(&payer, &funding).unwrap(),
        Some(signed)
    );
    drop(verifier);
    drop(stale);
    let mut verifier = DurableVerifier::open(&path, &pin, &initial, policy, time(131)).unwrap();
    let mut replacement = funding.clone();
    replacement.intent = vec![99; 32];
    replacement.provider_deadline = 45;
    replacement.review_deadline = 55;
    replacement.final_deadline = 65;
    for (index, role) in replacement.lines.iter_mut().enumerate() {
        role.terms.as_mut().unwrap().work_id = vec![index as u8 + 180; 32];
    }
    let signed = authorize(&mut verifier, &app, replacement.clone(), 131).unwrap();
    assert_eq!(
        authorize(&mut verifier, &app, replacement.clone(), 131).unwrap(),
        signed
    );
    let mut conflicting = replacement.clone();
    conflicting.intent = vec![100; 32];
    assert!(authorize(&mut verifier, &app, conflicting, 131).is_err());
    assert!(authorize(&mut verifier, &app, funding, 131).is_err());
    assert!(retire(&mut verifier, &app, &replacement, &absent, 136).is_err());
    let outcome = app
        .apply_ordered_block(
            &OrderedBlock {
                height: 36,
                transactions: vec![Transaction {
                    kind: 2,
                    payload: Operation {
                        action: Some(operation::Action::Fund(signed)),
                    }
                    .encode_to_vec(),
                }
                .encode_to_vec()],
            }
            .encode_to_vec(),
        )
        .unwrap();
    assert_eq!(outcome, vec![dainet_public_application::Outcome::Accepted]);
    assert_eq!(
        app.reservations().account(&query.payer).unwrap().sequence,
        2
    );
    app.reservations().check_conservation().unwrap();
    drop(verifier);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn retired_funded_absence_cannot_be_reported_as_never_funded() {
    use dainet_finality_verifier::reference_funding::FundingRetirement;
    let (mut app, query, payer, funded) = setup(8);
    while app.height() <= funded.final_deadline + RETIRED_HOLD_GRACE_BLOCKS {
        app.apply_ordered_block(
            &OrderedBlock {
                height: app.height() + 1,
                transactions: vec![],
            }
            .encode_to_vec(),
        )
        .unwrap();
    }
    assert!(app.reservations().reserved(&funded.intent).is_none());
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|n| Validator::new(n).voting_power(1))
        .collect();
    let block = LightBlock::new_default_with_header(
        Header::new(&validators)
            .chain_id(&format!(
                "dainet-{}",
                hex::encode(&query.application_genesis[..20])
            ))
            .height(app.height() + 1)
            .time(time(100))
            .app_hash(app.state_root().try_into().unwrap()),
    )
    .generate()
    .unwrap();
    let initial = ConsensusLightBlock::new(
        block.signed_header,
        block.validators,
        block.next_validators,
        block.provider,
    );
    let pin = Checkpoint {
        chain_id: initial.signed_header.header.chain_id.clone(),
        height: initial.height().value(),
        block_hash: initial.signed_header.header.hash(),
    };
    let directory = std::env::temp_dir().join(format!(
        "dainet-retired-absence-{}",
        hex::encode(payer.public_key())
    ));
    fs::create_dir(&directory).unwrap();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    let mut verifier = DurableVerifier::open(
        &directory.join("trust.sqlite"),
        &pin,
        &serde_json::to_vec(&initial).unwrap(),
        TrustPolicy {
            trusting_period: Duration::from_secs(100),
            clock_drift: Duration::from_secs(1),
        },
        time(100),
    )
    .unwrap();
    let retire = |verifier: &mut DurableVerifier, signer: &Identity, terms: &Funding| {
        verifier.retire_expired_funding_for_rules(
            7,
            signer,
            FundingRetirement {
                genesis: query.application_genesis,
                expected: terms,
                account_proof: &app.state_proof(1, &signer.public_key()).unwrap(),
                absence_proof: &app.absence_proof(2, &terms.intent).unwrap(),
                maximum_header_age_seconds: 5,
            },
            time(101),
        )
    };
    assert!(retire(&mut verifier, &payer, &funded).is_err());
    let mut unfunded = funded.clone();
    unfunded.sequence += 1;
    scope_funding_v3(&mut unfunded);
    assert!(retire(&mut verifier, &payer, &unfunded).is_ok());
    let absent = Identity::generate();
    unfunded.payer = absent.public_key().to_vec();
    unfunded.sequence = 1;
    scope_funding_v3(&mut unfunded);
    assert!(retire(&mut verifier, &absent, &unfunded).is_err());
    drop(verifier);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn registry_current_proof_gates_funding_and_preserves_original_cancellation_authority() {
    funding_signing_case(6);
    funding_signing_case(7);
    funding_signing_case(8);
}
#[test]
fn governed_registry_funded_observation_keeps_freshness_clock_and_stale_writer_guards() {
    snapshot_case(6);
    snapshot_case(7);
    snapshot_case(8);
}

#[test]
fn original_funded_runtime_roles_survive_rotation_retirement_and_reject_substitution() {
    use dainet_finality_verifier::reference_runtime::{FundedRuntimeProofs, FundedRuntimeScope};
    for (version, role, cancel) in [6, 7, 8, 9].into_iter().flat_map(|version| {
        [(1, false), (1, true), (2, true), (3, true)]
            .into_iter()
            .map(move |(role, cancel)| (version, role, cancel))
    }) {
        let (mut app, query, payer, funding) = setup_runtime(version, role);
        let original = app
            .reservations()
            .assignment_for(&funding.assignment)
            .unwrap()
            .clone();
        let line = funding
            .lines
            .iter()
            .find(|l| l.role == role)
            .unwrap()
            .terms
            .as_ref()
            .unwrap();
        let scope = FundedRuntimeScope {
            executor: line.payee.as_slice().try_into().unwrap(),
            work_id: line.work_id.as_slice().try_into().unwrap(),
            start_nonce: [match role {
                1 => 55,
                2 => 88,
                _ => 99,
            }; 32],
            role,
            job: funding.job.as_slice().try_into().unwrap(),
            model: original.model.as_slice().try_into().unwrap(),
            runtime: original.runtime.as_slice().try_into().unwrap(),
            suite: original.suite.as_slice().try_into().unwrap(),
        };
        let validators: Vec<_> = ["a", "b", "c", "d"]
            .iter()
            .map(|s| Validator::new(s).voting_power(1))
            .collect();
        let mut header = Header::new(&validators)
            .chain_id(&format!(
                "dainet-{}",
                hex::encode(&query.application_genesis[..20])
            ))
            .height(app.height() + 1)
            .time(time(100))
            .app_hash(app.state_root().try_into().unwrap());
        let encode = |h: Header| {
            let b = LightBlock::new_default_with_header(h).generate().unwrap();
            let b = ConsensusLightBlock::new(
                b.signed_header,
                b.validators,
                b.next_validators,
                b.provider,
            );
            (serde_json::to_vec(&b).unwrap(), b)
        };
        let (initial, block) = encode(header.clone());
        let pin = Checkpoint {
            chain_id: block.signed_header.header.chain_id.clone(),
            height: app.height() + 1,
            block_hash: block.signed_header.header.hash(),
        };
        let dir = std::env::temp_dir().join(format!(
            "dainet-funded-runtime-{}",
            hex::encode(query.payer)
        ));
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let mut verifier = DurableVerifier::open(
            &dir.join("trust.sqlite"),
            &pin,
            &initial,
            TrustPolicy {
                trusting_period: Duration::from_secs(200),
                clock_drift: Duration::from_secs(1),
            },
            time(100),
        )
        .unwrap();
        let verify = |v: &mut DurableVerifier,
                      app: &Application,
                      scope: &FundedRuntimeScope,
                      registry: &[u8],
                      network: &str,
                      at: i64| {
            v.reference_funded_runtime_for_rules(
                version - 1,
                &query,
                network,
                scope,
                FundedRuntimeProofs {
                    reference: ReferenceProofs {
                        account: &app.inclusion_proof(1, &query.payer).unwrap(),
                        reservation: &app.inclusion_proof(2, &query.intent).unwrap(),
                        assignment: &app.funded_assignment_proof(&query.intent).unwrap(),
                        policy: &app.inclusion_proof(3, &query.policy).unwrap(),
                    },
                    registry,
                },
                time(at),
            )
        };
        let registry = app.funded_registry_proof(&query.intent).unwrap();
        let authority = verify(
            &mut verifier,
            &app,
            &scope,
            &registry,
            "registry-client-test",
            101,
        )
        .unwrap();
        assert_eq!(authority.snapshot().assignment(), &original);
        assert!(!authority.snapshot().policy_enabled());
        assert_eq!(authority.registry().quorum, 3);
        assert_eq!(
            authority.registry().digest().unwrap(),
            original.registry_policy
        );
        assert_ne!(original.registry_policy, app.assignment().registry_policy);
        assert!(app.funded_registry_proof(&[0; 32]).is_err());
        let current_registry = app
            .inclusion_proof(6, &app.assignment().registry_policy)
            .unwrap();
        assert!(verify(
            &mut verifier,
            &app,
            &scope,
            &current_registry,
            "registry-client-test",
            101
        )
        .is_err());
        assert!(verify(
            &mut verifier,
            &app,
            &scope,
            &[],
            "registry-client-test",
            101
        )
        .is_err());
        assert!(verify(
            &mut verifier,
            &app,
            &scope,
            &registry,
            "foreign-network",
            101
        )
        .is_err());
        for field in 0..9 {
            let mut changed = FundedRuntimeScope { ..scope };
            match field {
                0 => changed.executor[0] ^= 1,
                1 => changed.work_id[0] ^= 1,
                2 => changed.start_nonce[0] ^= 1,
                3 => changed.job[0] ^= 1,
                4 => changed.model[0] ^= 1,
                5 => changed.runtime[0] ^= 1,
                6 => changed.suite[0] ^= 1,
                7 => changed.role = 0,
                _ => changed.role = if role == 1 { 2 } else { 1 },
            }
            assert!(verify(
                &mut verifier,
                &app,
                &changed,
                &registry,
                "registry-client-test",
                101
            )
            .is_err());
        }
        // Broker admission is independently one-shot, even though read-only
        // historical observations remain available for reconciliation.
        let admit = |v: &mut DurableVerifier, scope: &FundedRuntimeScope| {
            v.admit_funded_runtime_for_rules(
                version - 1,
                &query,
                "registry-client-test",
                scope,
                FundedRuntimeProofs {
                    reference: ReferenceProofs {
                        account: &app.inclusion_proof(1, &query.payer).unwrap(),
                        reservation: &app.inclusion_proof(2, &query.intent).unwrap(),
                        assignment: &app.funded_assignment_proof(&query.intent).unwrap(),
                        policy: &app.inclusion_proof(3, &query.policy).unwrap(),
                    },
                    registry: &registry,
                },
                time(101),
            )
        };
        let db = rusqlite::Connection::open(dir.join("trust.sqlite")).unwrap();
        let mut invalid = FundedRuntimeScope { ..scope };
        invalid.job[0] ^= 1;
        assert!(admit(&mut verifier, &invalid).is_err());
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM runtime_admissions", [], |r| r
                .get::<_, u64>(0))
                .unwrap(),
            0
        );
        let trust_policy = TrustPolicy {
            trusting_period: Duration::from_secs(200),
            clock_drift: Duration::from_secs(1),
        };
        let mut concurrent = DurableVerifier::open(
            &dir.join("trust.sqlite"),
            &pin,
            &initial,
            trust_policy,
            time(101),
        )
        .unwrap();
        admit(&mut verifier, &scope).unwrap();
        assert!(admit(&mut concurrent, &scope).is_err());
        assert!(admit(&mut verifier, &scope).is_err());
        drop(verifier);
        verifier = DurableVerifier::open(
            &dir.join("trust.sqlite"),
            &pin,
            &initial,
            trust_policy,
            time(101),
        )
        .unwrap();
        assert!(admit(&mut verifier, &scope).is_err());
        invalid = FundedRuntimeScope { ..scope };
        invalid.start_nonce[0] ^= 1;
        assert!(admit(&mut verifier, &invalid).is_err());
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM runtime_admissions", [], |r| r
                .get::<_, u64>(0))
                .unwrap(),
            1
        );
        assert!(db.execute("DELETE FROM runtime_admissions", []).is_err());
        assert!(db
            .execute("UPDATE runtime_admissions SET role=1", [])
            .is_err());
        drop(db);
        drop(concurrent);
        // Owner cancellation stops provider work. Already started post-result
        // review/adjudication still drain under the original funded lifecycle.
        let mut clock = 100;
        if cancel {
            let command = Control {
                genesis: funding.reservation_genesis.clone(),
                issuer: payer.public_key().to_vec(),
                sequence: app
                    .reservations()
                    .account(&payer.public_key())
                    .unwrap()
                    .sequence
                    + 1,
                intent: funding.intent.clone(),
                action: 2,
                work_id: vec![],
                nonce: vec![],
                result: vec![],
            };
            let tx = Transaction {
                kind: 2,
                payload: Operation {
                    action: Some(operation::Action::Control(SignedControl {
                        signature: payer.sign(&control_signing_bytes(&command)).to_vec(),
                        command: Some(command),
                    })),
                }
                .encode_to_vec(),
            }
            .encode_to_vec();
            assert_eq!(
                app.apply_ordered_block(
                    &OrderedBlock {
                        height: app.height() + 1,
                        transactions: vec![tx]
                    }
                    .encode_to_vec()
                )
                .unwrap(),
                vec![dainet_public_application::Outcome::Accepted]
            );
            header = header
                .next()
                .time(time(101))
                .app_hash(app.state_root().try_into().unwrap());
            let (next, _) = encode(header.clone());
            verifier
                .advance_with_witness(&next, &next, time(102))
                .unwrap();
            assert!(verify(
                &mut verifier,
                &app,
                &scope,
                &registry,
                "registry-client-test",
                102
            )
            .is_err());
            let fresh_registry = app.funded_registry_proof(&query.intent).unwrap();
            assert_eq!(
                verify(
                    &mut verifier,
                    &app,
                    &scope,
                    &fresh_registry,
                    "registry-client-test",
                    102
                )
                .is_ok(),
                role != 1
            );
            clock = 101;
        }
        let deadline = match role {
            1 => funding.provider_deadline,
            2 => funding.review_deadline,
            _ => funding.final_deadline,
        };
        while app.height() < deadline {
            app.apply_ordered_block(
                &OrderedBlock {
                    height: app.height() + 1,
                    transactions: vec![],
                }
                .encode_to_vec(),
            )
            .unwrap();
            clock += 1;
            header = header
                .next()
                .time(time(clock))
                .app_hash(app.state_root().try_into().unwrap());
            let (next, _) = encode(header.clone());
            verifier
                .advance_with_witness(&next, &next, time(clock + 1))
                .unwrap();
            if app.height() + 1 == deadline {
                assert_eq!(
                    verify(
                        &mut verifier,
                        &app,
                        &scope,
                        &app.funded_registry_proof(&query.intent).unwrap(),
                        "registry-client-test",
                        clock + 1
                    )
                    .is_ok(),
                    !(role == 1 && cancel)
                );
            }
        }
        assert!(verify(
            &mut verifier,
            &app,
            &scope,
            &app.funded_registry_proof(&query.intent).unwrap(),
            "registry-client-test",
            clock + 1
        )
        .is_err());
        drop(verifier);
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn typed_transfer_start_requires_fresh_proofs_and_keeps_durable_sequence_exclusion() {
    transfer_start_case(7);
    transfer_start_case(8);
}
fn transfer_start_case(rules: u32) {
    use dainet_finality_verifier::reference_role::GovernedRoleStartProofs;
    let (app, query, provider, funding, job) = setup_service(rules + 1, 0, true);
    let job = job.unwrap().job;
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|s| Validator::new(s).voting_power(1))
        .collect();
    let header = Header::new(&validators)
        .chain_id(&format!(
            "dainet-{}",
            hex::encode(&query.application_genesis[..20])
        ))
        .height(app.height() + 1)
        .time(time(100))
        .app_hash(app.state_root().try_into().unwrap());
    let generated = LightBlock::new_default_with_header(header)
        .generate()
        .unwrap();
    let block = ConsensusLightBlock::new(
        generated.signed_header,
        generated.validators,
        generated.next_validators,
        generated.provider,
    );
    let bytes = serde_json::to_vec(&block).unwrap();
    let pin = Checkpoint {
        chain_id: block.signed_header.header.chain_id.clone(),
        height: app.height() + 1,
        block_hash: block.signed_header.header.hash(),
    };
    let dir = std::env::temp_dir().join(format!(
        "dainet-transfer-start-{}",
        hex::encode(query.payer)
    ));
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let open = || {
        DurableVerifier::open(
            &dir.join("trust.sqlite"),
            &pin,
            &bytes,
            TrustPolicy {
                trusting_period: Duration::from_secs(200),
                clock_drift: Duration::from_secs(1),
            },
            time(101),
        )
        .unwrap()
    };
    let mut verifier = open();
    let account = app.inclusion_proof(1, &query.payer).unwrap();
    let hold = app.inclusion_proof(2, &query.intent).unwrap();
    let assignment = app.funded_assignment_proof(&query.intent).unwrap();
    let policy = app.inclusion_proof(3, &query.policy).unwrap();
    let provider_account = app.inclusion_proof(1, &provider.public_key()).unwrap();
    let proofs = || GovernedRoleStartProofs {
        reference: ReferenceProofs {
            account: &account,
            reservation: &hold,
            assignment: &assignment,
            policy: &policy,
        },
        role_account: &provider_account,
    };
    let work_id = funding.lines[0]
        .terms
        .as_ref()
        .unwrap()
        .work_id
        .as_slice()
        .try_into()
        .unwrap();
    assert!(verifier
        .sign_governed_reference_role_start_for_rules(
            rules,
            1,
            work_id,
            &provider,
            &query,
            proofs(),
            time(101)
        )
        .is_err());
    let mut wrong = job.clone();
    wrong.chunks[0].bytes += 1;
    assert!(verifier
        .sign_governed_transfer_start_for_rules(
            rules,
            &wrong,
            &provider,
            &query,
            proofs(),
            time(101)
        )
        .is_err());
    assert!(verifier
        .sign_governed_transfer_start_for_rules(
            rules,
            &job,
            &Identity::generate(),
            &query,
            proofs(),
            time(101)
        )
        .is_err());
    let start = verifier
        .sign_governed_transfer_start_for_rules(rules, &job, &provider, &query, proofs(), time(101))
        .unwrap();
    let original = start.bytes().to_vec();
    assert_eq!(
        verifier
            .sign_governed_transfer_start_for_rules(
                rules,
                &job,
                &provider,
                &query,
                proofs(),
                time(101)
            )
            .unwrap()
            .bytes(),
        original
    );
    drop(verifier);
    let mut verifier = open();
    assert_eq!(
        verifier
            .sign_governed_transfer_start_for_rules(
                rules,
                &job,
                &provider,
                &query,
                proofs(),
                time(101)
            )
            .unwrap()
            .bytes(),
        original
    );
    assert!(verifier
        .sign_governed_transfer_start_for_rules(rules, &job, &provider, &query, proofs(), time(99))
        .is_err());
    assert!(verifier
        .sign_governed_transfer_start_for_rules(rules, &job, &provider, &query, proofs(), time(106))
        .is_err());
    let mut changed = ReferenceQuery {
        application_genesis: query.application_genesis,
        payer: query.payer,
        intent: query.intent,
        policy: query.policy,
        maximum_header_age_seconds: query.maximum_header_age_seconds,
    };
    changed.intent[0] ^= 1;
    assert!(verifier
        .sign_governed_transfer_start_for_rules(
            rules,
            &job,
            &provider,
            &changed,
            proofs(),
            time(106)
        )
        .is_err());
    let mut settled = app.clone();
    assert_eq!(
        settled
            .apply_ordered_block(
                &OrderedBlock {
                    height: settled.height() + 1,
                    transactions: vec![original]
                }
                .encode_to_vec()
            )
            .unwrap(),
        vec![dainet_public_application::Outcome::Accepted]
    );
    drop(verifier);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn transfer_admission_requires_preserved_registry_and_result_requires_durable_delivery_scope() {
    transfer_admission_case(7);
    transfer_admission_case(8);
}
fn transfer_admission_case(rules: u32) {
    use dainet_finality_verifier::{
        journal::{GovernedResultProofs, TransferAdmissionEvidence},
        reference_runtime::FundedRuntimeProofs,
    };
    let (mut app, query, provider, funding, fixture) = setup_service(rules + 1, 0, true);
    let f = fixture.unwrap();
    let work_id = funding.lines[0].terms.as_ref().unwrap().work_id.clone();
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
        work_id,
        nonce: vec![46; 32],
        result: vec![],
    };
    let start = Transaction {
        kind: 2,
        payload: Operation {
            action: Some(operation::Action::Control(SignedControl {
                signature: provider.sign(&control_signing_bytes(&command)).to_vec(),
                command: Some(command),
            })),
        }
        .encode_to_vec(),
    }
    .encode_to_vec();
    assert_eq!(
        app.apply_ordered_block(
            &OrderedBlock {
                height: app.height() + 1,
                transactions: vec![start]
            }
            .encode_to_vec()
        )
        .unwrap(),
        vec![dainet_public_application::Outcome::Accepted]
    );
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|s| Validator::new(s).voting_power(1))
        .collect();
    let header = Header::new(&validators)
        .chain_id(&format!(
            "dainet-{}",
            hex::encode(&query.application_genesis[..20])
        ))
        .height(app.height() + 1)
        .time(time(100))
        .app_hash(app.state_root().try_into().unwrap());
    let generated = LightBlock::new_default_with_header(header)
        .generate()
        .unwrap();
    let block = ConsensusLightBlock::new(
        generated.signed_header,
        generated.validators,
        generated.next_validators,
        generated.provider,
    );
    let bytes = serde_json::to_vec(&block).unwrap();
    let pin = Checkpoint {
        chain_id: block.signed_header.header.chain_id.clone(),
        height: app.height() + 1,
        block_hash: block.signed_header.header.hash(),
    };
    let dir = std::env::temp_dir().join(format!(
        "dainet-transfer-admission-{}",
        hex::encode(query.payer)
    ));
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let open = |name: &str| {
        DurableVerifier::open(
            &dir.join(name),
            &pin,
            &bytes,
            TrustPolicy {
                trusting_period: Duration::from_secs(200),
                clock_drift: Duration::from_secs(1),
            },
            time(101),
        )
        .unwrap()
    };
    let account = app.inclusion_proof(1, &query.payer).unwrap();
    let hold = app.inclusion_proof(2, &query.intent).unwrap();
    let assignment = app.funded_assignment_proof(&query.intent).unwrap();
    let policy = app.inclusion_proof(3, &query.policy).unwrap();
    let registry_proof = app.funded_registry_proof(&query.intent).unwrap();
    let provider_account = app.inclusion_proof(1, &provider.public_key()).unwrap();
    let proofs = || ReferenceProofs {
        account: &account,
        reservation: &hold,
        assignment: &assignment,
        policy: &policy,
    };
    let evidence = || TransferAdmissionEvidence {
        rules,
        proofs: FundedRuntimeProofs {
            reference: proofs(),
            registry: &registry_proof,
        },
        manifest: &f.manifest,
        certificate: &f.certificate,
    };
    let result_proofs = || GovernedResultProofs {
        reference: proofs(),
        provider_account: &provider_account,
    };
    let mut verifier = open("trust.sqlite");
    let mut registry = dainet_registry::Registry::open(
        &dir.join("registry.sqlite"),
        app.registry().unwrap().policy().unwrap(),
    )
    .unwrap();
    let reservation = app.reservations().reservations().next().unwrap().1;
    let original = app
        .reservations()
        .assignment_for(&funding.assignment)
        .unwrap();
    let mut delivery = dainet_store::funded_transfer::Delivery::new(
        f.job.clone(),
        original,
        reservation,
        &f.model,
        app.height(),
    )
    .unwrap();
    delivery.push(0, 0, b"x").unwrap();
    let receipt = delivery.acknowledge(&f.payer).unwrap();
    assert!(verifier
        .sign_governed_transfer_result_for_rules(
            rules,
            &f.job,
            &receipt,
            &provider,
            &query,
            result_proofs(),
            time(101)
        )
        .is_err());
    let mut bad = evidence();
    bad.certificate = &[];
    assert!(verifier
        .admit_governed_transfer(
            f.job.clone(),
            [46; 32],
            &query,
            "registry-client-test",
            bad,
            &mut registry,
            time(101)
        )
        .is_err());
    assert!(verifier
        .admit_governed_transfer(
            f.job.clone(),
            [47; 32],
            &query,
            "registry-client-test",
            evidence(),
            &mut registry,
            time(101)
        )
        .is_err());
    let mut grant = verifier
        .admit_governed_transfer(
            f.job.clone(),
            [46; 32],
            &query,
            "registry-client-test",
            evidence(),
            &mut registry,
            time(101),
        )
        .unwrap();
    let mut changed_rules = evidence();
    changed_rules.rules = if rules == 8 { 7 } else { 8 };
    assert!(verifier
        .renew_governed_transfer(
            &mut grant,
            &query,
            "registry-client-test",
            changed_rules,
            &mut registry,
            time(101)
        )
        .unwrap_err()
        .to_string()
        .contains("rules changed"));
    grant.ensure_fresh(time(101)).unwrap();
    grant
        .ensure_registry_admitted(&registry, time(101))
        .unwrap();
    assert!(grant.ensure_fresh(time(99)).is_err());
    assert!(grant.ensure_fresh(time(105)).is_err());
    assert_eq!(grant.job(), &f.job);
    verifier
        .renew_governed_transfer(
            &mut grant,
            &query,
            "registry-client-test",
            evidence(),
            &mut registry,
            time(101),
        )
        .unwrap();
    let mut changed_query = ReferenceQuery {
        maximum_header_age_seconds: query.maximum_header_age_seconds,
        ..query
    };
    changed_query.maximum_header_age_seconds += 1;
    assert!(verifier
        .renew_governed_transfer(
            &mut grant,
            &changed_query,
            "registry-client-test",
            evidence(),
            &mut registry,
            time(101)
        )
        .is_err());
    changed_query.maximum_header_age_seconds = query.maximum_header_age_seconds;
    changed_query.intent = [91; 32];
    assert!(verifier
        .renew_governed_transfer(
            &mut grant,
            &changed_query,
            "registry-client-test",
            evidence(),
            &mut registry,
            time(101)
        )
        .is_err());
    assert!(verifier
        .renew_governed_transfer(
            &mut grant,
            &query,
            "registry-client-test",
            evidence(),
            &mut registry,
            time(105)
        )
        .is_err());

    assert!(verifier
        .admit_governed_transfer(
            f.job.clone(),
            [46; 32],
            &query,
            "registry-client-test",
            evidence(),
            &mut registry,
            time(101)
        )
        .is_err());
    let signed = verifier
        .sign_governed_transfer_result_for_rules(
            rules,
            &f.job,
            &receipt,
            &provider,
            &query,
            result_proofs(),
            time(101),
        )
        .unwrap();
    let signed_bytes = signed.bytes().to_vec();
    drop(verifier);
    let mut verifier = open("trust.sqlite");
    assert!(verifier
        .admit_governed_transfer(
            f.job.clone(),
            [46; 32],
            &query,
            "registry-client-test",
            evidence(),
            &mut registry,
            time(101)
        )
        .is_err());
    assert_eq!(
        verifier
            .sign_governed_transfer_result_for_rules(
                rules,
                &f.job,
                &receipt,
                &provider,
                &query,
                result_proofs(),
                time(101)
            )
            .unwrap()
            .bytes(),
        signed_bytes
    );
    let mut forged = receipt.clone();
    *forged.last_mut().unwrap() ^= 1;
    assert!(verifier
        .sign_governed_transfer_result_for_rules(
            rules,
            &f.job,
            &forged,
            &provider,
            &query,
            result_proofs(),
            time(101)
        )
        .is_err());
    assert!(verifier
        .sign_governed_transfer_result_for_rules(
            rules,
            &f.job,
            &receipt,
            &Identity::generate(),
            &query,
            result_proofs(),
            time(101)
        )
        .is_err());
    assert!(verifier
        .sign_governed_transfer_result_for_rules(
            rules,
            &f.job,
            &receipt,
            &provider,
            &query,
            result_proofs(),
            time(106)
        )
        .is_err());
    let description = dainet_public_application::reference::proof::verify_registry_for_rules(
        &registry_proof,
        &query.application_genesis,
        app.height(),
        &app.state_root().try_into().unwrap(),
        &original.registry_policy,
        rules,
    )
    .unwrap();
    registry
        .ingest_for_governed(&f.model, &[f.revocation.clone()], &description, 101)
        .unwrap();
    let mut revoked = open("revoked.sqlite");
    assert!(grant
        .ensure_registry_admitted(&registry, time(101))
        .is_err());
    assert!(verifier
        .renew_governed_transfer(
            &mut grant,
            &query,
            "registry-client-test",
            evidence(),
            &mut registry,
            time(101)
        )
        .is_err());
    // The earlier signed certificate cannot erase the locally observed revocation.
    assert!(revoked
        .admit_governed_transfer(
            f.job.clone(),
            [46; 32],
            &query,
            "registry-client-test",
            evidence(),
            &mut registry,
            time(101)
        )
        .is_err());
    assert_eq!(
        app.apply_ordered_block(
            &OrderedBlock {
                height: app.height() + 1,
                transactions: vec![signed_bytes]
            }
            .encode_to_vec()
        )
        .unwrap(),
        vec![dainet_public_application::Outcome::Accepted]
    );
    check_transfer_decision(rules, &mut app, &query, &f, &receipt, &dir);
    drop(verifier);
    drop(revoked);
    drop(registry);
    fs::remove_dir_all(dir).unwrap();
}

// New independent local verifier fixture at the updated synthetic head; this
// does not reset or replace the provider verifier's preserved trust journal.
fn check_transfer_decision(
    rules: u32,
    app: &mut Application,
    query: &ReferenceQuery,
    fixture: &TransferFixture,
    receipt: &[u8],
    dir: &std::path::Path,
) {
    use dainet_finality_verifier::{
        journal::{TransferAdmissionEvidence, TransferDecisionRequest},
        reference_runtime::FundedRuntimeProofs,
    };
    use dainet_settlement::service_work::TransferEvidence;
    let reviewer = &fixture.reviewers[0];
    let work = scoped_work_id(&query.intent, 2, &reviewer.public_key()).unwrap();
    let command = Control {
        genesis: fixture.job.reservation_genesis.clone(),
        issuer: reviewer.public_key().to_vec(),
        sequence: app
            .reservations()
            .account(&reviewer.public_key())
            .map_or(1, |a| a.sequence + 1),
        intent: query.intent.to_vec(),
        action: 1,
        work_id: work,
        nonce: vec![51; 32],
        result: vec![],
    };
    let start = Transaction {
        kind: 2,
        payload: Operation {
            action: Some(operation::Action::Control(SignedControl {
                signature: reviewer.sign(&control_signing_bytes(&command)).to_vec(),
                command: Some(command),
            })),
        }
        .encode_to_vec(),
    }
    .encode_to_vec();
    assert_eq!(
        app.apply_ordered_block(
            &OrderedBlock {
                height: app.height() + 1,
                transactions: vec![start],
            }
            .encode_to_vec()
        )
        .unwrap(),
        vec![dainet_public_application::Outcome::Accepted]
    );
    let validators: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|s| Validator::new(s).voting_power(1))
        .collect();
    let header = Header::new(&validators)
        .chain_id(&format!(
            "dainet-{}",
            hex::encode(&query.application_genesis[..20])
        ))
        .height(app.height() + 1)
        .time(time(102))
        .app_hash(app.state_root().try_into().unwrap());
    let generated = LightBlock::new_default_with_header(header)
        .generate()
        .unwrap();
    let block = ConsensusLightBlock::new(
        generated.signed_header,
        generated.validators,
        generated.next_validators,
        generated.provider,
    );
    let pin = Checkpoint {
        chain_id: block.signed_header.header.chain_id.clone(),
        height: app.height() + 1,
        block_hash: block.signed_header.header.hash(),
    };
    let open = || {
        DurableVerifier::open(
            &dir.join("reviewer.sqlite"),
            &pin,
            &serde_json::to_vec(&block).unwrap(),
            TrustPolicy {
                trusting_period: Duration::from_secs(200),
                clock_drift: Duration::from_secs(1),
            },
            time(103),
        )
        .unwrap()
    };
    let account = app.inclusion_proof(1, &query.payer).unwrap();
    let hold = app.inclusion_proof(2, &query.intent).unwrap();
    let assignment = app.funded_assignment_proof(&query.intent).unwrap();
    let policy = app.inclusion_proof(3, &query.policy).unwrap();
    let registry_proof = app.funded_registry_proof(&query.intent).unwrap();
    let evidence = TransferEvidence {
        version: 3,
        job: Some(fixture.job.clone()),
        receipt: receipt.to_vec(),
    };
    let admission = || TransferAdmissionEvidence {
        rules,
        proofs: FundedRuntimeProofs {
            reference: ReferenceProofs {
                account: &account,
                reservation: &hold,
                assignment: &assignment,
                policy: &policy,
            },
            registry: &registry_proof,
        },
        manifest: &fixture.manifest,
        certificate: &fixture.certificate,
    };
    let request = || TransferDecisionRequest {
        evidence: &evidence,
        role: 2,
        start_nonce: [51; 32],
        signer: reviewer,
        query,
        network: "registry-client-test",
        admission: admission(),
    };
    let mut registry = dainet_registry::Registry::open(
        &dir.join("reviewer-registry.sqlite"),
        app.registry().unwrap().policy().unwrap(),
    )
    .unwrap();
    let mut verifier = open();
    let mut bad = request();
    bad.start_nonce = [52; 32];
    assert!(verifier
        .sign_governed_transfer_decision(bad, &mut registry, time(103))
        .is_err());
    let mut bad = request();
    bad.role = 1;
    assert!(verifier
        .sign_governed_transfer_decision(bad, &mut registry, time(103))
        .is_err());
    let mut corrupt = evidence.clone();
    *corrupt.receipt.last_mut().unwrap() ^= 1;
    let mut bad = request();
    bad.evidence = &corrupt;
    assert!(verifier
        .sign_governed_transfer_decision(bad, &mut registry, time(103))
        .is_err());
    assert!(verifier
        .sign_governed_transfer_decision(request(), &mut registry, time(108))
        .is_err());
    let certificate = verifier
        .sign_governed_transfer_decision(request(), &mut registry, time(103))
        .unwrap();
    let reservation = app.reservations().reservations().next().unwrap().1;
    let original = app
        .reservations()
        .assignment_for(&fixture.job.assignment)
        .unwrap();
    validate_decision_fragment_for_rules(
        rules,
        original,
        reservation,
        1,
        app.height(),
        &certificate,
    )
    .unwrap();
    assert!(certificate.decision.as_ref().unwrap().accepted);
    assert_eq!(certificate.decision.as_ref().unwrap().provider_units, 1);
    assert!(verifier
        .sign_governed_transfer_decision(request(), &mut registry, time(103))
        .is_err());
    drop(verifier);
    let mut verifier = open();
    assert!(verifier
        .sign_governed_transfer_decision(request(), &mut registry, time(103))
        .is_err());
}

#[path = "reference/custody.rs"]
mod custody;

#[path = "support/catalog.rs"]
mod catalog;

#[test]
fn catalog_rules_preserve_fresh_funding_sequence_exclusion_and_terminal_archives() {
    funding_signing_case(9);
}
