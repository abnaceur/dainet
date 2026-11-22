//! Complete, bounded discovery assembled under one already authenticated head.
//! The protected display cache never grants funding or runtime permission.
use super::*;
use dainet_finality_verifier::reference::{
    CatalogPageProofs, CatalogQuery, CurrentReferenceProofs,
};

const MAX_CATALOG_BYTES: usize = 2 * MAX_RESPONSE;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SlotProofs {
    policy: String,
    pub(super) assignment_proof: String,
    pub(super) policy_proof: String,
    pub(super) registry_proof: String,
}

/// Previously discovered policy IDs are bounded query hints only. Every returned
/// page must still verify against the new complete index and authenticated head.
pub(super) fn routing_policies(config: &Config) -> Result<Vec<[u8; 32]>> {
    let stored: StoredCatalog = serde_json::from_slice(
        &read_private(
            &config.data_dir.join("public-catalog.json"),
            MAX_CATALOG_BYTES,
        )?
        .context("catalog hint missing")?,
    )?;
    ensure!(
        Some(stored.profile_fingerprint.as_str()) == config.trusted_profile_fingerprint.as_deref(),
        "catalog hint profile"
    );
    let index = dainet_public_application::reference::proof::CatalogIndex::decode(
        hex::decode(stored.index)?.as_slice(),
    )?;
    ensure!(
        index.version == 1 && (1..=8).contains(&index.entries.len()),
        "catalog hint page bound"
    );
    let policies = index
        .entries
        .iter()
        .map(|e| {
            e.policy
                .as_slice()
                .try_into()
                .context("catalog hint policy length")
        })
        .collect::<Result<Vec<[u8; 32]>>>()?;
    ensure!(
        policies.windows(2).all(|p| p[0] < p[1])
            && policies.iter().all(|p| p.iter().any(|b| *b != 0)),
        "catalog hint order/value"
    );
    Ok(policies)
}

