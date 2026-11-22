//! Exact historical certificate recovery after fresh funded-scope verification.
use crate::runtime_client::Engine;
use anyhow::{bail, ensure, Context, Result};
use dainet_registry::{governed::GovernedPolicy, Bundle};
use dainet_store::{manifest::Manifest, rpc};
use prost::Message;
use std::{collections::BTreeSet, time::Duration};

fn certificate(engine: &Engine, model: &Manifest, description: &GovernedPolicy) -> Result<Vec<u8>> {
    let records = engine
        .registry
        .as_ref()
        .context("registry unavailable")?
        .lock()
        .map_err(|_| anyhow::anyhow!("registry lock"))?
        .records_for_governed(&model.id()?, description)?;
    let bytes = Bundle { records }.encode_to_vec();
    dainet_registry::admitted_certificate(
        &description.policy()?,
        model,
        &bytes,
        dainet_scheduler::now()?,
    )?;
    Ok(bytes)
}

struct History {
    root: String,
    total: Option<u64>,
    records: Vec<Vec<u8>>,
    seen: BTreeSet<Vec<u8>>,
    bytes: usize,
}
impl History {
    fn new(root: String) -> Self {
        Self {
            root,
            total: None,
            records: vec![],
            seen: BTreeSet::new(),
            bytes: 0,
        }
    }
    fn append(&mut self, reply: rpc::Response) -> Result<bool> {
        ensure!(
            reply.error.is_empty() && reply.data.len() <= 8 * (dainet_registry::MAX_RECORD + 4),
            "registry page error or size"
        );
        let bundle = Bundle::decode(reply.data.as_slice())?;
        ensure!(
            reply.ids == [self.root.clone()]
                && bundle.encode_to_vec() == reply.data
                && reply.total <= 64
                && self.total.is_none_or(|total| total == reply.total)
                && bundle.records.len() <= 8
                && reply.next_offset == (self.records.len() + bundle.records.len()) as u64
                && reply.next_offset <= reply.total
                && (reply.next_offset == reply.total || !bundle.records.is_empty()),
            "registry page scope, bounds or progress"
        );
        for record in &bundle.records {
            ensure!(
                record.len() <= dainet_registry::MAX_RECORD && self.seen.insert(record.clone()),
                "registry record size or duplicate"
            );
        }
        self.bytes += reply.data.len();
        ensure!(self.bytes <= 49152, "registry certificate size");
        self.total = Some(reply.total);
        self.records.extend(bundle.records);
        Ok(reply.next_offset == reply.total)
    }
}

/// Only called with the original description returned by prepare_funded_runtime.
/// A peer digest/history is never itself authority. The caller bounds the entire
/// proof preparation plus recovery and retains the broker-update lock.
pub(crate) async fn recover(
    engine: &Engine,
    model: &Manifest,
    description: &GovernedPolicy,
) -> Result<Vec<u8>> {
    if let Ok(bytes) = certificate(engine, model, description) {
        return Ok(bytes);
    }
    let network = engine
        .network
        .as_ref()
        .context("historical registry peers unavailable")?;
    let mut peers = network
        .snapshot()
        .peers
        .into_iter()
        .filter(|p| p.connected && p.signed_record_fresh && !p.banned)
        .map(|p| p.peer_id)
        .collect::<Vec<_>>();
    peers.sort();
    peers.dedup();
    peers.truncate(8);
    let root = model.id()?;
    let digest = description.digest()?;
    for peer in peers {
        let mut history = History::new(root.clone());
        let fetched: Result<()> = async {
            for _ in 0..8 {
                let reply = tokio::time::timeout(
                    Duration::from_secs(3),
                    network.transfer(rpc::Request {
                        operation: 4,
                        id: root.clone(),
                        offset: history.records.len() as u64,
                        data: digest.clone(),
                        peer: peer.clone(),
                        ..Default::default()
                    }),
                )
                .await
                .context("registry peer timeout")??;
                if history.append(reply)? {
                    return Ok(());
                }
            }
            bail!("registry history page bound")
        }
        .await;
        if fetched.is_err() || history.records.is_empty() {
            continue;
        }
        // A complete page sequence is atomically validated/merged; an omitted
        // revocation in another response cannot erase a locally retained one.
        let imported = engine
            .registry
            .as_ref()
            .context("registry unavailable")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?
            .ingest_for_governed(
                model,
                &history.records,
                description,
                dainet_scheduler::now()?,
            );
        if imported.is_err() {
            continue;
        }
        if let Ok(bytes) = certificate(engine, model, description) {
            return Ok(bytes);
        }
    }
    bail!("original funded registry certificate unavailable or not admitted")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn page(root: &str, total: u64, next: u64, records: Vec<Vec<u8>>) -> rpc::Response {
        rpc::Response {
            ids: vec![root.into()],
            total,
            next_offset: next,
            data: Bundle { records }.encode_to_vec(),
            ..Default::default()
        }
    }
    #[test]
    fn history_rejects_scope_changes_stalls_duplicates_and_unbounded_pages() {
        let first = page("root", 2, 1, vec![vec![1]]);
        let second = page("root", 2, 2, vec![vec![2]]);
        let mut history = History::new("root".into());
        assert!(!history.append(first.clone()).unwrap());
        assert!(history.append(second.clone()).unwrap());
        assert_eq!(history.records, vec![vec![1], vec![2]]);
        let mut bad = vec![
            page("other", 2, 2, vec![vec![2]]),
            page("root", 3, 2, vec![vec![2]]),
            page("root", 2, 1, vec![]),
            page("root", 2, 2, vec![vec![1]]),
            page("root", 2, 3, vec![vec![2]]),
        ];
        let mut noncanonical = second.clone();
        noncanonical.data.extend_from_slice(&[16, 1]);
        bad.push(noncanonical);
        let mut error = second;
        error.error = "unavailable".into();
        bad.push(error);
        for reply in bad {
            let mut history = History::new("root".into());
            assert!(!history.append(first.clone()).unwrap());
            assert!(history.append(reply).is_err());
        }
        for reply in [
            page("root", 65, 1, vec![vec![1]]),
            page("root", 1, 1, vec![vec![1; 2049]]),
            page("root", 9, 9, (0..9).map(|i| vec![i]).collect()),
        ] {
            assert!(History::new("root".into()).append(reply).is_err());
        }
        let mut history = History::new("root".into());
        for batch in 0..3 {
            let records = (0..8).map(|i| vec![batch * 8 + i; 2048]).collect();
            let result = history.append(page("root", 24, u64::from((batch + 1) * 8), records));
            if batch < 2 {
                assert!(!result.unwrap());
            } else {
                assert!(result.is_err());
            }
        }
    }
}
