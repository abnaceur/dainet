use dainet_consensus_adapter::{transport::read_frame, Adapter};
use dainet_governance::wire::{Genesis, Member, Policy};
use dainet_identity::Identity;
use prost::Message;
use std::{
    fs,
    io::Write,
    os::unix::{fs::PermissionsExt, net::UnixStream},
};
use tendermint_proto::v0_38::abci::{request, response, *};
fn genesis() -> Vec<u8> {
    let mut members: Vec<_> = (1..=4)
        .map(|i| Member {
            operator: vec![i; 32],
            key: Identity::generate().public_key().to_vec(),
        })
        .collect();
    members.sort_by(|a, b| a.key.cmp(&b.key));
    Genesis {
        version: 1,
        network: vec![3; 32],
        policy: Some(Policy {
            review_blocks: 2,
            voting_blocks: 4,
            activation_delay_blocks: 2,
            min_members: 4,
            max_members: 8,
        }),
        members,
    }
    .encode_to_vec()
}
fn finalize(height: i64, hash: u8) -> Request {
    Request {
        value: Some(request::Value::FinalizeBlock(RequestFinalizeBlock {
            height,
            hash: vec![hash; 32].into(),
            ..Default::default()
        })),
    }
}
fn commit(app: &mut Adapter) {
    app.handle(Request {
        value: Some(request::Value::Commit(RequestCommit {})),
    })
    .unwrap();
}
#[test]
fn staged_finalization_commit_restart_and_conflict() {
    let root = std::env::temp_dir().join(format!(
        "dainet-abci-{}",
        hex::encode(Identity::generate().public_key())
    ));
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    let path = root.join("app.db");
    let genesis = genesis();
    let mut app = Adapter::open(&path, &genesis, 1_048_576).unwrap();
    let before = app.state().state_root();
    let response = app.handle(finalize(1, 1)).unwrap();
    assert_eq!(app.state().height(), 0);
    assert_eq!(app.state().state_root(), before);
    assert_eq!(app.handle(finalize(1, 1)).unwrap(), response);
    assert!(app.handle(finalize(1, 2)).is_err());
    drop(app); // uncommitted FinalizeBlock must replay, not appear durable
    let mut app = Adapter::open(&path, &genesis, 1_048_576).unwrap();
    assert_eq!(app.state().height(), 0);
    assert_eq!(app.handle(finalize(1, 1)).unwrap(), response);
    commit(&mut app);
    let committed = app.state().state_root();
    commit(&mut app);
    drop(app);
    let mut app = Adapter::open(&path, &genesis, 1_048_576).unwrap();
    assert_eq!(app.state().height(), 1);
    assert_eq!(app.state().state_root(), committed);
    assert!(app.handle(finalize(1, 1)).is_err());
    app.handle(finalize(2, 2)).unwrap();
    commit(&mut app);
    drop(app);
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn unsupported_proofs_versions_and_invalid_proposals_fail_closed() {
    let mut app = Adapter::open(std::path::Path::new(":memory:"), &genesis(), 1_048_576).unwrap();
    assert!(app.handle(Request { value: None }).is_err());
    assert!(app
        .handle(Request {
            value: Some(request::Value::Info(RequestInfo::default()))
        })
        .is_err());
    let r = app
        .handle(Request {
            value: Some(request::Value::Query(RequestQuery {
                prove: true,
                ..Default::default()
            })),
        })
        .unwrap();
    assert!(
        matches!(r.value,Some(response::Value::Query(q)) if q.code != 0 && q.proof_ops.is_none())
    );
    let r = app
        .handle(Request {
            value: Some(request::Value::ProcessProposal(RequestProcessProposal {
                height: 1,
                txs: vec![vec![0; 4097].into()],
                ..Default::default()
            })),
        })
        .unwrap();
    assert!(matches!(r.value,Some(response::Value::ProcessProposal(q)) if q.status == 2));
    let r = app
        .handle(Request {
            value: Some(request::Value::PrepareProposal(RequestPrepareProposal {
                height: 1,
                max_tx_bytes: 4096,
                txs: vec![vec![0; 4097].into()],
                ..Default::default()
            })),
        })
        .unwrap();
    assert!(matches!(r.value,Some(response::Value::PrepareProposal(q)) if q.txs.is_empty()));
    assert_eq!(app.state().height(), 0);
}
#[test]
fn bounded_socket_framing_rejects_before_payload_allocation() {
    for bytes in [
        vec![0],
        vec![0x81, 0],
        vec![0xff, 0xff, 0xff, 0x7f],
        vec![0x80; 5],
    ] {
        let (mut a, mut b) = UnixStream::pair().unwrap();
        a.write_all(&bytes).unwrap();
        drop(a);
        assert!(read_frame(&mut b).is_err());
    }
    let bytes = Request {
        value: Some(request::Value::Flush(RequestFlush {})),
    }
    .encode_length_delimited_to_vec();
    let (mut a, mut b) = UnixStream::pair().unwrap();
    a.write_all(&bytes).unwrap();
    assert!(Request::decode(read_frame(&mut b).unwrap().as_slice())
        .unwrap()
        .value
        .is_some());
}

#[test]
fn proof_queries_expose_committed_state_only_and_reject_unsupported_requests() {
    use dainet_public_application::{proof::verify_account, Genesis as Combined};
    use dainet_settlement::wire as s;
    let governance = Genesis::decode(genesis().as_slice()).unwrap();
    let key = Identity::generate().public_key();
    let genesis = Combined {
        version: 3,
        network: governance.network.clone(),
        settlement: Some(s::Genesis {
            version: 1,
            network: governance.network.clone(),
            allocations: vec![s::Allocation {
                account: key.to_vec(),
                amount: 100,
            }],
            policies: vec![],
            challenge_blocks: 2,
            maximum_hold_blocks: 100,
        }),
        governance: Some(governance),
    }
    .encode_to_vec();
    let mut app =
        Adapter::open_combined(std::path::Path::new(":memory:"), &genesis, 1_048_576).unwrap();
    let query = |app: &mut Adapter, height, prove, path: &str| {
        let r = app
            .handle(Request {
                value: Some(request::Value::Query(RequestQuery {
                    data: key.to_vec().into(),
                    path: path.into(),
                    height,
                    prove,
                })),
            })
            .unwrap();
        match r.value.unwrap() {
            response::Value::Query(q) => q,
            _ => panic!("wrong response"),
        }
    };
    app.handle(finalize(1, 1)).unwrap();
    let q = query(&mut app, 0, true, "/dainet/account/v1");
    assert_eq!(q.code, 0);
    assert_eq!(q.height, 0);
    let a = app.application().unwrap();
    let genesis: [u8; 32] = a.genesis_id().try_into().unwrap();
    assert_eq!(
        verify_account(&q.value, &genesis, 0, &app.root().try_into().unwrap(), &key)
            .unwrap()
            .available,
        100
    );
    assert_ne!(query(&mut app, 1, true, "/dainet/account/v1").code, 0);
    commit(&mut app);
    assert_eq!(query(&mut app, 1, true, "/dainet/account/v1").code, 0);
    assert_ne!(query(&mut app, 1, false, "/dainet/account/v1").code, 0);
    assert_ne!(query(&mut app, 1, true, "/unknown").code, 0);
    assert_ne!(query(&mut app, 2, true, "/dainet/account/v1").code, 0);
}

fn reference_backend_case(version: u32) {
    use dainet_governance::{proposal_id, transaction_signing_bytes, wire as g};
    use dainet_settlement::{
        reference_funding::{Assignment, ReservationGenesis},
        wire::Allocation,
    };
    use tendermint_proto::v0_38::{
        crypto::{public_key, PublicKey},
        types::{BlockParams, ConsensusParams},
    };
    let mut keys: Vec<_> = (0..4).map(|_| Identity::generate()).collect();
    keys.sort_by_key(Identity::public_key);
    let mut governance = Genesis::decode(genesis().as_slice()).unwrap();
    governance.version = 2;
    for (member, key) in governance.members.iter_mut().zip(&keys) {
        member.key = key.public_key().to_vec();
    }
    let mut adjudicators: Vec<_> = (0..4)
        .map(|_| Identity::generate().public_key().to_vec())
        .collect();
    adjudicators.sort();
    let registry = (version >= 6).then(|| {
        dainet_registry::governed::GovernedPolicy::from_policy(&dainet_registry::Policy {
            network: "catalog-adapter-test".into(),
            proposers: vec![keys[0].node_id()],
            validators: keys.iter().map(Identity::node_id).collect(),
            quorum: 3,
            allow_validation: false,
        })
        .unwrap()
    });
    let genesis = dainet_public_application::reference::Genesis {
        registry: registry.clone(),
        version,
        network: governance.network.clone(),
        governance: Some(governance.clone()),
        reservations: Some(ReservationGenesis {
            version: if version >= 3 { version - 1 } else { 1 },
            assignment: Some(Assignment {
                genesis: governance.network.clone(),
                policy: vec![2; 32],
                epoch: 1,
                model: vec![3; 32],
                runtime: vec![4; 32],
                suite: vec![5; 32],
                reviewers: keys.iter().map(|k| k.public_key().to_vec()).collect(),
                adjudicators,
                challenge_blocks: 2,
                maximum_lifetime_blocks: 100,
                registry_policy: registry
                    .as_ref()
                    .map(|p| p.digest().unwrap())
                    .unwrap_or_default(),
            }),
            allocations: vec![Allocation {
                account: Identity::generate().public_key().to_vec(),
                amount: 100,
            }],
        }),
    }
    .encode_to_vec();
    let root = std::env::temp_dir().join(format!(
        "dainet-reference-abci-{}",
        hex::encode(keys[0].public_key())
    ));
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    let path = root.join("app.db");
    let mut app = Adapter::open_reference(&path, &genesis, 1_048_576).unwrap();
    let initial =
        dainet_public_application::reference::Application::from_genesis(&genesis).unwrap();
    let init = |mode: &str, app: &Adapter| Request {
        value: Some(request::Value::InitChain(RequestInitChain {
            chain_id: app.chain_id().into(),
            initial_height: 1,
            app_state_bytes: serde_json::to_vec(&serde_json::json!({mode:hex::encode(&genesis)}))
                .unwrap()
                .into(),
            validators: keys
                .iter()
                .map(|k| ValidatorUpdate {
                    pub_key: Some(PublicKey {
                        sum: Some(public_key::Sum::Ed25519(k.public_key().to_vec())),
                    }),
                    power: 1,
                })
                .collect(),
            consensus_params: Some(ConsensusParams {
                block: Some(BlockParams {
                    max_bytes: 524_288,
                    max_gas: -1,
                }),
                ..Default::default()
            }),
            ..Default::default()
        })),
    };
    assert!(app.handle(init("application_genesis", &app)).is_err());
    app.handle(init("reference_genesis", &app)).unwrap();
    assert!(app.application().is_none());
    let command = |app: &Adapter, i: usize, action: g::command::Action| g::Command {
        version: 2,
        genesis_id: app.state().genesis_id().to_vec(),
        committee_id: app.state().committee_id(),
        epoch: app.state().epoch(),
        issuer: keys[i].public_key().to_vec(),
        sequence: app.state().next_sequence(&keys[i].public_key()).unwrap(),
        valid_from: app.state().height() + 1,
        valid_until: app.state().height() + 20,
        action: Some(action),
    };
    let signed = |cmd: g::Command, i: usize| {
        dainet_public_application::Transaction {
            kind: 1,
            payload: g::Transaction {
                signature: keys[i].sign(&transaction_signing_bytes(&cmd)).to_vec(),
                command: Some(cmd),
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
                policy_id: initial.assignment().policy.clone(),
                revision: 1,
                specification_root: initial.assignment().id().unwrap(),
                enabled: true,
            })),
        }),
    );
    let id = proposal_id(&proposal);
    let mut proposal = Some(signed(proposal, 0));
    for height in 1..=9 {
        let txs: Vec<_> = if height == 1 {
            vec![proposal.take().unwrap()]
        } else if height == 3 {
            (0..3)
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
                .collect()
        } else {
            vec![]
        };
        let before = app.root();
        let reply = app
            .handle(Request {
                value: Some(request::Value::FinalizeBlock(RequestFinalizeBlock {
                    height,
                    hash: vec![height as u8; 32].into(),
                    txs: txs.into_iter().map(Into::into).collect(),
                    ..Default::default()
                })),
            })
            .unwrap();
        assert_eq!(before, app.root());
        assert!(
            matches!(reply.value,Some(response::Value::FinalizeBlock(r)) if r.tx_results.iter().all(|t|t.code==0))
        );
        commit(&mut app);
    }
    assert!(app.state().work_policy(&[2; 32]).unwrap().enabled);
    if version >= 2 {
        let historical = app
            .handle(Request {
                value: Some(request::Value::Query(RequestQuery {
                    prove: true,
                    path: "/dainet/reference/assignment/v1".into(),
                    data: vec![2; 32].into(),
                    height: 8,
                })),
            })
            .unwrap();
        assert!(
            matches!(historical.value,Some(response::Value::Query(r)) if r.code == 0 && r.height == 8)
        );
        for height in 10..=74 {
            app.handle(Request {
                value: Some(request::Value::FinalizeBlock(RequestFinalizeBlock {
                    height,
                    hash: vec![height as u8; 32].into(),
                    ..Default::default()
                })),
            })
            .unwrap();
            commit(&mut app);
        }
    }
    let committed = app.root();
    drop(app);
    let mut app = Adapter::open_reference(&path, &genesis, 1_048_576).unwrap();
    assert_eq!(app.root(), committed);
    let committed_height = if version >= 2 { 74 } else { 9 };
    assert_eq!(app.state().height(), committed_height);
    if version >= 2 {
        let historical = app
            .handle(Request {
                value: Some(request::Value::Query(RequestQuery {
                    prove: true,
                    path: "/dainet/reference/assignment/v1".into(),
                    data: vec![2; 32].into(),
                    height: 8,
                })),
            })
            .unwrap();
        assert!(
            matches!(historical.value,Some(response::Value::Query(r)) if r.code == 0 && r.height == 8)
        );
    }
    let reply = app
        .handle(Request {
            value: Some(request::Value::Query(RequestQuery {
                prove: true,
                path: "/dainet/account/v1".into(),
                data: vec![1; 32].into(),
                height: 0,
            })),
        })
        .unwrap();
    assert!(matches!(reply.value,Some(response::Value::Query(r)) if r.code!=0));
    let reply = app
        .handle(Request {
            value: Some(request::Value::Query(RequestQuery {
                prove: true,
                path: "/dainet/reference/policy/v1".into(),
                data: vec![2; 32].into(),
                height: 0,
            })),
        })
        .unwrap();
    let response::Value::Query(reply) = reply.value.unwrap() else {
        panic!("query response")
    };
    if version >= 2 {
        assert_eq!(reply.code, 0);
        let policy = dainet_public_application::reference::proof::verify_policy_for_rules(
            &reply.value,
            &initial.genesis_id().try_into().unwrap(),
            committed_height,
            &committed.clone().try_into().unwrap(),
            &[2; 32],
            if version == 9 { 8 } else { 1 },
        )
        .unwrap();
        assert!(policy.enabled);
    } else {
        assert_ne!(reply.code, 0);
    }
    if version == 9 {
        for (path, key) in [
            (
                "/dainet/reference/catalog/v1",
                initial.genesis_id().to_vec(),
            ),
            ("/dainet/reference/current-registry/v1", vec![2; 32]),
        ] {
            let result = app
                .handle(Request {
                    value: Some(request::Value::Query(RequestQuery {
                        prove: true,
                        path: path.into(),
                        data: key.into(),
                        height: 0,
                    })),
                })
                .unwrap();
            let Some(response::Value::Query(reply)) = result.value else {
                panic!("query response");
            };
            assert_eq!(reply.code, 0);
            let network = initial.genesis_id().try_into().unwrap();
            let root = committed.clone().try_into().unwrap();
            if path.ends_with("catalog/v1") {
                let index = dainet_public_application::reference::proof::verify_catalog_for_rules(
                    &reply.value,
                    &network,
                    committed_height,
                    &root,
                    8,
                )
                .unwrap();
                assert_eq!(index.entries.len(), 1);
                assert_eq!(
                    index.entries[0].assignment,
                    initial.assignment().id().unwrap()
                );
            } else {
                let registry = registry.as_ref().unwrap();
                let actual =
                    dainet_public_application::reference::proof::verify_registry_for_rules(
                        &reply.value,
                        &network,
                        committed_height,
                        &root,
                        &registry.digest().unwrap(),
                        8,
                    )
                    .unwrap();
                assert_eq!(&actual, registry);
            }
        }
    }
    drop(app);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn governed_reference_backend_requires_explicit_genesis_and_commits_policy_durably() {
    reference_backend_case(1);
}
#[test]
fn reference_v2_queries_return_verifiable_committed_policy() {
    reference_backend_case(2);
}

#[test]
fn catalog_backend_commits_and_recovers_explicit_rules_eight_proofs() {
    reference_backend_case(9);
}