/// Fresh exact-slot proofs for a locally approved funding request. Final signing
/// separately binds these to the approved assignment, payer and finite budget.
pub(super) async fn selected(
    config: &Config,
    network: &dainet_p2p::Handle,
    account: [u8; 32],
    policy: [u8; 32],
    bundles: &[Bundle],
) -> Result<SlotProofs> {
    let profile = config.network_profile.as_ref().context("catalog profile")?;
    ensure!(profile.reference_rules()? == 8, "catalog funding rules");
    let height = durable_height(config, bundles)?;
    let genesis = hex32(&profile.genesis_hash, "catalog genesis")?;
    let default = hex32(&profile.work_policy, "catalog default")?;
    for peer in &profile.finality_peers {
        if *peer == format!("ed25519:{}", hex::encode(account)) {
            continue;
        }
        let Ok(mut page) = fetch_peer(
            network,
            profile,
            peer,
            account,
            height,
            default,
            &[],
            1,
            Some((genesis, &[policy])),
        )
        .await
        else {
            continue;
        };
        ensure!(
            page.catalog_slots.len() == 1 && page.catalog_slots[0].policy == hex::encode(policy),
            "selected catalog page scope"
        );
        let mut verifier = verifier(config, &page)?;
        let slot = page.catalog_slots.remove(0);
        let assignment = hex::decode(&slot.assignment_proof)?;
        let approval = hex::decode(&slot.policy_proof)?;
        let registry = hex::decode(&slot.registry_proof)?;
        verifier.reference_catalog_page_for_rules(
            8,
            &CatalogQuery {
                application_genesis: genesis,
                maximum_header_age_seconds: profile.maximum_header_age_seconds,
            },
            &[policy],
            CatalogPageProofs {
                index: &hex::decode(&page.catalog_proof)?,
                slots: &[CurrentReferenceProofs {
                    assignment: &assignment,
                    policy: &approval,
                    registry: &registry,
                }],
            },
            now()?.0,
        )?;
        return Ok(slot);
    }
    anyhow::bail!("selected catalog proofs unavailable")
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredSlot {
    assignment: String,
    registry: String,
    policy_enabled: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredCatalog {
    version: u32,
    profile_fingerprint: String,
    application_genesis: String,
    header_height: u64,
    header_hash: String,
    index: String,
    slots: Vec<StoredSlot>,
}

#[derive(Clone)]
pub struct CurrentSlot {
    pub assignment: dainet_settlement::reference_funding::Assignment,
    pub registry: Option<dainet_registry::governed::GovernedPolicy>,
    pub policy_enabled: bool,
}

fn verifier(config: &Config, bundle: &Bundle) -> Result<DurableVerifier> {
    let profile = config.network_profile.as_ref().context("catalog profile")?;
    open_verifier(
        config,
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &serde_json::to_vec(&bundle.checkpoint_light_block)?,
        TrustPolicy {
            trusting_period: Duration::from_secs(profile.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
        now()?.0,
    )
}

pub(super) async fn refresh(
    config: &Config,
    network: &dainet_p2p::Handle,
    account: [u8; 32],
    bundles: &[Bundle],
) -> Result<serde_json::Value> {
    let profile = config.network_profile.as_ref().context("catalog profile")?;
    ensure!(profile.reference_rules()? == 8, "catalog rules");
    let bundle = bundles
        .iter()
        .min_by_key(|b| b.light_blocks.len())
        .context("catalog source")?;
    let genesis = hex32(&profile.genesis_hash, "catalog genesis")?;
    let query = CatalogQuery {
        application_genesis: genesis,
        maximum_header_age_seconds: profile.maximum_header_age_seconds,
    };
    // Close the local verifier before network awaits. Reopen and check its exact
    // head and freshness after every page has arrived; elapsed time grants nothing.
    let (index, head) = {
        let mut verifier = verifier(config, bundle)?;
        let catalog = verifier.reference_catalog_for_rules(
            8,
            &query,
            &hex::decode(&bundle.catalog_proof)?,
            now()?.0,
        )?;
        (catalog.index().clone(), verifier.checkpoint())
    };
    if read(config, head.height, &head.block_hash.to_string()).is_ok() {
        return Ok(serde_json::from_slice(
            &read_private(
                &config.data_dir.join("public-catalog.json"),
                MAX_CATALOG_BYTES,
            )?
            .context("cached catalog missing")?,
        )?);
    }
    let policies = index
        .entries
        .iter()
        .map(|entry| {
            entry
                .policy
                .as_slice()
                .try_into()
                .context("catalog policy length")
        })
        .collect::<Result<Vec<[u8; 32]>>>()?;
    let peers: Vec<_> = profile
        .finality_peers
        .iter()
        .filter(|node| **node != format!("ed25519:{}", hex::encode(account)))
        .collect();
    ensure!(!peers.is_empty(), "catalog proof peers unavailable");
    let default_policy = hex32(&profile.work_policy, "catalog default policy")?;
    let chunks: Vec<_> = policies.chunks(8).enumerate().collect();
    let mut pages = Vec::with_capacity(chunks.len());
    if bundle.catalog_slots.len() == policies.len()
        && bundle
            .catalog_slots
            .iter()
            .zip(&policies)
            .all(|(s, p)| s.policy == hex::encode(p))
    {
        pages.push((policies.clone(), bundle.clone()));
    } else {
        for pair in chunks.chunks(2) {
            let mut pending = futures::stream::FuturesOrdered::new();
            for &(page_number, requested) in pair {
                let peers = &peers;
                let head = &head;
                pending.push_back(async move {
                    for attempt in 0..peers.len().min(3) {
                        let peer = peers[(page_number + attempt) % peers.len()];
                        if let Ok(page) = fetch_peer(
                            network,
                            profile,
                            peer,
                            account,
                            head.height,
                            default_policy,
                            &[],
                            1,
                            Some((genesis, requested)),
                        )
                        .await
                        {
                            return Ok((requested.to_vec(), page));
                        }
                    }
                    anyhow::bail!("catalog page unavailable")
                });
            }
            while let Some(page) = pending.next().await {
                pages.push(page?);
            }
        }
    }
    let mut verifier = verifier(config, bundle)?;
    ensure!(
        verifier.checkpoint().height == head.height
            && verifier.checkpoint().block_hash == head.block_hash,
        "catalog head changed during paging"
    );
    let mut stored = Vec::with_capacity(policies.len());
    let mut total = 0_usize;
    for (requested, page) in pages {
        ensure!(
            page.schema_version == 5
                && page.catalog_slots.len() == requested.len()
                && page
                    .catalog_slots
                    .iter()
                    .zip(&requested)
                    .all(|(s, p)| s.policy == hex::encode(p)),
            "catalog page response selection"
        );
        let index_proof = hex::decode(&page.catalog_proof)?;
        let decoded = page
            .catalog_slots
            .iter()
            .map(|slot| {
                let decode = |value: &str| -> Result<Vec<u8>> {
                    ensure!(
                        value.len() <= 2 * dainet_public_application::reference::proof::MAX_PROOF,
                        "catalog slot proof size"
                    );
                    Ok(hex::decode(value)?)
                };
                Ok((
                    decode(&slot.assignment_proof)?,
                    decode(&slot.policy_proof)?,
                    decode(&slot.registry_proof)?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        total += index_proof.len()
            + decoded
                .iter()
                .map(|(a, p, r)| a.len() + p.len() + r.len())
                .sum::<usize>();
        ensure!(total <= MAX_CATALOG_BYTES, "catalog aggregate proof bound");
        let proofs = decoded
            .iter()
            .map(|(assignment, policy, registry)| CurrentReferenceProofs {
                assignment,
                policy,
                registry,
            })
            .collect::<Vec<_>>();
        let verified = verifier.reference_catalog_page_for_rules(
            8,
            &query,
            &requested,
            CatalogPageProofs {
                index: &index_proof,
                slots: &proofs,
            },
            now()?.0,
        )?;
        ensure!(
            verified.catalog().index() == &index,
            "catalog pages changed index"
        );
        for slot in verified.slots() {
            ensure!(
                slot.registry()
                    .is_none_or(|r| r.network == profile.network_id),
                "catalog registry network"
            );
            stored.push(StoredSlot {
                assignment: hex::encode(slot.assignment().encode_to_vec()),
                registry: slot
                    .registry()
                    .map(|r| hex::encode(r.encode_to_vec()))
                    .unwrap_or_default(),
                policy_enabled: slot.policy_enabled(),
            });
        }
    }
    ensure!(stored.len() == index.entries.len(), "incomplete catalog");
    let stored = StoredCatalog {
        version: 1,
        profile_fingerprint: config
            .trusted_profile_fingerprint
            .clone()
            .context("catalog profile pin")?,
        application_genesis: profile.genesis_hash.clone(),
        header_height: head.height,
        header_hash: head.block_hash.to_string(),
        index: hex::encode(index.encode_to_vec()),
        slots: stored,
    };
    let value = serde_json::to_value(stored)?;
    // This separate file is only a routing hint/cache. Readers of current
    // authority use the copy atomically embedded in public-finality.json.
    persist(&config.data_dir.join("public-catalog.json"), &value)?;
    Ok(value)
}

/// The caller must first authenticate freshness/status of its protected finality
/// snapshot and pass that exact head. This is display/selection, never execution.
pub(super) fn read(config: &Config, height: u64, hash: &str) -> Result<Vec<CurrentSlot>> {
    let bytes = read_private(
        &config.data_dir.join("public-catalog.json"),
        MAX_CATALOG_BYTES,
    )?
    .context("complete current catalog unavailable")?;
    read_projection(config, &serde_json::from_slice(&bytes)?, height, hash)
}
pub(crate) fn read_projection(
    config: &Config,
    value: &serde_json::Value,
    height: u64,
    hash: &str,
) -> Result<Vec<CurrentSlot>> {
    let profile = config.network_profile.as_ref().context("catalog profile")?;
    let stored: StoredCatalog = serde_json::from_value(value.clone())?;
    ensure!(
        stored.version == 1
            && stored.header_height == height
            && stored.header_hash == hash
            && stored.application_genesis == profile.genesis_hash
            && Some(stored.profile_fingerprint.as_str())
                == config.trusted_profile_fingerprint.as_deref(),
        "catalog is stale or outside pinned scope"
    );
    let bytes = hex::decode(&stored.index)?;
    let index =
        dainet_public_application::reference::proof::CatalogIndex::decode(bytes.as_slice())?;
    ensure!(
        index.encode_to_vec() == bytes
            && index.version == 1
            && (1..=64).contains(&index.entries.len())
            && index.entries.len() == stored.slots.len()
            && index.entries.windows(2).all(|e| e[0].policy < e[1].policy),
        "stored catalog index"
    );
    stored
        .slots
        .into_iter()
        .zip(index.entries)
        .map(|(slot, entry)| {
            let bytes = hex::decode(slot.assignment)?;
            ensure!(bytes.len() <= 2048, "stored catalog assignment bound");
            let assignment =
                dainet_settlement::reference_funding::Assignment::decode(bytes.as_slice())?;
            assignment.validate_for_rules(8)?;
            ensure!(
                assignment.encode_to_vec() == bytes
                    && assignment.id()? == entry.assignment
                    && assignment.policy == entry.policy
                    && assignment.genesis == hex32(&profile.genesis_hash, "catalog genesis")?,
                "stored catalog relationship"
            );
            let registry = if slot.registry.is_empty() {
                None
            } else {
                let r =
                    dainet_registry::governed::GovernedPolicy::parse(&hex::decode(slot.registry)?)?;
                ensure!(
                    r.digest()? == assignment.registry_policy && r.network == profile.network_id,
                    "stored catalog registry"
                );
                Some(r)
            };
            ensure!(
                !slot.policy_enabled || registry.is_some(),
                "enabled catalog slot lacks registry"
            );
            Ok(CurrentSlot {
                assignment,
                registry,
                policy_enabled: slot.policy_enabled,
            })
        })
        .collect()
}

/// Unprivileged courier only: these root checks bound routing; the broker must
/// independently authenticate the entire update against its own witnessed head.
pub(super) async fn broker_pages(
    profile: &dainet_api::public_profile::NetworkProfile,
    network: &dainet_p2p::Handle,
    account: [u8; 32],
    update: &mut dainet_protocol::runtime::RegistryUpdate,
) -> Result<()> {
    if profile.reference_rules()? != 8 {
        return Ok(());
    }
    let head = decode_light_block_json(update.primary.last().context("broker catalog head")?)?;
    let height = head.height().value();
    let root: [u8; 32] = head.signed_header.header.app_hash.as_bytes().try_into()?;
    let genesis = hex32(&profile.genesis_hash, "broker catalog genesis")?;
    let index = dainet_public_application::reference::proof::verify_catalog_for_rules(
        &update.catalog,
        &genesis,
        height.checked_sub(1).context("catalog height")?,
        &root,
        8,
    )?;
    let policies = index
        .entries
        .iter()
        .map(|e| {
            e.policy
                .as_slice()
                .try_into()
                .context("broker catalog policy")
        })
        .collect::<Result<Vec<[u8; 32]>>>()?;
    if update.catalog_slots.len() == index.entries.len() {
        return Ok(());
    }
    update.catalog_slots.clear();
    let peers: Vec<_> = profile
        .finality_peers
        .iter()
        .filter(|p| **p != format!("ed25519:{}", hex::encode(account)))
        .collect();
    ensure!(!peers.is_empty(), "broker catalog peers unavailable");
    let default = hex32(&profile.work_policy, "broker default policy")?;
    for (page_number, requested) in policies.chunks(8).enumerate() {
        let mut selected = None;
        for attempt in 0..peers.len().min(3) {
            if let Ok(page) = fetch_peer(
                network,
                profile,
                peers[(page_number + attempt) % peers.len()],
                account,
                height,
                default,
                &[],
                1,
                Some((genesis, requested)),
            )
            .await
            {
                selected = Some(page);
                break;
            }
        }
        let page = selected.context("broker catalog page unavailable")?;
        ensure!(
            page.catalog_proof == hex::encode(&update.catalog)
                && page.catalog_slots.len() == requested.len()
                && page
                    .catalog_slots
                    .iter()
                    .zip(requested)
                    .all(|(s, p)| s.policy == hex::encode(p)),
            "broker catalog page scope"
        );
        for slot in page.catalog_slots {
            update
                .catalog_slots
                .push(dainet_protocol::runtime::RegistrySlotProofs {
                    assignment: hex::decode(slot.assignment_proof)?,
                    policy: hex::decode(slot.policy_proof)?,
                    registry: hex::decode(slot.registry_proof)?,
                });
            ensure!(
                update.encoded_len() <= dainet_protocol::runtime::MAX_REGISTRY_UPDATE,
                "broker complete catalog control bound"
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_catalog_cache_binds_head_profile_and_exact_selection() {
        let owner = dainet_identity::Identity::generate();
        let (app, _, _) = super::super::admission_tests::funded_application(&owner.public_key(), 8);
        let assignment = app.assignment().clone();
        let path = std::env::temp_dir().join(format!(
            "dainet-catalog-cache-{}",
            hex::encode(owner.public_key())
        ));
        fs::create_dir(&path).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let mut config = Config::system();
        config.data_dir = path.clone();
        config.trusted_profile_fingerprint = Some("22".repeat(32));
        config.network_profile = Some(NetworkProfile {
            schema_version: 8,
            kind: "invited-testnet".into(),
            network_id: "funded-broker-test".into(),
            genesis_hash: hex::encode(app.genesis_id()),
            chain_id: format!("dainet-{}", hex::encode(&app.genesis_id()[..20])),
            checkpoint_height: 2,
            trusted_checkpoint: "33".repeat(32),
            trust_period_seconds: 100,
            maximum_header_age_seconds: 30,
            reservation_genesis: hex::encode(app.reservations().genesis_id()),
            work_policy: hex::encode(&assignment.policy),
            protocol: "/dainet/identify/7".into(),
            bootstrap: vec![],
            relays: vec![],
            finality_sources: vec![],
            finality_peers: vec![],
            registry_policy: None,
            invited_nodes: vec![],
        });
        let index = dainet_public_application::reference::proof::CatalogIndex {
            version: 1,
            entries: vec![dainet_public_application::reference::proof::CatalogEntry {
                policy: assignment.policy.clone(),
                assignment: assignment.id().unwrap(),
            }],
        };
        // Storage/selection fixtures only: this test does not claim that writing
        // display metadata supplies independent proof or enables a new profile.
        let stored = StoredCatalog {
            version: 1,
            profile_fingerprint: "22".repeat(32),
            application_genesis: hex::encode(app.genesis_id()),
            header_height: 20,
            header_hash: "44".repeat(32),
            index: hex::encode(index.encode_to_vec()),
            slots: vec![StoredSlot {
                assignment: hex::encode(assignment.encode_to_vec()),
                registry: hex::encode(app.registry().unwrap().encode_to_vec()),
                policy_enabled: true,
            }],
        };
        let file = path.join("public-catalog.json");
        let value = serde_json::to_value(stored).unwrap();
        persist(&file, &value).unwrap();
        assert_eq!(
            routing_policies(&config).unwrap(),
            vec![<[u8; 32]>::try_from(assignment.policy.as_slice()).unwrap()]
        );
        let pinned_projection = value.clone();
        let mut newer = value.clone();
        newer["header_height"] = serde_json::json!(21);
        persist(&file, &newer).unwrap();
        // A routing-cache advance cannot mix heights into an already published
        // internally consistent authority projection.
        assert!(read_projection(&config, &pinned_projection, 20, &"44".repeat(32)).is_ok());
        assert!(read_projection(&config, &pinned_projection, 21, &"44".repeat(32)).is_err());
        assert!(read(&config, 20, &"44".repeat(32)).is_err());
        persist(&file, &value).unwrap();
        let state = || SettlementState {
            current: read(&config, 20, &"44".repeat(32)).unwrap(),
            height: 19,
            available: 100,
            sequence: 7,
            policy_enabled: true,
            assignment: assignment.clone(),
            registry: app.registry().cloned(),
            reservations: vec![],
            assignments: Default::default(),
        };
        assert_eq!(
            state()
                .select_current(&assignment.id().unwrap())
                .unwrap()
                .available,
            100
        );
        assert!(state().select_current(&[90; 32]).is_err());
        assert!(state()
            .select_model(&assignment.model, &assignment.runtime, &assignment.suite)
            .is_ok());
        assert!(state()
            .select_model(&assignment.model, &[90; 32], &assignment.suite)
            .is_err());
        assert!(read(&config, 21, &"44".repeat(32)).is_err());
        assert!(read(&config, 20, &"45".repeat(32)).is_err());
        let mut changed = value.clone();
        changed["slots"] = serde_json::json!([]);
        persist(&file, &changed).unwrap();
        assert!(read(&config, 20, &"44".repeat(32)).is_err());
        changed = value.clone();
        changed["profile_fingerprint"] = serde_json::json!("23".repeat(32));
        persist(&file, &changed).unwrap();
        assert!(read(&config, 20, &"44".repeat(32)).is_err());
        changed = value.clone();
        changed["slots"][0]["registry"] = serde_json::json!("");
        persist(&file, &changed).unwrap();
        assert!(read(&config, 20, &"44".repeat(32)).is_err());
        changed = value;
        changed["slots"][0]["policy_enabled"] = serde_json::json!(false);
        persist(&file, &changed).unwrap();
        assert!(state().select_current(&assignment.id().unwrap()).is_err());
        fs::remove_dir_all(path).unwrap();
    }
}
