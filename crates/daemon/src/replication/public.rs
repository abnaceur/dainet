//! Owner-selected volunteer cache repair. No payment or custody authority.
use super::*;
use anyhow::ensure;
const FRAME_BUDGET: u64 = 65_540; // Existing codec's full response frame + prefix.

struct Budget(u64);
impl Budget {
    fn reserve_response(&mut self) -> bool {
        if self.0 < FRAME_BUDGET {
            return false;
        }
        self.0 -= FRAME_BUDGET;
        true
    }
}
impl Engine {
    fn public_repair_model(&self, root: &str) -> Result<manifest::Manifest> {
        ensure!(
            self.config.mode != "private"
                && self.config.sharing
                && self.config.resources.enabled
                && self
                    .config
                    .network
                    .as_ref()
                    .is_some_and(|n| n.serve_storage),
            "public cache repair requires owner contribution and storage allocation"
        );
        crate::finality::current_registry_for_model(&self.config, root)?;
        ensure!(
            self.config
                .network_profile
                .as_ref()
                .is_some_and(|p| p.reference_rules().is_ok_and(|r| r >= 5)),
            "public cache repair requires current governed admission"
        );
        // The registry's authority reader independently checks the same current
        // finalized policy. Retained certificates cannot override revocation.
        self.repair_model(root)
    }
    pub(super) async fn public_repair_cycle(&self, root: &str) -> Result<()> {
        crate::public_transfer::resource_limits(self, 0).await?;
        let model = self.public_repair_model(root)?;
        ensure!(
            self.config.replication.max_cycle_bytes >= FRAME_BUDGET,
            "public cache repair cycle must allow one bounded response frame"
        );
        let _capacity = self.content_capacity()?;
        let network = self
            .network
            .as_ref()
            .context("public cache repair network")?;
        let mut peers = network
            .snapshot()
            .peers
            .into_iter()
            .filter(|p| {
                p.connected
                    && p.signed_record_fresh
                    && !p.banned
                    && p.model_roots.iter().any(|r| r == root)
            })
            .collect::<Vec<_>>();
        peers.sort_by(|a, b| a.peer_id.cmp(&b.peer_id));
        peers.dedup_by(|a, b| a.peer_id == b.peer_id);
        let candidates = peers.len();
        let cursor = if candidates == 0 {
            0
        } else {
            *lock(&self.repair)?
                .public_cursor
                .entry(root.into())
                .or_default()
                % candidates
        };
        peers.rotate_left(cursor);
        peers.truncate(8);
        let at = work::now()?;
        let complete = lock(&self.store)?.inventory(root)?.len() == model.chunks().len();
        {
            let mut state = lock(&self.repair)?;
            let h = state.health.entry(root.into()).or_default();
            h.root = root.into();
            h.target = 1;
            h.last_check = at;
            h.scope = Some(
                "owner-local volunteer cache; no spending, earnings or independent replica claim"
                    .into(),
            );
            h.advertised_peers = Some(peers.len());
            h.verified_local_copy = Some(complete);
            h.live_replicas = usize::from(complete);
            h.error.clear();
        }
        // At most 120 seconds protects local cache between owner-approved cycles.
        // This lease grants no work execution or payment capability.
        let lease = format!(
            "blake3:{}",
            hex::encode(work::hash(format!("public-cache:{root}:{at}").as_bytes()))
        );
        lock(&self.store)?.lease(
            root,
            &lease,
            at + self.config.replication.lease_seconds.min(120),
            at,
        )?;
        if complete {
            return Ok(());
        }
        ensure!(
            !peers.is_empty(),
            "public cache donors unavailable; verified partial retained"
        );
        let mut budget = Budget(self.config.replication.max_cycle_bytes);
        let mut seen = BTreeSet::new();
        for chunk in model
            .chunks()
            .into_iter()
            .filter(|c| seen.insert(c.hash.clone()))
        {
            let mut offset = lock(&self.store)?.offset(&chunk.hash)?;
            while offset < chunk.size {
                let mut received = false;
                let mut failed = false;
                for (index, peer) in peers.iter().enumerate() {
                    crate::public_transfer::resource_limits(self, dainet_store::RANGE as u64)
                        .await?;
                    self.public_repair_model(root)?;
                    if !budget.reserve_response() {
                        ensure!(!failed,"public cache donor attempt failed; cycle budget used, verified partial retained");
                        return Ok(());
                    }
                    *lock(&self.repair)?
                        .public_cursor
                        .entry(root.into())
                        .or_default() = (cursor + index + 1) % candidates;
                    // Reserve the maximum codec frame even on lost/corrupt replies.
                    // Repeated failures cannot bypass the owner's cycle budget.
                    let reply = network
                        .transfer(Request {
                            operation: 2,
                            id: chunk.hash.clone(),
                            offset,
                            peer: peer.peer_id.clone(),
                            ..Default::default()
                        })
                        .await;
                    crate::public_transfer::resource_limits(self, dainet_store::RANGE as u64)
                        .await?;
                    self.public_repair_model(root)?;
                    let Ok(reply) = reply else {
                        failed = true;
                        continue;
                    };
                    {
                        let mut state = lock(&self.repair)?;
                        let h = state.health.entry(root.into()).or_default();
                        h.received_bytes = Some(
                            h.received_bytes
                                .unwrap_or(0)
                                .saturating_add(reply.data.len() as u64),
                        );
                    }
                    if !reply.error.is_empty()
                        || reply.data.is_empty()
                        || reply.data.len() > dainet_store::RANGE
                        || reply.data.len() as u64 > chunk.size - offset
                    {
                        failed = true;
                        continue;
                    }
                    let appended = lock(&self.store)?.append(&chunk.hash, offset, &reply.data);
                    match appended {
                        Ok(next) => {
                            *lock(&self.repair)?
                                .public_cursor
                                .entry(root.into())
                                .or_default() = (cursor + index) % candidates;
                            let copied = next.saturating_sub(offset);
                            offset = next;
                            lock(&self.repair)?
                                .health
                                .entry(root.into())
                                .or_default()
                                .repaired_bytes += copied;
                            received = true;
                            break;
                        }
                        Err(_) => {
                            failed = true;
                            offset = lock(&self.store)?.offset(&chunk.hash)?;
                        }
                    }
                }
                ensure!(
                    received,
                    "public cache donors failed; verified partial retained"
                );
            }
        }
        self.public_repair_model(root)?;
        let complete = lock(&self.store)?.inventory(root)?.len() == model.chunks().len();
        let mut state = lock(&self.repair)?;
        let h = state.health.entry(root.into()).or_default();
        h.verified_local_copy = Some(complete);
        h.live_replicas = usize::from(complete);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_attempt_reserves_the_whole_bounded_response() {
        let mut budget = Budget(FRAME_BUDGET * 2 + 17);
        assert!(budget.reserve_response());
        assert!(budget.reserve_response());
        assert!(!budget.reserve_response());
        assert_eq!(budget.0, 17);
        let mut small = Budget(FRAME_BUDGET - 1);
        assert!(!small.reserve_response());
        assert_eq!(small.0, FRAME_BUDGET - 1);
    }
}
