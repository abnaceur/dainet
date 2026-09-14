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
    if matches!(mode.as_str(), "init" | "init-v2" | "init-v3") {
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
        let genesis = reference::Genesis {
            version: match mode.as_str() {
                "init-v3" => 3,
                "init-v2" => 2,
                _ => 1,
            },
            network: network.clone(),
            reservations: Some(ReservationGenesis {
                version: if mode == "init-v3" { 2 } else { 1 },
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
    let bytes = fs::read(path)?;
    let controls = reference::Genesis::decode(bytes.as_slice())?.version == 3;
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
            json!({"height":app.height(),"root":hex::encode(app.state_root()),"enabled":app.policy_admits_new_work(),"available":p.available,"sequence":p.sequence})
        );
        return Ok(());
    }
    if mode == "fund" {
        let identifier: u8 = args.get(4).context("work identifier")?.parse()?;
        let provider = Identity::load(&directory.join("provider.key"))?;
        let a = app.assignment();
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
                        price_numerator: 2,
                        price_denominator: 1,
                    }),
                });
            }
        }
        let f = Funding {
            version: 1,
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
            maximum_debit: 18,
            provider_deadline: app.height() + if controls { 30 } else { 10 },
            review_deadline: app.height() + if controls { 45 } else { 20 },
            final_deadline: app.height() + if controls { 60 } else { 30 },
            reservation_genesis: app.reservations().genesis_id().to_vec(),
        };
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
            json!({"tx":hex::encode(Transaction {kind:2,payload}.encode_to_vec()),"deadline":app.height()+if controls {60} else {30}})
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
        let mut work = vec![identifier; 32];
        work[0] = 1;
        let c = Control {
            genesis: app.reservations().genesis_id().to_vec(),
            issuer: signer.public_key().to_vec(),
            sequence: app
                .reservations()
                .account(&signer.public_key())
                .context("funded participant")?
                .sequence
                + 1,
            intent: vec![identifier; 32],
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
