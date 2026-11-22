use crate::runtime_client::Engine;
use anyhow::{Context, Result};
use dainet_accounting::credits::{self, Ledger, Object};
use dainet_store::rpc::{Request, Response};
use prost::Message;
use std::sync::{Arc, Mutex};
pub struct Hold {
    ledger: Arc<Mutex<Ledger>>,
    id: String,
}
impl Drop for Hold {
    fn drop(&mut self) {
        if let Ok(mut ledger) = self.ledger.lock() {
            let _ = ledger.release(&self.id);
        }
    }
}
impl Engine {
    pub fn refresh_credits(&self) -> Result<()> {
        if self.config.mode != "private" {
            // Retained private evidence is history, never a public reward source.
            return Ok(());
        }
        let Some(ledger) = &self.ledger else {
            return Ok(());
        };
        let receipts = self
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("job lock"))?
            .receipts()?;
        for receipt in receipts {
            if receipt.ack.is_empty() {
                continue;
            }
            let key = dainet_scheduler::hash(&receipt.receipt);
            if self
                .credit_seen
                .lock()
                .map_err(|_| anyhow::anyhow!("credit cache"))?
                .contains(&key)
            {
                continue;
            }
            let r = dainet_scheduler::receipt(&receipt.receipt)?;
            if r.pricing_version == 2 {
                ledger
                    .lock()
                    .map_err(|_| anyhow::anyhow!("credit lock"))?
                    .ingest(
                        &Object {
                            custody: None,
                            work: Some(receipt),
                            grant: None,
                        }
                        .encode_to_vec(),
                    )?;
            }
            self.credit_seen
                .lock()
                .map_err(|_| anyhow::anyhow!("credit cache"))?
                .insert(key);
        }
        let Some(registry) = &self.registry else {
            return Ok(());
        };
        let roots = self
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?
            .list()?;
        for root in roots {
            let manifest = self
                .store
                .lock()
                .map_err(|_| anyhow::anyhow!("store lock"))?
                .manifest(&root)?;
            let model = dainet_store::manifest::verify(&manifest)?;
            let registry = registry
                .lock()
                .map_err(|_| anyhow::anyhow!("registry lock"))?;
            if registry.status(&model, dainet_scheduler::now()?)?.state != "admitted" {
                continue;
            }
            let (policy, records) = registry.records_with_policy(&root)?;
            let certificate = dainet_registry::Bundle { records }.encode_to_vec();
            let key = dainet_scheduler::hash(&certificate);
            if self
                .credit_seen
                .lock()
                .map_err(|_| anyhow::anyhow!("credit cache"))?
                .contains(&key)
            {
                continue;
            }
            let objects = credits::validation_objects(&manifest, &certificate, &policy)?;
            drop(registry);
            for object in objects {
                ledger
                    .lock()
                    .map_err(|_| anyhow::anyhow!("credit lock"))?
                    .ingest(&object)?;
            }
            self.credit_seen
                .lock()
                .map_err(|_| anyhow::anyhow!("credit cache"))?
                .insert(key);
        }
        Ok(())
    }
    pub fn reserve_credits(&self, id: &str, parent: &str, amount: u64) -> Result<Hold> {
        self.refresh_credits()?;
        let ledger = self
            .ledger
            .as_ref()
            .context("credit policy requires registry")?
            .clone();
        ledger
            .lock()
            .map_err(|_| anyhow::anyhow!("credit lock"))?
            .reserve(&self.identity.node_id(), id, parent, amount)?;
        Ok(Hold {
            ledger,
            id: id.into(),
        })
    }
    pub fn credit_rpc(&self, r: &Request) -> Result<Response> {
        if self.config.mode != "private" && r.operation == 42 {
            anyhow::bail!("public credits require finalized funded settlement; private evidence import is disabled");
        }
        self.refresh_credits()?;
        let mut ledger = self
            .ledger
            .as_ref()
            .context("credit policy requires registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("credit lock"))?;
        if !r.path.is_empty()
            || !r.peer.is_empty()
            || (r.operation != 42 && !r.data.is_empty())
            || (r.operation != 41 && r.offset != 0)
            || (r.operation != 40 && !r.id.is_empty())
        {
            anyhow::bail!("invalid credit RPC");
        }
        match r.operation {
            40 => {
                let account = if r.id.is_empty() {
                    self.identity.node_id()
                } else {
                    dainet_p2p::node_peer(&r.id)?;
                    r.id.clone()
                };
                Ok(Response {
                    data: serde_json::to_vec(&ledger.balance(&account)?)?,
                    ..Default::default()
                })
            }
            41 => {
                let (page, total) = ledger.page(r.offset)?;
                Ok(Response {
                    next_offset: r.offset + page.objects.len() as u64,
                    total,
                    data: page.encode_to_vec(),
                    ..Default::default()
                })
            }
            42 => {
                let added = ledger.ingest(&r.data)?;
                Ok(Response {
                    data: serde_json::to_vec(&serde_json::json!({"inserted":added}))?,
                    ..Default::default()
                })
            }
            _ => anyhow::bail!("unsupported credit operation"),
        }
    }
}

