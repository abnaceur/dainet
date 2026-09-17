use crate::{finality, runtime_client::Engine};
use anyhow::{ensure, Result};
use dainet_protocol::settlement::Artifact;
use dainet_settlement::reference_funding::{
    aggregate_decision_fragments, operation, DecisionCertificate, Operation,
};
use prost::Message;
use std::collections::{HashMap, HashSet};

fn canonical<M: Message + Default>(bytes: &[u8]) -> Result<M> {
    let value = M::decode(bytes)?;
    ensure!(
        value.encode_to_vec() == bytes,
        "noncanonical settlement inbox item"
    );
    Ok(value)
}

async fn process(engine: &Engine, completed: &mut HashSet<(Vec<u8>, u32)>) -> Result<()> {
    let Some(state) = finality::settlement_state(&engine.config)? else {
        return Ok(());
    };
    let inbox = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .settlement_inbox(dainet_scheduler::now()?)?;
    let mut fragments: HashMap<(Vec<u8>, u32), Vec<DecisionCertificate>> = HashMap::new();
    for item in inbox {
        let phase = match item.operation {
            62 => 1,
            65 => 2,
            _ => continue,
        };
        let artifact: Artifact = canonical(&item.artifact)?;
        let certificate: DecisionCertificate = canonical(&artifact.payload)?;
        fragments
            .entry((item.intent, phase))
            .or_default()
            .push(certificate);
    }
    for ((intent, phase), votes) in fragments {
        if completed.contains(&(intent.clone(), phase)) {
            continue;
        }
        let Some(reservation) = state.reservations.iter().find(|reservation| {
            reservation
                .funding
                .as_ref()
                .is_some_and(|funding| funding.intent == intent)
        }) else {
            continue;
        };
        let certificate = match aggregate_decision_fragments(
            &state.assignment,
            reservation,
            phase,
            state.height,
            &votes,
        ) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let action = if phase == 1 {
            operation::Action::Review(certificate)
        } else {
            operation::Action::Adjudicate(certificate)
        };
        finality::submit_operation(
            &engine.config,
            &intent,
            Operation {
                action: Some(action),
            },
        )
        .await?;
        completed.insert((intent, phase));
    }
    Ok(())
}

pub fn start(engine: Engine) -> Option<tokio::task::JoinHandle<()>> {
    (engine.config.mode != "private" && engine.config.consensus_rpc.is_some()).then(|| {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut completed = HashSet::new();
            loop {
                interval.tick().await;
                if let Err(error) = process(&engine, &mut completed).await {
                    eprintln!(
                        "{}",
                        serde_json::json!({"event":"settlement_worker_error","error":error.to_string()})
                    );
                }
            }
        })
    })
}
