//! Unprivileged courier. Broker responses are fetch hints, never execution grants.
use anyhow::{ensure, Context, Result};
use dainet_api::Config;
use dainet_protocol::runtime::{Event, RegistryUpdate, Request};
use prost::Message;
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::net::UnixStream;

pub(crate) static BROKER_UPDATE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Progress {
    pub height: u64,
    profile_fingerprint: String,
    #[serde(default)]
    pub retirements: Vec<RetirementHint>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RetirementHint {
    pub payer: String,
    pub intent: String,
}

pub(crate) async fn exchange(purpose: u32, update: &RegistryUpdate) -> Result<u64> {
    exchange_at(Path::new(crate::runtime_broker::SOCKET), purpose, update).await
}

async fn exchange_at(path: &Path, purpose: u32, update: &RegistryUpdate) -> Result<u64> {
    Ok(exchange_progress_at(path, purpose, update).await?.height)
}
pub(crate) async fn progress(update: &RegistryUpdate) -> Result<Progress> {
    exchange_progress_at(Path::new(crate::runtime_broker::SOCKET), 3, update).await
}
async fn exchange_progress_at(
    path: &Path,
    purpose: u32,
    update: &RegistryUpdate,
) -> Result<Progress> {
    tokio::time::timeout(Duration::from_secs(10), async {
        let mut stream = UnixStream::connect(path).await?;
        let request = Request {
            version: 1,
            purpose,
            certificate: update.encode_to_vec(),
            ..Default::default()
        };
        crate::runtime_broker::write_registry_control(&mut stream, &request).await?;
        let reply: Event = crate::runtime_broker::read(&mut stream).await?;
        ensure!(
            reply
                == Event {
                    version: 1,
                    kind: 4,
                    text: reply.text.clone(),
                    ..Default::default()
                },
            "broker registry response rejected: {}",
            reply.error
        );
        let progress: Progress = serde_json::from_str(&reply.text)?;
        ensure!(
            progress.height > 0 && progress.profile_fingerprint == update.profile_fingerprint,
            "broker registry response scope"
        );
        ensure!(
            progress.retirements.len() <= 8,
            "broker retirement hint count"
        );
        let mut seen = std::collections::BTreeSet::new();
        for hint in &progress.retirements {
            ensure!(
                seen.insert(&hint.intent),
                "duplicate broker retirement hint"
            );
            for key in [&hint.payer, &hint.intent] {
                ensure!(
                    key.len() == 64 && hex::encode(hex::decode(key)?) == *key,
                    "broker retirement hint encoding"
                );
            }
        }
        Ok(progress)
    })
    .await
    .context("broker registry courier timeout")?
}

pub(crate) fn start(
    config: Arc<Config>,
    network: Option<dainet_p2p::Handle>,
    account: [u8; 32],
) -> Option<tokio::task::JoinHandle<()>> {
    let enabled = config.mode != "private"
        && config
            .network_profile
            .as_ref()
            .is_some_and(|profile| profile.reference_rules().is_ok_and(|rules| rules >= 5));
    enabled.then(|| tokio::spawn(async move {
        let mut initial = None;
        let mut interval = tokio::time::interval(Duration::from_secs(5));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            // Fixed content services execute in the bounded daemon path. Keep
            // the CPU broker courier only for current or draining CPU scopes.
            // The independent finality worker supplies this projection. Do not
            // start a CPU broker courier on unknown or stale service authority.
            let Ok(Some(state)) = crate::finality::settlement_state(&config) else { continue; };
            {
                let cpu = |assignment: &dainet_settlement::reference_funding::Assignment| {
                    assignment.runtime == dainet_reference_execution::runtime_root()
                        && assignment.suite == dainet_reference_execution::suite_root()
                };
                if !state.current.iter().any(|s| s.policy_enabled && cpu(&s.assignment)) && !state.reservations.iter().any(|r| {
                    r.remaining > 0 && r.funding.as_ref().is_some_and(|f|
                        state.assignment_for(f).is_ok_and(cpu))
                }) { continue; }
            }
            let result = tokio::time::timeout(Duration::from_secs(45),
                crate::finality::relay_runtime_registry(&config, network.as_ref(), account, &mut initial)).await;
            if let Err(error) = result.context("broker registry relay cycle timeout").and_then(|v| v) {
                eprintln!("{}", serde_json::json!({"event":"runtime_registry_relay_error", "error":error.to_string()}));
            }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn control_socket_checks_response_scope_and_keeps_worker_frame_bound() {
        let directory = std::env::temp_dir().join(format!(
            "dainet-relay-{}",
            hex::encode(rand::random::<[u8; 16]>())
        ));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("broker.sock");
        let listener = tokio::net::UnixListener::bind(&path).unwrap();
        let update = RegistryUpdate {
            profile_fingerprint: "42".repeat(32),
            checkpoint: vec![7; 70_000],
            ..Default::default()
        };
        let task = tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            for index in 0..4 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let size = stream.read_u32().await.unwrap() as usize;
                assert!(size > 65536);
                let mut bytes = vec![0; size];
                stream.read_exact(&mut bytes).await.unwrap();
                let request = Request::decode(bytes.as_slice()).unwrap();
                assert_eq!(request.purpose, 3);
                let fingerprint = if index == 1 { "43" } else { "42" }.repeat(32);
                let mut reply = Event {
                    version: 1,
                    kind: 4,
                    text: serde_json::json!({"height":12,"profile_fingerprint":fingerprint})
                        .to_string(),
                    ..Default::default()
                };
                if index == 2 {
                    reply.receipt = vec![1];
                }
                if index == 3 {
                    reply.kind = 3;
                    reply.error = "runtime_busy".into();
                }
                crate::runtime_broker::write(&mut stream, &reply)
                    .await
                    .unwrap();
            }
        });
        assert_eq!(exchange_at(&path, 3, &update).await.unwrap(), 12);
        for _ in 0..3 {
            assert!(exchange_at(&path, 3, &update).await.is_err());
        }
        task.await.unwrap();
        let mut sink = tokio::io::sink();
        let request = Request {
            version: 1,
            purpose: 2,
            certificate: update.encode_to_vec(),
            ..Default::default()
        };
        assert!(crate::runtime_broker::write(&mut sink, &request)
            .await
            .is_err());
        crate::runtime_broker::write_registry_control(&mut sink, &request)
            .await
            .unwrap();
        let mut inference = request.clone();
        inference.prompt = "forbidden".into();
        assert!(
            crate::runtime_broker::write_registry_control(&mut sink, &inference)
                .await
                .is_err()
        );
        let oversized = RegistryUpdate {
            checkpoint: vec![0; dainet_protocol::runtime::MAX_REGISTRY_UPDATE],
            ..update
        };
        let request = Request {
            certificate: oversized.encode_to_vec(),
            ..request
        };
        assert!(
            crate::runtime_broker::write_registry_control(&mut sink, &request)
                .await
                .is_err()
        );
        std::fs::remove_dir_all(directory).unwrap();
    }
}
