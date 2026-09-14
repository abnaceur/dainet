//! Local real-engine test driver; never packaged as a public authority tool.
use anyhow::{ensure, Context, Result};
use dainet_governance::{
    candidate_signing_bytes, journal::Journal, proposal_id, transaction_signing_bytes, wire::*,
};
use dainet_identity::Identity;
use prost::Message;
use serde_json::json;
use std::{env, fs, io::Read, path::Path};
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkSpec {
    provider: String,
    model: String,
    runtime: String,
    suite: String,
    prompt: String,
}
fn work_spec() -> Result<Option<WorkSpec>> {
    let Some(path) = env::var_os("DAINET_ENGINE_WORK_SPEC") else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(16385).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 16384, "test work spec size");
    let spec: WorkSpec = serde_json::from_slice(&bytes)?;
    for value in [&spec.provider, &spec.model, &spec.runtime, &spec.suite] {
        ensure!(hex::decode(value)?.len() == 32, "test work spec root size");
    }
    ensure!(
        !spec.prompt.is_empty() && spec.prompt.len() <= 4096,
        "test work prompt size"
    );
    Ok(Some(spec))
}
fn main() -> Result<()> {
    let mut args: Vec<_> = env::args().collect();
    let combined = args.get(1).is_some_and(|a| a == "--combined");
    if combined {
        args.remove(1);
    }
    let ordered = args.get(1).is_some_and(|a| a == "--ordered-start");
    if ordered {
        args.remove(1);
    }
    ensure!(
        !ordered || combined,
        "ordered starts require combined test mode"
    );
    let mode = args.get(1).context("mode")?;
    let executable = work_spec()?;
    if mode == "init" {
        ensure!(args.len() == 7, "init GENESIS KEY1 KEY2 KEY3 KEY4");
        let mut members = Vec::new();
        for (i, path) in args[3..].iter().enumerate() {
            members.push(Member {
                operator: vec![(i + 1) as u8; 32],
                key: Identity::load(Path::new(path))?.public_key().to_vec(),
            });
        }
        members.sort_by(|a, b| a.key.cmp(&b.key));
        let network = Identity::generate().public_key().to_vec();
        let genesis = Genesis {
            version: 1,
            network: network.clone(),
            policy: Some(Policy {
                review_blocks: 2,
                voting_blocks: 30,
                activation_delay_blocks: 3,
                min_members: 4,
                max_members: 8,
            }),
            members,
        };
        if combined {
            let directory = Path::new(&args[2]).parent().context("genesis parent")?;
            let payer = Identity::load_or_create(&directory.join("payer.key"))?;
            if executable.is_none() {
                let _provider = Identity::load_or_create(&directory.join("provider.key"))?;
            }
            let settlement = dainet_settlement::wire::Genesis {
                version: if ordered { 2 } else { 1 },
                network: network.clone(),
                allocations: vec![dainet_settlement::wire::Allocation {
                    account: payer.public_key().to_vec(),
                    amount: 100,
                }],
                policies: vec![dainet_settlement::wire::VerificationPolicy {
                    id: vec![1; 32],
                    work_class: 1,
                    verifiers: genesis.members.iter().map(|m| m.key.clone()).collect(),
                    suite: executable
                        .as_ref()
                        .map(|s| hex::decode(&s.suite))
                        .transpose()?
                        .unwrap_or(vec![2; 32]),
                }],
                challenge_blocks: 2,
                maximum_hold_blocks: 2000,
            };
            let complete = dainet_public_application::Genesis {
                version: if ordered { 4 } else { 3 },
                network,
                governance: Some(genesis),
                settlement: Some(settlement),
            }
            .encode_to_vec();
            let app = dainet_public_application::Application::from_genesis(&complete)?;
            fs::write(&args[2], &complete)?;
            println!(
                "{}",
                json!({"chain_id":format!("dainet-{}",hex::encode(&app.genesis_id()[..20])),"application_genesis_id":hex::encode(app.genesis_id())})
            );
        } else {
            fs::write(&args[2], genesis.encode_to_vec())?;
            println!(
                "{}",
                json!({"chain_id":format!("dainet-{}",hex::encode(&network[..20]))})
            );
        }
        return Ok(());
    }
    ensure!(args.len() >= 4, "mode GENESIS JOURNAL [KEY ARG]");
    let genesis = fs::read(&args[2])?;
    let journal = if combined {
        None
    } else {
        Some(Journal::open(Path::new(&args[3]), &genesis, 1_073_741_824)?)
    };
    let application = if combined {
        Some(dainet_public_application::journal::Journal::open(
            Path::new(&args[3]),
            &genesis,
            1_073_741_824,
        )?)
    } else {
        None
    };
    let state = if let Some(j) = &application {
        j.state().governance()
    } else {
        journal.as_ref().unwrap().state()
    };
    let root = application
        .as_ref()
        .map(|j| j.state().state_root())
        .unwrap_or_else(|| state.state_root());
    let payer = if combined {
        Some(Identity::load(
            &Path::new(&args[2]).parent().unwrap().join("payer.key"),
        )?)
    } else {
        None
    };
    let balance = application.as_ref().map(|j| {
        j.state()
            .settlement()
            .available(&payer.as_ref().unwrap().public_key())
    });
    let holds = application.as_ref().map(|j| {
        [11_u8, 12].map(|id| {
            j.state()
                .settlement()
                .hold(&[id; 32])
                .map(|h| json!({"closed":h.closed,"cancelled":h.cancelled,"remaining":h.remaining,"started":h.lines.first().is_some_and(|l|l.started.is_some()),"claim_deadline":h.terms.as_ref().map(|t|t.claim_deadline)}))
        })
    });
    if mode == "start-credit" {
        use dainet_settlement::wire as c;
        ensure!(
            ordered && (args.len() == 5 || args.len() == 6),
            "test-only ordered start GENESIS JOURNAL BYTE [LOCAL_START_HEX]"
        );
        let identifier = args[4].parse::<u8>()?;
        let app = application.as_ref().unwrap().state();
        let provider = Identity::load(&if executable.is_some() {
            Path::new("/var/lib/dainet/identity.key").to_path_buf()
        } else {
            Path::new(&args[2]).parent().unwrap().join("provider.key")
        })?;
        if let Some(spec) = &executable {
            ensure!(
                hex::decode(&spec.provider)? == provider.public_key(),
                "wrong installed test provider"
            );
        }
        let hold = app
            .settlement()
            .hold(&[identifier; 32])
            .context("funded hold")?;
        let mut start = c::Start {
            intent: vec![identifier; 32],
            line: hold.lines[0].terms.clone(),
            nonce: Identity::generate().public_key().to_vec(),
            claim_deadline: hold.terms.as_ref().context("hold terms")?.claim_deadline,
        };
        if args.len() == 6 {
            ensure!(args[5].len() <= 4096, "start request bound");
            let bytes = hex::decode(&args[5])?;
            let supplied = c::Start::decode(bytes.as_slice())?;
            ensure!(
                supplied.encode_to_vec() == bytes
                    && supplied.intent == start.intent
                    && supplied.line == start.line
                    && supplied.claim_deadline == start.claim_deadline
                    && supplied.nonce.len() == 32
                    && supplied.nonce.iter().any(|n| *n != 0),
                "local start differs from funded line"
            );
            start = supplied;
        }
        let command = c::Command {
            genesis: app.settlement().genesis_id().to_vec(),
            issuer: provider.public_key().to_vec(),
            sequence: app.settlement().next_sequence(&provider.public_key())?,
            valid_until: start.claim_deadline,
            action: Some(c::command::Action::Start(start.clone())),
        };
        let transaction = c::Transaction {
            signature: provider
                .sign(&dainet_settlement::transaction_signing_bytes(&command))
                .to_vec(),
            command: Some(command),
        };
        println!(
            "{}",
            json!({"tx":hex::encode(dainet_public_application::Transaction{kind:2,payload:transaction.encode_to_vec()}.encode_to_vec()), "start":hex::encode(start.encode_to_vec())})
        );
        return Ok(());
    }
    if mode == "spend" || mode == "cancel-credit" {
        use dainet_settlement::wire as c;
        ensure!(
            combined && args.len() == 5,
            "combined spend/cancel GENESIS JOURNAL BYTE"
        );
        let identifier = args[4].parse::<u8>()?;
        let app = application.as_ref().unwrap().state();
        let payer = payer.as_ref().unwrap();
        let provider = if let Some(spec) = &executable {
            hex::decode(&spec.provider)?
        } else {
            Identity::load(&Path::new(&args[2]).parent().unwrap().join("provider.key"))?
                .public_key()
                .to_vec()
        };
        let work_policy = dainet_finality_verifier::work::WorkPolicy {
            application_genesis: app.genesis_id().to_vec(),
            provider: provider.clone(),
            policy: vec![1; 32],
            suite: executable
                .as_ref()
                .map(|s| hex::decode(&s.suite))
                .transpose()?
                .unwrap_or(vec![2; 32]),
            model: executable
                .as_ref()
                .map(|s| hex::decode(&s.model))
                .transpose()?
                .unwrap_or(vec![4; 32]),
            runtime: executable
                .as_ref()
                .map(|s| hex::decode(&s.runtime))
                .transpose()?
                .unwrap_or(vec![5; 32]),
            maximum_header_age_seconds: 30,
            minimum_claim_lead_blocks: 3,
        };
        let prompt = executable
            .as_ref()
            .map(|s| s.prompt.as_str())
            .unwrap_or("Test-only funded reference job; no inference is claimed");
        let job =
            dainet_finality_verifier::work::ReferenceJob::new(&work_policy, prompt.into(), 20)?;
        let action = if mode == "spend" {
            c::command::Action::Open(c::OpenHold {
                intent: vec![identifier; 32],
                lines: vec![c::Line {
                    work_id: vec![identifier; 32],
                    payee: provider.clone(),
                    policy: vec![1; 32],
                    job_commitment: job.commitment().to_vec(),
                    maximum_units: 20,
                    price_numerator: 3,
                    price_denominator: 1,
                }],
                maximum_debit: 60,
                claim_deadline: state.height()
                    + if ordered {
                        if executable.is_some() {
                            160
                        } else {
                            80
                        }
                    } else {
                        1000
                    },
                expiry: state.height()
                    + if ordered {
                        if executable.is_some() {
                            210
                        } else {
                            130
                        }
                    } else {
                        1050
                    },
            })
        } else {
            c::command::Action::Cancel(c::Cancel {
                intent: vec![identifier; 32],
            })
        };
        let command = c::Command {
            genesis: app.settlement().genesis_id().to_vec(),
            issuer: payer.public_key().to_vec(),
            sequence: app.settlement().next_sequence(&payer.public_key())?,
            valid_until: state.height() + 500,
            action: Some(action),
        };
        let tx = c::Transaction {
            signature: payer
                .sign(&dainet_settlement::transaction_signing_bytes(&command))
                .to_vec(),
            command: Some(command),
        };
        println!(
            "{}",
            json!({"tx":hex::encode(dainet_public_application::Transaction{kind:2,payload:tx.encode_to_vec()}.encode_to_vec()), "policy":hex::encode(work_policy.encode_to_vec()), "provider":hex::encode(&work_policy.provider), "prompt":prompt, "intent":hex::encode([identifier;32]), "payer":hex::encode(payer.public_key())})
        );
        return Ok(());
    }
    if mode == "state" {
        println!(
            "{}",
            json!({"height":state.height(),"root":hex::encode(root),"epoch":state.epoch(),"payer_available":balance,"payer_key":payer.as_ref().map(|p|hex::encode(p.public_key())),"holds":holds,"verification_epoch":application.as_ref().map(|j|j.state().settlement().verification_epoch()),
            "members":state.members().len(),"pending":state.proposals().map(|p|json!({"id":hex::encode(&p.id),"start":p.vote_start,"end":p.vote_end,"activation":p.activation,"votes":p.votes.len()})).collect::<Vec<_>>() })
        );
        return Ok(());
    }
    ensure!(args.len() == 6, "propose/vote GENESIS JOURNAL KEY ARG");
    let issuer = Identity::load(Path::new(&args[4]))?;
    let candidate = if mode == "propose" {
        Some(Identity::load(Path::new(&args[5]))?)
    } else {
        None
    };
    let action = match mode.as_str() {
        "propose" => command::Action::Propose(Proposal {
            change: Some(proposal::Change::Membership(MembershipChange {
                remove: vec![],
                add: Some(Member {
                    operator: vec![9; 32],
                    key: candidate.as_ref().unwrap().public_key().to_vec(),
                }),
                evidence: vec![8; 32],
            })),
        }),
        "vote" => command::Action::Vote(Vote {
            proposal_id: hex::decode(&args[5])?,
            approve: true,
        }),
        _ => anyhow::bail!("unknown test driver mode"),
    };
    let command = Command {
        version: 1,
        genesis_id: state.genesis_id().to_vec(),
        committee_id: state.committee_id(),
        epoch: state.epoch(),
        issuer: issuer.public_key().to_vec(),
        sequence: state.next_sequence(&issuer.public_key())?,
        valid_from: state.height() + 1,
        valid_until: state.height() + 100,
        action: Some(action),
    };
    let id = proposal_id(&command);
    let tx = Transaction {
        signature: issuer.sign(&transaction_signing_bytes(&command)).to_vec(),
        candidate_consent: candidate
            .map(|c| c.sign(&candidate_signing_bytes(&command)).to_vec())
            .unwrap_or_default(),
        command: Some(command),
    };
    println!(
        "{}",
        json!({"tx":hex::encode(if combined {dainet_public_application::Transaction{kind:1,payload:tx.encode_to_vec()}.encode_to_vec()}else{tx.encode_to_vec()}),"proposal_id":hex::encode(id)})
    );
    Ok(())
}