impl Engine {
    pub fn reputation_report(&self, node: &str) -> Result<dainet_reputation::Report> {
        dainet_p2p::node_peer(node)?;
        self.refresh_credits()?;
        let evidence = if let Some(ledger) = &self.ledger {
            ledger
                .lock()
                .map_err(|_| anyhow::anyhow!("credit lock"))?
                .reputation_evidence()?
        } else {
            vec![]
        };
        self.observe_peers()?;
        let at = dainet_scheduler::now()?;
        let rep = self
            .reputation
            .lock()
            .map_err(|_| anyhow::anyhow!("reputation lock"))?;
        rep.report(node, &evidence, &self.config.reputation, at)
    }
    pub fn observe_peers(&self) -> Result<()> {
        let at = dainet_scheduler::now()?;
        let mut rep = self
            .reputation
            .lock()
            .map_err(|_| anyhow::anyhow!("reputation lock"))?;
        if let Some(network) = &self.network {
            for peer in network.snapshot().peers {
                if peer.banned {
                    continue;
                }
                rep.observe(
                    &peer.node_id,
                    "availability",
                    if peer.connected && peer.signed_record_fresh {
                        100
                    } else {
                        0
                    },
                    at,
                )?;
                if peer.connected && peer.signed_record_fresh {
                    rep.observe(
                        &peer.node_id,
                        "performance",
                        (10000 / (100 + peer.latency_ms.min(100000))) as u32,
                        at,
                    )?;
                }
            }
        }
        Ok(())
    }
    pub fn check_registry_role(&self, bytes: &[u8]) -> Result<()> {
        anyhow::ensure!(
            bytes.len() <= dainet_registry::MAX_RECORD,
            "registry record size"
        );
        let record = dainet_registry::Record::decode(bytes)?;
        let root = &record.body.as_ref().context("registry record body")?.root;
        let policy = self
            .registry
            .as_ref()
            .context("registry required")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?
            .current_policy_for(root)?;
        let b = dainet_registry::verify(bytes, &policy, dainet_scheduler::now()?)?;
        let threshold = if b.kind == 1 {
            self.config.reputation.proposer_contribution_units
        } else if b.kind == 2 {
            self.config.reputation.validator_agreements
        } else {
            0
        };
        if threshold > 0 {
            let report = self.reputation_report(&dainet_accounting::credits::node(&b.issuer))?;
            let evidence = if b.kind == 1 {
                report.contribution_units
            } else {
                report.validation_agreements
            };
            if evidence < u64::from(threshold) {
                anyhow::bail!("reputation role threshold not met; reconcile contribution history");
            }
        }
        Ok(())
    }
}
