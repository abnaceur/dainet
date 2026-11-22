//! Controlled live-engine reservation test helper. Never installed as a worker.
use anyhow::{ensure, Context, Result};
use dainet_governance::{proposal_id, transaction_signing_bytes, wire as g};
use dainet_identity::Identity;
use dainet_public_application::{journal::GovernedReferenceJournal, reference, Transaction};
use dainet_settlement::{
    reference_funding::*,
    wire::{Allocation, Line},
};
use prost::Message;
use serde_json::json;
use std::{env, fs, path::Path};
fn main() -> Result<()> {
    let args: Vec<_> = env::args().collect();
    let mode = args.get(1).context("mode")?;
    let path = Path::new(args.get(2).context("genesis path")?);
    let directory = path.parent().context("genesis directory")?;
    if matches!(
        mode.as_str(),
        "init" | "init-v2" | "init-v3" | "init-v5" | "init-v6" | "init-v7" | "init-v8" | "init-v9"
    ) {
        ensure!(args.len() == 7, "init GENESIS KEY1 KEY2 KEY3 KEY4");
        let mut members = Vec::new();
        for (i, p) in args[3..].iter().enumerate() {
            members.push(g::Member {
                operator: vec![i as u8 + 1; 32],
                key: Identity::load(Path::new(p))?.public_key().to_vec(),
            });
        }
        members.sort_by(|a, b| a.key.cmp(&b.key));
        let payer = Identity::load_or_create(&directory.join("payer.key"))?;
        Identity::load_or_create(&directory.join("provider.key"))?;
        let network = Identity::generate().public_key().to_vec();
        let mut adjudicators: Vec<_> = (0..4)
            .map(|_| Identity::generate().public_key().to_vec())
            .collect();
        adjudicators.sort();
        let registry = matches!(mode.as_str(), "init-v6" | "init-v7" | "init-v8" | "init-v9")
            .then(|| {
                dainet_registry::governed::GovernedPolicy::from_policy(&dainet_registry::Policy {
                    network: "registry-engine-test".into(),
                    proposers: vec![payer.node_id()],
                    validators: members
                        .iter()
                        .map(|m| format!("ed25519:{}", hex::encode(&m.key)))
                        .collect(),
                    quorum: 3,
                    allow_validation: false,
                })
            })
            .transpose()?;
        let registry_digest = registry
            .as_ref()
            .map(|p| p.digest())
            .transpose()?
            .unwrap_or_default();
        let genesis = reference::Genesis {
            registry,
            version: match mode.as_str() {
                "init-v9" => 9,
                "init-v8" => 8,
                "init-v7" => 7,
                "init-v6" => 6,
                "init-v5" => 5,
                "init-v3" => 3,
                "init-v2" => 2,
                _ => 1,
            },
            network: network.clone(),
            reservations: Some(ReservationGenesis {
                version: match mode.as_str() {
                    "init-v9" => 8,
                    "init-v8" => 7,
                    "init-v7" => 6,
                    "init-v6" => 5,
                    "init-v5" => 4,
                    "init-v3" => 2,
                    _ => 1,
                },
                assignment: Some(Assignment {
                    genesis: network.clone(),
                    policy: vec![2; 32],
                    epoch: 1,
                    model: vec![3; 32],
                    runtime: vec![4; 32],
                    suite: vec![5; 32],
                    reviewers: members.iter().map(|m| m.key.clone()).collect(),
                    adjudicators,
                    challenge_blocks: 2,
                    maximum_lifetime_blocks: 1000,
                    registry_policy: registry_digest,
                }),
                allocations: vec![Allocation {
                    account: payer.public_key().to_vec(),
                    amount: 20,
                }],
            }),
            governance: Some(g::Genesis {
                version: 2,
                network,
                policy: Some(g::Policy {
                    review_blocks: 2,
                    voting_blocks: 20,
                    activation_delay_blocks: 3,
                    min_members: 4,
                    max_members: 8,
                }),
                members,
            }),
        }
        .encode_to_vec();
        let app = reference::Application::from_genesis(&genesis)?;
        fs::write(path, &genesis)?;
        println!(
            "{}",
            json!({"chain_id":format!("dainet-{}",hex::encode(&app.genesis_id()[..20])),"application_genesis":hex::encode(app.genesis_id()),"payer":hex::encode(payer.public_key())})
        );
        return Ok(());
    }
    if mode == "recovery-headers" {
        ensure!(
            args.len() == 8,
            "recovery-headers GENESIS UNUSED CONFIGURED_CHECKPOINT RPC HEIGHT COUNT"
        );
        let query = dainet_consensus_adapter::finality_source::Query {
            account: [1; 32],
            policy: [2; 32],
            height: args[6].parse()?,
            maximum_headers: args[7].parse()?,
            headers_only: true,
            catalog_genesis: None,
            catalog_policies: vec![],
            watches: vec![],
        };
        let bundle = tokio::runtime::Runtime::new()?.block_on(
            dainet_consensus_adapter::finality_source::bundle(&args[5], args[4].parse()?, &query),
        )?;
        println!("{}", String::from_utf8(bundle)?);
        return Ok(());
    }
    let bytes = fs::read(path)?;
    let version = reference::Genesis::decode(bytes.as_slice())?.version;
    let controls = version >= 3;
    let rotation = version >= 5;
    let journal = GovernedReferenceJournal::open(
        Path::new(args.get(3).context("journal")?),
        &bytes,
        1_073_741_824,
    )?;
    let app = journal.state();
    let payer = Identity::load(&directory.join("payer.key"))?;
    if mode == "state" {
        let p = app
            .reservations()
            .account(&payer.public_key())
            .context("payer")?;
        println!(
            "{}",
            json!({"height":app.height(),"root":hex::encode(app.state_root()),"enabled":app.policy_admits_new_work(),"available":p.available,"sequence":p.sequence,"assignment_epoch":app.assignment().epoch,
            "catalog_enabled":app.reservations().current_assignments().map(|a|json!({"policy":hex::encode(&a.policy),"enabled":app.policy_admits_new_work_for(&a.policy)})).collect::<Vec<_>>(),"catalog_policies":app.reservations().current_assignments().map(|a|hex::encode(&a.policy)).collect::<Vec<_>>(),"retained_holds":app.reservations().reservations().count(),"retained_accounts":app.reservations().accounts().count(),"retained_assignments":app.reservations().assignments().count(),"retained_registries":app.registries().count()})
        );
        return Ok(());
    }
    if mode == "catalog-slot" {
        ensure!(version == 9, "catalog fixture requires application 9");
        let mut assignment = app.assignment().clone();
        assignment.policy = vec![80; 32];
        assignment.epoch = 1;
        assignment.model = vec![81; 32];
        assignment.runtime = vec![82; 32];
        assignment.suite = vec![83; 32];
        let output = directory.join("catalog-slot.pb");
        ensure!(!output.exists(), "catalog slot fixture exists");
        fs::write(&output, assignment.encode_to_vec())?;
        println!(
            "{}",
            json!({"path":output,"assignment":hex::encode(assignment.id()?)})
        );
        return Ok(());
    }
    if mode == "catalog-bundle" {
        ensure!(version == 9, "catalog fixture requires application 9");
        let at: u64 = args.get(4).context("catalog state height")?.parse()?;
        let state = journal.state_at(at)?;
        let policies = state
            .reservations()
            .current_assignments()
            .map(|a| a.policy.as_slice().try_into().context("catalog policy"))
            .collect::<Result<Vec<[u8; 32]>>>()?;
        let watches = state
            .reservations()
            .reservations()
            .filter_map(|(_, r)| r.funding.as_ref())
            .map(|f| {
                Ok(dainet_consensus_adapter::finality_source::Watch {
                    payer: f.payer.as_slice().try_into()?,
                    intent: f.intent.as_slice().try_into()?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let bytes = tokio::runtime::Runtime::new()?.block_on(
            dainet_consensus_adapter::finality_source::bundle(
                args.get(5).context("catalog RPC")?,
                at,
                &dainet_consensus_adapter::finality_source::Query {
                    account: payer.public_key(),
                    height: at + 1,
                    policy: [2; 32],
                    watches,
                    maximum_headers: 1,
                    headers_only: false,
                    catalog_genesis: Some(state.genesis_id().try_into()?),
                    catalog_policies: policies,
                },
            ),
        )?;
        let value: serde_json::Value = serde_json::from_slice(&bytes)?;
        let decode = |v: &serde_json::Value| -> Result<Vec<u8>> {
            Ok(hex::decode(v.as_str().context("catalog proof string")?)?)
        };
        let genesis = state.genesis_id().try_into()?;
        let root: [u8; 32] = state
            .state_root()
            .try_into()
            .map_err(|_| anyhow::anyhow!("state root length"))?;
        use dainet_public_application::reference::proof;
        let index = proof::verify_catalog_for_rules(
            &decode(&value["catalog_proof"])?,
            &genesis,
            at,
            &root,
            8,
        )?;
        let slots = value["catalog_slots"].as_array().context("catalog slots")?;
        ensure!(
            slots.len() == index.entries.len(),
            "catalog page incomplete"
        );
        for (slot, entry) in slots.iter().zip(&index.entries) {
            let assignment = proof::verify_assignment_for_rules(
                &decode(&slot["assignment_proof"])?,
                &genesis,
                at,
                &root,
                &entry.policy,
                8,
            )?;
            ensure!(
                assignment.id()? == entry.assignment
                    && slot["policy"] == hex::encode(&entry.policy),
                "catalog slot binding"
            );
            proof::verify_policy_for_rules(
                &decode(&slot["policy_proof"])?,
                &genesis,
                at,
                &root,
                &entry.policy,
                8,
            )?;
            proof::verify_registry_for_rules(
                &decode(&slot["registry_proof"])?,
                &genesis,
                at,
                &root,
                &assignment.registry_policy,
                8,
            )?;
        }
        for view in value["views"].as_array().context("catalog views")? {
            let intent = hex::decode(view["intent"].as_str().context("view intent")?)?;
            let reservation = proof::verify_reservation_for_rules(
                &decode(&view["reservation_proof"])?,
                &genesis,
                at,
                &root,
                &intent,
                8,
            )?;
            let funding = reservation.funding.as_ref().context("view funding")?;
            let assignment = proof::verify_funded_assignment_for_rules(
                &decode(&view["assignment_proof"])?,
                &genesis,
                at,
                &root,
                funding,
                8,
            )?;
            ensure!(
                view["policy"] == hex::encode(&assignment.policy),
                "funded policy routing"
            );
            proof::verify_policy_for_rules(
                &decode(&view["policy_proof"])?,
                &genesis,
                at,
                &root,
                &assignment.policy,
                8,
            )?;
            proof::verify_registry_for_rules(
                &decode(&view["registry_proof"])?,
                &genesis,
                at,
                &root,
                &assignment.registry_policy,
                8,
            )?;
        }
        println!(
            "{}",
            json!({"bundle":value,"verified_ordered_state_root":hex::encode(root),"state_height":at})
        );
        return Ok(());
    }
    if mode == "replacement" {
        ensure!(rotation, "replacement requires v5");
        let mut assignment = app.assignment().clone();
        assignment.epoch += 1;
        assignment.model = vec![81; 32];
        assignment.runtime = vec![82; 32];
        assignment.suite = vec![83; 32];
        assignment.reviewers = (0..4)
            .map(|_| Identity::generate().public_key().to_vec())
            .collect();
        assignment.reviewers.sort();
        assignment.adjudicators = (0..4)
            .map(|_| Identity::generate().public_key().to_vec())
            .collect();
        assignment.adjudicators.sort();
        let registry_path = if let Some(mut registry) = app.registry().cloned() {
            registry.validators = (0..4)
                .map(|_| Identity::generate().public_key().to_vec())
                .collect();
            registry.validators.sort();
            registry.quorum = 2;
            assignment.registry_policy = registry.digest()?;
            let output = directory.join("replacement-registry.pb");
            ensure!(!output.exists(), "registry replacement already exists");
            fs::write(&output, registry.encode_to_vec())?;
            Some(output)
        } else {
            None
        };
        let output = directory.join("replacement.pb");
        ensure!(!output.exists(), "replacement already exists");
        fs::write(&output, assignment.encode_to_vec())?;
        println!(
            "{}",
            json!({"path":output,"registry_path":registry_path,"assignment":hex::encode(assignment.id()?),
            "tx":hex::encode(Transaction {kind:3,payload:assignment.encode_to_vec()}.encode_to_vec())})
        );
        return Ok(());
    }
    if mode == "bundle" {
        let at = args.get(4).context("state height")?.parse::<u64>()?;
        let rpc = args.get(5).context("RPC address")?;
        let intent = app
            .reservations()
            .reservations()
            .find_map(|(_, r)| {
                r.funding
                    .as_ref()
                    .filter(|f| f.job == vec![12; 32])
                    .map(|f| f.intent.clone())
            })
            .context("funded bundle intent")?;
        let bundle = tokio::runtime::Runtime::new()?.block_on(
            dainet_consensus_adapter::finality_source::bundle(
                rpc,
                at,
                &dainet_consensus_adapter::finality_source::Query {
                    account: payer.public_key(),
                    height: at + 1,
                    policy: [2; 32],
                    maximum_headers: 1,
                    headers_only: false,
                    catalog_genesis: None,
                    catalog_policies: vec![],
                    watches: vec![dainet_consensus_adapter::finality_source::Watch {
                        payer: payer.public_key(),
                        intent: intent.as_slice().try_into()?,
                    }],
                },
            ),
        )?;
        println!("{}", String::from_utf8(bundle)?);
        return Ok(());
    }
    if mode == "fund" {
        let identifier: u8 = args.get(4).context("work identifier")?.parse()?;
        let provider = Identity::load(&directory.join("provider.key"))?;
        let a = if let Some(selector) = args.get(5) {
            ensure!(version == 9, "catalog funding selector");
            app.reservations()
                .current_assignment_for(&hex::decode(selector)?)?
        } else {
            app.assignment()
        };
        let mut lines = Vec::new();
        for (role, keys) in [
            (1, vec![provider.public_key().to_vec()]),
            (2, a.reviewers.clone()),
            (3, a.adjudicators.clone()),
        ] {
            for payee in keys {
                let mut work = vec![identifier; 32];
                work[0] = lines.len() as u8 + 1;
                lines.push(RoleLine {
                    role,
                    terms: Some(Line {
                        work_id: work,
                        payee,
                        policy: a.policy.clone(),
                        job_commitment: vec![identifier; 32],
                        maximum_units: 1,
                        price_numerator: if version == 9 { 1 } else { 2 },
                        price_denominator: 1,
                    }),
                });
            }
        }
        let mut f = Funding {
            version: if rotation { 2 } else { 1 },
            genesis: a.genesis.clone(),
            payer: payer.public_key().to_vec(),
            sequence: app
                .reservations()
                .account(&payer.public_key())
                .context("payer")?
                .sequence
                + 1,
            intent: vec![identifier; 32],
            assignment: a.id()?,
            job: vec![identifier; 32],
            provider: provider.public_key().to_vec(),
            lines,
            maximum_debit: if version == 9 { 9 } else { 18 },
            provider_deadline: app.height()
                + if rotation {
                    80
                } else if controls {
                    30
                } else {
                    10
                },
            review_deadline: app.height()
                + if rotation {
                    100
                } else if controls {
                    45
                } else {
                    20
                },
            final_deadline: app.height()
                + if rotation {
                    120
                } else if controls {
                    60
                } else {
                    30
                },
            reservation_genesis: app.reservations().genesis_id().to_vec(),
        };
        if version >= 8 {
            f.version = 3;
            f.intent = scoped_intent(&f)?;
            for role in &mut f.lines {
                let line = role.terms.as_mut().context("funded line")?;
                line.work_id = scoped_work_id(&f.intent, role.role, &line.payee)?;
            }
        }
        let intent = hex::encode(&f.intent);
        let tx = SignedFunding {
            signature: payer.sign(&signing_bytes(&f)).to_vec(),
            funding: Some(f),
        };
        let payload = if controls {
            Operation {
                action: Some(operation::Action::Fund(tx.encode_to_vec())),
            }
            .encode_to_vec()
        } else {
            tx.encode_to_vec()
        };
        println!(
            "{}",
            json!({"tx":hex::encode(Transaction {kind:2,payload}.encode_to_vec()),"intent":intent,"deadline":app.height()+if rotation {120} else if controls {60} else {30}})
        );
        return Ok(());
    }
    if matches!(mode.as_str(), "start" | "result" | "cancel") {
        ensure!(controls, "controls require reference v3");
        let identifier: u8 = args.get(4).context("work identifier")?.parse()?;
        let signer = Identity::load(&directory.join(if mode == "cancel" {
            "payer.key"
        } else {
            "provider.key"
        }))?;
        let funding = app
            .reservations()
            .reservations()
            .find_map(|(_, r)| r.funding.as_ref().filter(|f| f.job == vec![identifier; 32]))
            .context("funded control intent")?;
        let work = funding
            .lines
            .iter()
            .find(|r| r.role == 1)
            .and_then(|r| r.terms.as_ref())
            .context("funded provider")?
            .work_id
            .clone();
        let c = Control {
            genesis: app.reservations().genesis_id().to_vec(),
            issuer: signer.public_key().to_vec(),
            sequence: app
                .reservations()
                .account(&signer.public_key())
                .context("funded participant")?
                .sequence
                + 1,
            intent: funding.intent.clone(),
            action: match mode.as_str() {
                "start" => 1,
                "cancel" => 2,
                _ => 3,
            },
            work_id: if mode == "cancel" { vec![] } else { work },
            nonce: if mode == "cancel" {
                vec![]
            } else {
                vec![55; 32]
            },
            // Synthetic test commitment, never presented as computed output.
            result: if mode == "result" {
                vec![66; 32]
            } else {
                vec![]
            },
        };
        let payload = Operation {
            action: Some(operation::Action::Control(SignedControl {
                signature: signer.sign(&control_signing_bytes(&c)).to_vec(),
                command: Some(c),
            })),
        }
        .encode_to_vec();
        println!(
            "{}",
            json!({"tx":hex::encode(Transaction {kind:2,payload}.encode_to_vec())})
        );
        return Ok(());
    }
    let signer = Identity::load(Path::new(args.get(4).context("signer")?))?;
    let action = match mode.as_str() {
        "propose" => g::command::Action::Propose(g::Proposal {
            change: Some(g::proposal::Change::WorkPolicy(g::WorkPolicyApproval {
                policy_id: app.assignment().policy.clone(),
                revision: app
                    .governance()
                    .work_policy(&app.assignment().policy)
                    .map_or(1, |p| p.revision + 1),
                specification_root: app.assignment().id()?,
                enabled: true,
            })),
        }),
        "vote" => g::command::Action::Vote(g::Vote {
            proposal_id: hex::decode(args.get(5).context("proposal ID")?)?,
            approve: true,
        }),
        _ => anyhow::bail!("unknown mode"),
    };
    let cmd = g::Command {
        version: 2,
        genesis_id: app.governance().genesis_id().to_vec(),
        committee_id: app.governance().committee_id(),
        epoch: app.governance().epoch(),
        issuer: signer.public_key().to_vec(),
        sequence: app.governance().next_sequence(&signer.public_key())?,
        valid_from: app.height() + 1,
        valid_until: app.height() + 100,
        action: Some(action),
    };
    let id = proposal_id(&cmd);
    let tx = g::Transaction {
        signature: signer.sign(&transaction_signing_bytes(&cmd)).to_vec(),
        command: Some(cmd),
        candidate_consent: vec![],
    };
    println!(
        "{}",
        json!({"tx":hex::encode(Transaction {kind:1,payload:tx.encode_to_vec()}.encode_to_vec()),"proposal":hex::encode(id)})
    );
    Ok(())
}
