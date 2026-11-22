pub(crate) mod catalog;
pub(crate) mod custody;
#[cfg(test)]
mod peer_service_tests;
pub(crate) mod pipeline;
mod recent;
pub(crate) mod transfer;
pub(crate) mod validation;
use anyhow::{bail, ensure, Context, Result};
use dainet_api::{public_profile::NetworkProfile, Config};
use dainet_finality_verifier::{
    decode_light_block_json,
    journal::{DurableVerifier, GovernedResultProofs},
    reference::{ReferenceProofs, ReferenceQuery},
    reference_funding::{FundingAuthorization, FundingProofs},
    reference_role::GovernedRoleStartProofs,
    reference_start::GovernedStartProofs,
    work::{ReferenceJob, WorkOffer, WorkPolicy},
    Checkpoint, TrustPolicy,
};
use dainet_protocol::settlement::{Artifact, ProviderCompletion, ProviderExecution};
use futures::{stream::FuturesUnordered, StreamExt};
use prost::Message;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tendermint::{Hash, Time};

const MAX_RESPONSE: usize = 1_048_576;
const MAX_WATCH_BYTES: usize = 16_384;
// Each light block requires commit, current-validator, and next-validator RPC
// reads at the serving peer. Source-side bounded concurrency keeps the protocol
// maximum within the request deadline and the one-mebibyte response limit.
const REQUESTED_FINALITY_HEADERS: u32 = dainet_p2p::finality::MAX_HEADERS;
// One daemon owns the verifier. Serialize its network refreshes so an older
// batch cannot overwrite a newer verified view or lose a first-contact watch.
pub(crate) static SYNCHRONIZE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static WATCH_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub enum ReservationAdmission {
    Pipeline {
        job: dainet_settlement::pipeline_work::StageJob,
        intent: Vec<u8>,
        expires_at: u64,
    },
    Validation {
        job: dainet_settlement::validation_work::ValidationJob,
        intent: Vec<u8>,
        expires_at: u64,
    },
    Custody {
        job: dainet_settlement::custody_work::CustodyJob,
        intent: Vec<u8>,
        expires_at: u64,
    },
    Transfer {
        job: dainet_settlement::service_work::TransferJob,
        intent: Vec<u8>,
        expires_at: u64,
    },
    Dispatch {
        execution: ProviderExecution,
        expires_at: u64,
    },
    Artifact {
        artifact: Artifact,
        issuer: Vec<u8>,
        expires_at: u64,
    },
}

impl ReservationAdmission {
    fn ensure_live(&self) -> Result<()> {
        let expires_at = match self {
            Self::Pipeline { expires_at, .. }
            | Self::Validation { expires_at, .. }
            | Self::Custody { expires_at, .. }
            | Self::Transfer { expires_at, .. }
            | Self::Dispatch { expires_at, .. }
            | Self::Artifact { expires_at, .. } => *expires_at,
        };
        ensure!(
            now()?.1 < expires_at,
            "incoming reservation request expired during synchronization"
        );
        Ok(())
    }

    fn watch(&self) -> Watch {
        let (payer, intent): (&[u8], &[u8]) = match self {
            Self::Pipeline { job, intent, .. } => (
                job.parent.as_ref().map_or(&[][..], |p| p.payer.as_slice()),
                intent,
            ),
            Self::Validation { job, intent, .. } => (&job.payer, intent),
            Self::Custody { job, intent, .. } => (&job.payer, intent),
            Self::Transfer { job, intent, .. } => (&job.payer, intent),
            Self::Dispatch {
                execution: request, ..
            } => (&request.payer, &request.intent),
            Self::Artifact { artifact, .. } => (&artifact.payer, &artifact.intent),
        };
        Watch {
            payer: hex::encode(payer),
            intent: hex::encode(intent),
        }
    }

    fn validate(
        &self,
        snapshot: &dainet_finality_verifier::reference::ReferenceSnapshot,
        local: &[u8; 32],
        maximum_header_age_seconds: u64,
    ) -> Result<()> {
        self.ensure_live()?;
        match self {
            Self::Pipeline { job, intent, .. } => {
                crate::public_pipeline::validate_pending(
                    snapshot.finalized().state_height,
                    snapshot.assignment(),
                    snapshot.reservation(),
                    intent,
                    job,
                )?;
                ensure!(job.provider()? == local, "not the pipeline provider");
            }
            Self::Validation { job, intent, .. } => {
                crate::public_validation::validate_pending(
                    snapshot.finalized().state_height,
                    snapshot.assignment(),
                    snapshot.reservation(),
                    intent,
                    job,
                )?;
                ensure!(job.provider == local, "not the validation provider");
            }
            Self::Custody { job, intent, .. } => {
                crate::public_custody::validate_pending(
                    snapshot.finalized().state_height,
                    snapshot.assignment(),
                    snapshot.reservation(),
                    intent,
                    job,
                    false,
                )?;
                ensure!(job.provider == local, "not the custody provider");
            }
            Self::Transfer { job, intent, .. } => {
                crate::public_transfer::validate_pending(
                    snapshot.finalized().state_height,
                    snapshot.assignment(),
                    snapshot.reservation(),
                    intent,
                    job,
                )?;
                ensure!(job.provider == local, "not the transfer provider");
            }
            Self::Dispatch {
                execution: request, ..
            } => {
                let provider = crate::public_dispatch::validate_funded_request(
                    snapshot.finalized().state_height,
                    snapshot.assignment(),
                    snapshot.reservation(),
                    request,
                    maximum_header_age_seconds,
                )?;
                ensure!(provider == local, "not the funded provider");
            }
            Self::Artifact {
                artifact, issuer, ..
            } => {
                let peer =
                    dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(local)))?.to_string();
                crate::settlement_worker::validate_inbound_state(
                    snapshot.reservation(),
                    snapshot.assignment(),
                    &peer,
                    artifact,
                    issuer,
                )?;
            }
        }
        Ok(())
    }
}

pub struct SettlementState {
    pub current: Vec<catalog::CurrentSlot>,
    pub height: u64,
    pub available: u64,
    pub sequence: u64,
    pub policy_enabled: bool,
    pub assignment: dainet_settlement::reference_funding::Assignment,
    pub registry: Option<dainet_registry::governed::GovernedPolicy>,
    pub reservations: Vec<dainet_settlement::reference_funding::Reservation>,
    assignments:
        std::collections::BTreeMap<Vec<u8>, dainet_settlement::reference_funding::Assignment>,
}

impl SettlementState {
    /// Select one exact currently governed assignment for a quote/funding flow.
    /// The final signer still verifies fresh proofs before reserving a sequence.
    pub fn select_current(mut self, id: &[u8]) -> Result<Self> {
        let selected = self
            .current
            .iter()
            .find(|s| s.assignment.id().is_ok_and(|value| value == id))
            .context("current catalog assignment unavailable")?;
        ensure!(
            selected.policy_enabled,
            "selected catalog policy disabled or unavailable"
        );
        self.assignment = selected.assignment.clone();
        self.registry = selected.registry.clone();
        self.policy_enabled = selected.policy_enabled;
        Ok(self)
    }
    pub fn select_model(self, model: &[u8], runtime: &[u8], suite: &[u8]) -> Result<Self> {
        let id = self
            .current
            .iter()
            .find(|s| {
                s.policy_enabled
                    && s.assignment.model == model
                    && s.assignment.runtime == runtime
                    && s.assignment.suite == suite
            })
            .context("enabled model/service assignment unavailable")?
            .assignment
            .id()?;
        self.select_current(&id)
    }
    pub fn assignment_for(
        &self,
        funding: &dainet_settlement::reference_funding::Funding,
    ) -> Result<&dainet_settlement::reference_funding::Assignment> {
        ensure!(
            funding.genesis == self.assignment.genesis,
            "funded assignment network"
        );
        if funding.assignment == self.assignment.id()? {
            return Ok(&self.assignment);
        }
        self.assignments
            .get(&funding.assignment)
            .context("historical funded assignment unavailable")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Watch {
    payer: String,
    intent: String,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct View {
    payer: String,
    intent: String,
    policy: String,
    account_proof: String,
    #[serde(default)]
    payer_account_proof: String,
    reservation_proof: String,
    assignment_proof: String,
    policy_proof: String,
    #[serde(default)]
    registry_proof: String,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    schema_version: u32,
    checkpoint_light_block: serde_json::Value,
    #[serde(default)]
    light_block: Option<serde_json::Value>,
    #[serde(default)]
    light_blocks: Vec<serde_json::Value>,
    account_proof: String,
    assignment_proof: String,
    policy_proof: String,
    #[serde(default)]
    registry_proof: String,
    views: Vec<View>,
    #[serde(default)]
    catalog_proof: String,
    #[serde(default)]
    catalog_slots: Vec<catalog::SlotProofs>,
}

fn open_verifier(
    config: &Config,
    path: &Path,
    pin: &Checkpoint,
    initial: &[u8],
    policy: TrustPolicy,
    now: Time,
) -> Result<DurableVerifier> {
    let identity = Arc::new(dainet_identity::Identity::load(
        &config.data_dir.join("identity.key"),
    )?);
    DurableVerifier::open_with_identity(path, pin, initial, policy, now, identity)
}

fn hex32(value: &str, label: &str) -> Result<[u8; 32]> {
    hex::decode(value)
        .with_context(|| format!("invalid {label}"))?
        .try_into()
        .map_err(|_| anyhow::anyhow!("invalid {label} length"))
}

fn now() -> Result<(Time, u64)> {
    let value = SystemTime::now().duration_since(UNIX_EPOCH)?;
    Ok((
        Time::from_unix_timestamp(value.as_secs().try_into()?, value.subsec_nanos())?,
        value.as_secs(),
    ))
}

fn finalized_snapshot_is_fresh(config: &Config, observed_at_unix: u64) -> bool {
    let Some(profile) = config.network_profile.as_ref() else {
        return false;
    };
    let Ok(Some(bytes)) = read_private(&config.data_dir.join("public-finality.json"), MAX_RESPONSE)
    else {
        return false;
    };
    let Ok(snapshot) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    snapshot
        .get("schema_version")
        .and_then(|value| value.as_u64())
        == Some(1)
        && snapshot.get("status").and_then(|value| value.as_str()) == Some("finalized")
        && snapshot
            .get("profile_fingerprint")
            .and_then(|value| value.as_str())
            == config.trusted_profile_fingerprint.as_deref()
        && snapshot
            .get("observed_at_unix")
            .and_then(|value| value.as_u64())
            .is_some_and(|snapshot_time| {
                snapshot_time <= observed_at_unix.saturating_add(5)
                    && observed_at_unix.saturating_sub(snapshot_time)
                        <= profile.maximum_header_age_seconds
            })
}

async fn fetch(
    client: &reqwest::Client,
    source: &str,
    account: &str,
    height: u64,
    policy: &str,
    watches: &[Watch],
) -> Result<Bundle> {
    let watches = watches
        .iter()
        .map(|watch| format!("{}:{}", watch.payer, watch.intent))
        .collect::<Vec<_>>()
        .join(",");
    let url =
        format!("{source}/finality/v1/{account}?height={height}&policy={policy}&watches={watches}");
    let response = client.get(url).send().await?.error_for_status()?;
    if response
        .content_length()
        .is_some_and(|length| length > MAX_RESPONSE as u64)
    {
        bail!("finality response exceeds bound");
    }
    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        ensure!(
            bytes.len().saturating_add(chunk.len()) <= MAX_RESPONSE,
            "finality response exceeds bound"
        );
        bytes.extend_from_slice(&chunk);
    }
    let bundle: Bundle = serde_json::from_slice(&bytes)?;
    ensure!(
        bundle.schema_version == 1
            && bundle.light_block.is_some()
            && bundle.light_blocks.is_empty()
            && bundle.views.len() <= 64,
        "unsupported finality bundle"
    );
    Ok(bundle)
}

#[allow(clippy::too_many_arguments)]
async fn fetch_peer(
    network: &dainet_p2p::Handle,
    profile: &NetworkProfile,
    node: &str,
    account: [u8; 32],
    height: u64,
    policy: [u8; 32],
    watches: &[Watch],
    maximum_headers: u32,
    catalog: Option<([u8; 32], &[[u8; 32]])>,
) -> Result<Bundle> {
    let peer = dainet_p2p::node_peer(node)?;
    let query = dainet_p2p::finality::Query {
        account: account.to_vec(),
        height,
        policy: policy.to_vec(),
        watches: watches
            .iter()
            .map(|watch| {
                Ok(dainet_p2p::finality::Watch {
                    payer: hex32(&watch.payer, "watched payer")?.to_vec(),
                    intent: hex32(&watch.intent, "watched intent")?.to_vec(),
                })
            })
            .collect::<Result<_>>()?,
        maximum_headers,
        headers_only: false,
        catalog_genesis: catalog.map_or_else(Vec::new, |(g, _)| g.to_vec()),
        catalog_policies: catalog.map_or_else(Vec::new, |(_, policies)| {
            policies.iter().map(|p| p.to_vec()).collect()
        }),
    };
    let reply = network.finality(peer, query).await?;
    ensure!(
        reply.bundle.len() <= MAX_RESPONSE,
        "finality response exceeds bound"
    );
    let mut bundle: Bundle = serde_json::from_slice(&reply.bundle)?;
    ensure!(
        (if catalog.is_some() {
            bundle.schema_version == 5 && !bundle.catalog_proof.is_empty()
        } else {
            matches!(bundle.schema_version, 2 | 3)
                && bundle.catalog_proof.is_empty()
                && bundle.catalog_slots.is_empty()
        }) && bundle.catalog_slots.len() <= 8
            && (bundle.schema_version == 2
                || bundle
                    .views
                    .iter()
                    .all(|view| !view.payer_account_proof.is_empty()))
            && bundle.light_block.is_none()
            && (1..=dainet_p2p::finality::MAX_HEADERS as usize)
                .contains(&bundle.light_blocks.len())
            && bundle.views.len() <= 64,
        "unsupported finality bundle"
    );
    let supplied = decode_light_block_json(&serde_json::to_vec(&bundle.checkpoint_light_block)?)?;
    let pin = checkpoint(profile)?;
    let anchor = if supplied.height().value() == pin.height {
        supplied
    } else {
        // The witness can keep its original profile while new members pin a
        // newer block. Fetch exactly the block this owner approved from the
        // same witness. The ordinary quorum and state proof checks still apply.
        let query = dainet_p2p::finality::Query {
            account: account.to_vec(),
            policy: policy.to_vec(),
            height: pin.height,
            maximum_headers: 1,
            headers_only: true,
            ..Default::default()
        };
        let reply = network.finality(peer, query).await?;
        let headers: crate::trust_recovery::HeaderBundle = serde_json::from_slice(&reply.bundle)?;
        ensure!(
            headers.schema_version == 4 && headers.light_blocks.len() == 1,
            "expected one checkpoint light block"
        );
        bundle.checkpoint_light_block = headers
            .light_blocks
            .into_iter()
            .next()
            .context("missing checkpoint")?;
        decode_light_block_json(&serde_json::to_vec(&bundle.checkpoint_light_block)?)?
    };
    ensure!(
        anchor.height().value() == pin.height
            && anchor.signed_header.header.chain_id == pin.chain_id
            && anchor.signed_header.header.hash() == pin.block_hash,
        "witness did not supply the approved checkpoint"
    );
    Ok(bundle)
}

// Distinct transport identities are witnesses, not evidence of independent operators.
async fn fetch_remote_bundles(
    config: &Config,
    network: &dainet_p2p::Handle,
    account: [u8; 32],
    requested: u64,
    policy: [u8; 32],
    watches: &[Watch],
    limits: (usize, u32),
) -> Result<Vec<Bundle>> {
    let profile = config
        .network_profile
        .as_ref()
        .context("finality profile")?;
    let catalog_policies = if profile.reference_rules()? == 8 {
        catalog::routing_policies(config).unwrap_or_default()
    } else {
        vec![]
    };
    let catalog_genesis = if profile.reference_rules()? == 8 {
        Some(hex32(&profile.genesis_hash, "catalog genesis")?)
    } else {
        None
    };
    let local_node = format!("ed25519:{}", hex::encode(account));
    let mut peers: Vec<_> = profile
        .finality_peers
        .iter()
        .filter(|peer| *peer != &local_node)
        .cloned()
        .collect();
    peers.sort();
    peers.dedup();
    ensure!(peers.len() >= 2, "fewer than two remote finality peers");
    let rotate =
        ((requested / u64::from(REQUESTED_FINALITY_HEADERS)) % peers.len() as u64) as usize;
    peers.rotate_left(rotate);
    let mut bundles = Vec::new();
    for pair in peers.chunks(2) {
        let mut requests = FuturesUnordered::new();
        for peer in pair {
            let catalog_policies = &catalog_policies;
            requests.push(async move {
                let result = fetch_peer(
                    network,
                    profile,
                    peer,
                    account,
                    requested,
                    policy,
                    watches,
                    limits.1,
                    catalog_genesis.map(|g| (g, catalog_policies.as_slice())),
                )
                .await;
                (peer, result)
            });
        }
        while let Some((peer, result)) = requests.next().await {
            match result {
                Ok(bundle) => {
                    bundles.push(bundle);
                    if bundles.len() == limits.0 {
                        break;
                    }
                }
                Err(error) => eprintln!(
                    "{}",
                    serde_json::json!({
                        "event":"peer_finality_query_error", "peer":peer,
                        "height":requested, "error":error.to_string()
                    })
                ),
            }
        }
        if bundles.len() >= 2 {
            break;
        }
    }
    ensure!(
        bundles.len() >= 2,
        "fewer than two finality sources available"
    );
    Ok(bundles)
}

fn registry_update(
    pin: &crate::runtime_registry::RegistryPin,
    bundles: &[Bundle],
) -> Result<dainet_protocol::runtime::RegistryUpdate> {
    ensure!(bundles.len() >= 2, "broker relay requires two witnesses");
    let mut sources: Vec<_> = bundles.iter().collect();
    sources.sort_by_key(|b| b.light_blocks.len());
    let source = sources[0];
    let count = source.light_blocks.len();
    ensure!((1..=32).contains(&count), "broker relay header count");
    for bundle in &sources {
        ensure!(
            (matches!(bundle.schema_version, 2 | 3)
                || (pin.rules == 8 && bundle.schema_version == 5))
                && bundle.light_block.is_none()
                && bundle.light_blocks.len() <= 32,
            "broker relay bundle version/count"
        );
        let initial =
            decode_light_block_json(&serde_json::to_vec(&bundle.checkpoint_light_block)?)?;
        ensure!(
            initial.height().value() == pin.checkpoint.height
                && initial.signed_header.header.chain_id == pin.checkpoint.chain_id
                && initial.signed_header.header.hash() == pin.checkpoint.block_hash,
            "broker relay checkpoint mismatch"
        );
    }
    let encode = |blocks: &[serde_json::Value]| -> Result<Vec<Vec<u8>>> {
        blocks[..count]
            .iter()
            .map(|block| serde_json::to_vec(block).map_err(Into::into))
            .collect()
    };
    // Do not compare successor hashes here: valid conflicts must reach the
    // independent broker verifier so it can durably latch them.
    let update = dainet_protocol::runtime::RegistryUpdate {
        profile_fingerprint: pin.fingerprint.clone(),
        checkpoint: serde_json::to_vec(&source.checkpoint_light_block)?,
        primary: encode(&source.light_blocks)?,
        witness: encode(&sources[1].light_blocks)?,
        assignment: hex::decode(&source.assignment_proof)?,
        policy: hex::decode(&source.policy_proof)?,
        registry: hex::decode(&source.registry_proof)?,
        catalog: if pin.rules == 8 {
            hex::decode(&source.catalog_proof)?
        } else {
            vec![]
        },
        catalog_slots: source
            .catalog_slots
            .iter()
            .map(|slot| {
                Ok(dainet_protocol::runtime::RegistrySlotProofs {
                    assignment: hex::decode(&slot.assignment_proof)?,
                    policy: hex::decode(&slot.policy_proof)?,
                    registry: hex::decode(&slot.registry_proof)?,
                })
            })
            .collect::<Result<Vec<_>>>()?,
        retirements: if pin.rules >= 7 {
            source
                .views
                .iter()
                .take(8)
                .map(|view| {
                    Ok(dainet_protocol::runtime::WorkRetirementProof {
                        intent: hex32(&view.intent, "retirement intent")?.to_vec(),
                        reservation: hex::decode(&view.reservation_proof)?,
                    })
                })
                .collect::<Result<Vec<_>>>()?
        } else {
            Vec::new()
        },
    };
    ensure!(
        update.encoded_len() <= dainet_protocol::runtime::MAX_REGISTRY_UPDATE,
        "broker relay proof frame exceeds bound"
    );
    Ok(update)
}

pub(crate) async fn relay_runtime_registry(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    account: [u8; 32],
    initial: &mut Option<Vec<u8>>,
) -> Result<()> {
    let _broker_lock = crate::runtime_registry_client::BROKER_UPDATE_LOCK
        .lock()
        .await;
    let pin = crate::runtime_registry::RegistryPin::from_config(config)?;
    let profile = config
        .network_profile
        .as_ref()
        .context("registry profile")?;
    let network = network.context("registry peer transport unavailable")?;
    let initial_request = pin
        .checkpoint
        .height
        .checked_add(1)
        .context("checkpoint height overflow")?;
    // Cache only the immutable pinned checkpoint, never current authority or a
    // broker height. Each later cycle asks the broker for its own durable head
    // before fetching the next paired proof range.
    let mut first_update = None;
    if initial.is_none() {
        let bundles = fetch_remote_bundles(
            config,
            network,
            account,
            initial_request,
            pin.policy,
            &[],
            (2, REQUESTED_FINALITY_HEADERS),
        )
        .await?;
        let update = registry_update(&pin, &bundles)?;
        first_update = Some(update);
    }
    let status = dainet_protocol::runtime::RegistryUpdate {
        profile_fingerprint: pin.fingerprint.clone(),
        checkpoint: initial
            .as_ref()
            .or_else(|| first_update.as_ref().map(|update| &update.checkpoint))
            .context("relay checkpoint missing")?
            .clone(),
        ..Default::default()
    };
    // The root-owned durable height is a fetch hint. It never bypasses header,
    // proof, clock, conflict, current-policy or worker-admission verification.
    let progress = crate::runtime_registry_client::progress(&status).await?;
    let height = progress.height;
    let watches: Vec<_> = progress
        .retirements
        .into_iter()
        .map(|hint| Watch {
            payer: hint.payer,
            intent: hint.intent,
        })
        .collect();
    ensure!(
        height >= pin.checkpoint.height,
        "broker checkpoint regressed"
    );
    // Do not retain a peer-supplied checkpoint that the broker rejected.
    *initial = Some(status.checkpoint);
    let requested = height.max(initial_request);
    let mut update = if requested == initial_request && first_update.is_some() && watches.is_empty()
    {
        first_update.context("first relay update missing")?
    } else {
        let bundles = fetch_remote_bundles(
            config,
            network,
            account,
            requested,
            pin.policy,
            &watches,
            (2, REQUESTED_FINALITY_HEADERS),
        )
        .await?;
        registry_update(&pin, &bundles)?
    };
    catalog::broker_pages(profile, network, account, &mut update).await?;
    let advanced = crate::runtime_registry_client::exchange(2, &update).await?;
    ensure!(advanced >= height, "broker update height regressed");
    Ok(())
}

pub(crate) struct PreparedFundedRuntime {
    pub evidence: dainet_protocol::runtime::FundedExecution,
    pub registry: dainet_registry::governed::GovernedPolicy,
    pub broker_lock: tokio::sync::MutexGuard<'static, ()>,
}

pub(crate) fn funded_hint(
    request: &dainet_protocol::runtime::Request,
    fingerprint: &str,
    account: [u8; 32],
) -> Result<dainet_protocol::runtime::FundedExecution> {
    use dainet_protocol::runtime::FundedExecution;
    ensure!(
        request.version == 1
            && matches!(
                request.purpose,
                4 | dainet_protocol::validation::BROKER_PURPOSE
                    | dainet_protocol::pipeline::BROKER_PURPOSE
            )
            && request.encoded_len() <= 65536
            && request.mode == "local"
            && request.device == "cpu"
            && request.assistant_prefix.is_empty()
            && (request.stage_input.is_empty()
                || request.purpose == dainet_protocol::pipeline::BROKER_PURPOSE)
            && request.providers.is_empty()
            && request.max_budget == 0
            && request.budget_parent.is_empty(),
        "funded local request shape"
    );
    let validation = if request.purpose == dainet_protocol::validation::BROKER_PURPOSE {
        Some(dainet_protocol::validation::BrokerRequest::parse(
            request,
            &dainet_reference_execution::runtime_root(),
        )?)
    } else {
        None
    };
    let pipeline = if request.purpose == dainet_protocol::pipeline::BROKER_PURPOSE {
        Some(dainet_protocol::pipeline::BrokerRequest::parse(
            request,
            &dainet_reference_execution::runtime_root(),
        )?)
    } else {
        None
    };
    let hint = if let Some(value) = &pipeline {
        value.funding.clone().context("pipeline hint missing")?
    } else if let Some(value) = &validation {
        value.funding.clone().context("validation hint missing")?
    } else {
        let hint = FundedExecution::decode(request.certificate.as_slice())?;
        ensure!(
            hint.encode_to_vec() == request.certificate,
            "funded hint canonical encoding"
        );
        hint
    };
    let expected = FundedExecution {
        work_policy: hint.work_policy.clone(),
        profile_fingerprint: fingerprint.into(),
        payer: hint.payer.clone(),
        intent: hint.intent.clone(),
        executor: account.to_vec(),
        work_id: hint.work_id.clone(),
        start_nonce: hint.start_nonce.clone(),
        role: hint.role,
        runtime: if pipeline.is_some() {
            dainet_settlement::pipeline_work::pipeline_runtime(
                &dainet_reference_execution::runtime_root(),
            )?
            .to_vec()
        } else if validation.is_some() {
            dainet_settlement::validation_work::validation_runtime(
                &dainet_reference_execution::runtime_root(),
            )?
            .to_vec()
        } else {
            dainet_reference_execution::runtime_root().to_vec()
        },
        suite: if pipeline.is_some() {
            dainet_settlement::pipeline_work::pipeline_suite().to_vec()
        } else if validation.is_some() {
            dainet_settlement::validation_work::validation_suite().to_vec()
        } else {
            dainet_reference_execution::suite_root().to_vec()
        },
        ..Default::default()
    };
    ensure!(
        hint == expected
            && (hint.work_policy.is_empty()
                || (hint.work_policy.len() == 32 && hint.work_policy.iter().any(|b| *b != 0)))
            && matches!(hint.role, 1..=3)
            && [&hint.payer, &hint.intent, &hint.work_id, &hint.start_nonce]
                .iter()
                .all(|k| k.len() == 32),
        "funded hint must bind local executor and contain no caller proofs/certificate"
    );
    Ok(hint)
}

pub(crate) async fn prepare_funded_runtime(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    account: [u8; 32],
    request: &dainet_protocol::runtime::Request,
) -> Result<PreparedFundedRuntime> {
    use dainet_finality_verifier::reference_runtime::{FundedRuntimeProofs, FundedRuntimeScope};
    use dainet_protocol::runtime::RegistryUpdate;
    let pin = crate::runtime_registry::RegistryPin::from_config(config)?;
    ensure!(config.sharing, "funded sharing is disabled");
    let mut hint = funded_hint(request, &pin.fingerprint, account)?;
    let validation = if request.purpose == dainet_protocol::validation::BROKER_PURPOSE {
        ensure!(
            pin.rules == 8 && config.registry.as_ref().is_some_and(|p| p.allow_validation),
            "funded validation is not enabled by owner"
        );
        Some(dainet_protocol::validation::BrokerRequest::parse(
            request,
            &dainet_reference_execution::runtime_root(),
        )?)
    } else {
        None
    };
    let pipeline = if request.purpose == dainet_protocol::pipeline::BROKER_PURPOSE {
        ensure!(
            pin.rules == 8 && config.public_pipeline_pricing.is_some(),
            "funded pipeline is not enabled by owner"
        );
        Some(dainet_protocol::pipeline::BrokerRequest::parse(
            request,
            &dainet_reference_execution::runtime_root(),
        )?)
    } else {
        None
    };
    let profile = config.network_profile.as_ref().context("funded profile")?;
    let network = network.context("funded peer transport unavailable")?;
    let broker_lock = crate::runtime_registry_client::BROKER_UPDATE_LOCK
        .lock()
        .await;
    let _finality_lock = SYNCHRONIZE_LOCK.lock().await;
    let bundles = synchronize_admitting_locked(config, Some(network), account, None).await?;
    let target = durable_height(config, &bundles)?;
    let initial = serde_json::to_vec(&bundles[0].checkpoint_light_block)?;
    let status = RegistryUpdate {
        profile_fingerprint: pin.fingerprint.clone(),
        checkpoint: initial.clone(),
        ..Default::default()
    };
    let mut height = crate::runtime_registry_client::exchange(3, &status).await?;
    ensure!(
        height >= pin.checkpoint.height && height <= target,
        "broker ahead of daemon; synchronize and retry"
    );
    let watches = [Watch {
        payer: hex::encode(&hint.payer),
        intent: hex::encode(&hint.intent),
    }];
    let mut complete = None;
    for _ in 0..8 {
        let requested = height.max(pin.checkpoint.height + 1);
        let count = target
            .checked_sub(requested)
            .context("funded proof target regressed")?
            + 1;
        let mut pair = fetch_remote_bundles(
            config,
            network,
            account,
            requested,
            pin.policy,
            &watches,
            (2, count.min(u64::from(REQUESTED_FINALITY_HEADERS)) as u32),
        )
        .await?;
        pair.sort_by_key(|b| b.light_blocks.len());
        let mut update = registry_update(&pin, &pair)?;
        catalog::broker_pages(profile, network, account, &mut update).await?;
        let previous = height;
        match crate::runtime_registry_client::exchange(2, &update).await {
            Ok(observed) => {
                height = observed;
                ensure!(
                    height >= previous && height <= target,
                    "broker funded synchronization scope"
                );
                if height == target {
                    complete = Some(pair.remove(0));
                    break;
                }
            }
            Err(error) => {
                // Invalid/stale proof caching may still leave verified header
                // progress. Only a later successful exact-target update can win.
                height = crate::runtime_registry_client::exchange(3, &status).await?;
                if height <= previous || height > target {
                    return Err(error);
                }
            }
        }
        ensure!(
            height > previous,
            "broker funded synchronization made no progress"
        );
    }
    let bundle =
        complete.context("broker catch-up bound; retry after background synchronization")?;
    let view = bundle
        .views
        .iter()
        .find(|v| v.payer == watches[0].payer && v.intent == watches[0].intent)
        .context("funded runtime view absent")?;
    ensure!(
        (pin.rules == 8 && view.policy == hex::encode(&hint.work_policy))
            || (pin.rules < 8 && hint.work_policy.is_empty() && view.policy == profile.work_policy),
        "funded view policy mismatch"
    );
    let policy = WorkPolicy {
        application_genesis: pin.genesis.to_vec(),
        provider: account.to_vec(),
        policy: hex::decode(&view.policy)?,
        model: hex::decode(
            request
                .model_root
                .strip_prefix("blake3:")
                .context("funded model root")?,
        )?,
        runtime: hint.runtime.clone(),
        suite: hint.suite.clone(),
        maximum_header_age_seconds: pin.maximum_age,
        minimum_claim_lead_blocks: 2,
    };
    dainet_store::manifest::validate_hash(&request.model_root)?;
    let job = if let Some(value) = &pipeline {
        value.job.as_ref().context("pipeline job")?.commitment()?
    } else if let Some(value) = &validation {
        value.job.as_ref().context("validation job")?.commitment()?
    } else {
        ReferenceJob::new(&policy, request.prompt.clone(), request.max_tokens)?.commitment()
    };
    let key = |v: &[u8]| -> Result<[u8; 32]> { v.try_into().context("funded runtime key length") };
    let query = ReferenceQuery {
        application_genesis: pin.genesis,
        payer: key(&hint.payer)?,
        intent: key(&hint.intent)?,
        policy: hex32(&view.policy, "funded policy")?,
        maximum_header_age_seconds: pin.maximum_age,
    };
    let scope = FundedRuntimeScope {
        executor: account,
        work_id: key(&hint.work_id)?,
        start_nonce: key(&hint.start_nonce)?,
        role: hint.role,
        job,
        model: key(&policy.model)?,
        runtime: key(&hint.runtime)?,
        suite: key(&hint.suite)?,
    };
    let proofs = reference_proofs(view)?;
    let registry = hex::decode(&view.registry_proof)?;
    let (time, _) = now()?;
    let mut verifier = open_verifier(
        config,
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(pin.trust_seconds),
            clock_drift: Duration::from_secs(2),
        },
        time,
    )?;
    let broker_tip = decode_light_block_json(&serde_json::to_vec(
        bundle
            .light_blocks
            .last()
            .context("funded broker tip absent")?,
    )?)?;
    ensure!(
        verifier.checkpoint().height == target
            && broker_tip.height().value() == target
            && verifier.checkpoint().block_hash == broker_tip.signed_header.header.hash(),
        "funded daemon/broker head disagreement"
    );
    let authority = verifier.reference_funded_runtime_for_rules(
        profile.reference_rules()?,
        &query,
        &pin.network,
        &scope,
        FundedRuntimeProofs {
            reference: ReferenceProofs {
                account: &proofs.account,
                reservation: &proofs.reservation,
                assignment: &proofs.assignment,
                policy: &proofs.policy,
            },
            registry: &registry,
        },
        time,
    )?;
    if let Some(value) = &validation {
        let job = value.job.as_ref().context("validation job")?;
        job.validate_funding(
            authority.snapshot().assignment(),
            authority.snapshot().reservation(),
        )?;
        crate::runtime_registry::FundedRequest::validate_proposal(
            job,
            &value.proposal,
            &authority.registry().policy()?,
            time.unix_timestamp().try_into()?,
        )?;
    }
    if let Some(value) = &pipeline {
        value
            .job
            .as_ref()
            .context("pipeline job")?
            .validate_funding(
                authority.snapshot().assignment(),
                authority.snapshot().reservation(),
            )?;
    }
    hint.checkpoint = initial;
    hint.account_proof = proofs.account;
    hint.reservation_proof = proofs.reservation;
    hint.assignment_proof = proofs.assignment;
    hint.policy_proof = proofs.policy;
    hint.registry_proof = registry;
    Ok(PreparedFundedRuntime {
        evidence: hint,
        registry: authority.registry().clone(),
        broker_lock,
    })
}

fn watched(config: &Config, local_account: &[u8; 32]) -> Result<Vec<Watch>> {
    let path = config.data_dir.join("public-finality-watch.json");
    let bytes = match read_private(&path, MAX_WATCH_BYTES)? {
        Some(bytes) => bytes,
        None => return Ok(Vec::new()),
    };
    ensure!(
        bytes.len() <= MAX_WATCH_BYTES,
        "finality watch list exceeds bound"
    );
    let raw: Vec<serde_json::Value> = serde_json::from_slice(&bytes)?;
    let mut values = Vec::with_capacity(raw.len());
    for value in raw {
        values.push(if let Some(intent) = value.as_str() {
            Watch {
                payer: hex::encode(local_account),
                intent: intent.to_owned(),
            }
        } else {
            serde_json::from_value(value)?
        });
    }
    ensure!(
        values.len() <= 64
            && values
                .iter()
                .all(|value| hex32(&value.payer, "watched payer").is_ok()
                    && hex32(&value.intent, "watched intent").is_ok()),
        "invalid finality watch list"
    );
    Ok(values)
}

pub fn watch_reservation(
    config: &Config,
    local_account: &[u8; 32],
    payer: &[u8],
    intent: &[u8],
) -> Result<()> {
    let _lock = WATCH_LOCK
        .lock()
        .map_err(|_| anyhow::anyhow!("watch lock"))?;
    ensure!(
        payer.len() == 32 && intent.len() == 32,
        "invalid reservation watch"
    );
    let mut values = watched(config, local_account)?;
    let value = Watch {
        payer: hex::encode(payer),
        intent: hex::encode(intent),
    };
    if !values.contains(&value) {
        ensure!(values.len() < 64, "finality watch list full");
        values.push(value);
        values
            .sort_by(|left, right| (&left.payer, &left.intent).cmp(&(&right.payer, &right.intent)));
    }
    persist(
        &config.data_dir.join("public-finality-watch.json"),
        &serde_json::to_value(values)?,
    )
}

fn read_private(path: &Path, maximum: usize) -> Result<Option<Vec<u8>>> {
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let metadata = file.metadata()?;
    ensure!(metadata.is_file(), "state is not a regular file");
    ensure!(
        metadata.uid() == rustix::process::getuid().as_raw(),
        "state owner mismatch"
    );
    ensure!(
        metadata.mode() & 0o077 == 0,
        "state permissions are too broad"
    );
    ensure!(metadata.len() <= maximum as u64, "state exceeds bound");
    let mut bytes = Vec::new();
    file.take((maximum + 1) as u64).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= maximum, "state exceeds bound");
    Ok(Some(bytes))
}

/// Current admission authority from the protected fresh finalized projection.
/// History never selects current authority; the broker independently verifies it.
pub fn current_registry(config: &Config) -> Result<dainet_registry::governed::GovernedPolicy> {
    let state = settlement_state(config)?.context("fresh registry authority unavailable")?;
    ensure!(
        state.policy_enabled,
        "current registry authority retired or unavailable"
    );
    state
        .registry
        .context("current registry description unavailable")
}

/// Resolve a current model's authority without selecting an unrelated slot.
/// Multiple service slots for one model must agree on its registry authority.
pub fn current_registry_for_model(
    config: &Config,
    root: &str,
) -> Result<dainet_registry::governed::GovernedPolicy> {
    dainet_store::manifest::validate_hash(root)?;
    let model = hex::decode(&root[7..])?;
    let state = settlement_state(config)?.context("fresh model registry authority unavailable")?;
    let mut result: Option<dainet_registry::governed::GovernedPolicy> = None;
    for slot in state
        .current
        .iter()
        .filter(|s| s.policy_enabled && s.assignment.model == model)
    {
        let registry = slot
            .registry
            .as_ref()
            .context("model registry unavailable")?;
        if let Some(previous) = &result {
            ensure!(
                previous.digest()? == registry.digest()?,
                "model has conflicting current registry authorities"
            );
        } else {
            result = Some(registry.clone());
        }
    }
    result.context("model has no enabled current assignment")
}

pub fn settlement_state(config: &Config) -> Result<Option<SettlementState>> {
    #[derive(Deserialize)]
    struct StoredReservation {
        payer: String,
        account: String,
        intent: String,
        policy: String,
        reservation: String,
        #[serde(default)]
        assignment: String,
    }
    #[derive(Deserialize)]
    struct StoredState {
        #[serde(default)]
        catalog: Option<serde_json::Value>,
        schema_version: u32,
        profile_fingerprint: String,
        application_genesis: String,
        reservation_genesis: String,
        work_policy: String,
        account: String,
        policy_enabled: bool,
        proof_header_height: u64,
        proof_header_hash: String,
        status: String,
        observed_at_unix: u64,
        finalized_state_height: u64,
        available: u64,
        sequence: u64,
        assignment: String,
        #[serde(default)]
        registry: String,

        reservations: Vec<StoredReservation>,
    }
    // An old fresh snapshot must never override a later conflict/unavailable
    // observation. All paid-work consumers use this same fail-closed reader.
    if let Some(bytes) = read_private(&config.data_dir.join("public-finality-status.json"), 4096)? {
        let status: serde_json::Value = serde_json::from_slice(&bytes)?;
        ensure!(
            status["schema_version"] == 1 && status["status"] == "finalized",
            "settlement finality is unavailable or conflicted"
        );
    }
    let Some(bytes) = read_private(&config.data_dir.join("public-finality.json"), MAX_RESPONSE)?
    else {
        return Ok(None);
    };
    let stored: StoredState = serde_json::from_slice(&bytes)?;
    let profile = config.network_profile.as_ref().context("network profile")?;
    let identity = dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?;
    let (_, at) = now()?;
    ensure!(
        stored.schema_version == 1
            && stored.status == "finalized"
            && Some(stored.profile_fingerprint.as_str())
                == config.trusted_profile_fingerprint.as_deref()
            && stored.application_genesis == profile.genesis_hash
            && stored.reservation_genesis == profile.reservation_genesis
            && stored.work_policy == profile.work_policy
            && stored.account == hex::encode(identity.public_key())
            && stored.finalized_state_height >= profile.checkpoint_height.saturating_sub(1)
            && stored.finalized_state_height.checked_add(1) == Some(stored.proof_header_height)
            && hex32(&stored.proof_header_hash, "proof header hash").is_ok()
            && stored.reservations.len() <= 64
            && stored.observed_at_unix <= at.saturating_add(5)
            && at.saturating_sub(stored.observed_at_unix) <= profile.maximum_header_age_seconds,
        "settlement finality is stale or outside the pinned scope"
    );
    let assignment_bytes = hex::decode(stored.assignment)?;
    let assignment =
        dainet_settlement::reference_funding::Assignment::decode(assignment_bytes.as_slice())?;
    ensure!(
        assignment.encode_to_vec() == assignment_bytes
            && assignment.genesis == hex32(&profile.genesis_hash, "application genesis")?
            && assignment.policy == hex32(&profile.work_policy, "work policy")?,
        "stored assignment mismatch"
    );
    assignment.validate_for_rules(profile.reference_rules()?)?;
    let registry = if profile.reference_rules()? >= 5 && !stored.registry.is_empty() {
        let registry =
            dainet_registry::governed::GovernedPolicy::parse(&hex::decode(&stored.registry)?)?;
        ensure!(
            registry.digest()? == assignment.registry_policy
                && registry.network == profile.network_id,
            "stored registry scope"
        );
        Some(registry)
    } else {
        None
    };
    ensure!(
        profile.reference_rules()? < 5 || !stored.policy_enabled || registry.is_some(),
        "enabled policy lacks registry"
    );
    let current = if profile.reference_rules()? == 8 {
        catalog::read_projection(
            config,
            stored
                .catalog
                .as_ref()
                .context("complete catalog projection missing")?,
            stored.proof_header_height,
            &stored.proof_header_hash,
        )?
    } else {
        vec![catalog::CurrentSlot {
            assignment: assignment.clone(),
            registry: registry.clone(),
            policy_enabled: stored.policy_enabled,
        }]
    };
    let mut assignments = std::collections::BTreeMap::new();
    let mut reservations = Vec::with_capacity(stored.reservations.len());
    for value in stored.reservations {
        ensure!(
            value.account == stored.account
                && (profile.reference_rules()? == 8 || value.policy == profile.work_policy),
            "stored reservation scope"
        );
        let bytes = hex::decode(value.reservation)?;
        let reservation =
            dainet_settlement::reference_funding::Reservation::decode(bytes.as_slice())?;
        ensure!(
            reservation.encode_to_vec() == bytes,
            "stored reservation encoding"
        );
        let funding = reservation
            .funding
            .as_ref()
            .context("stored reservation funding")?;
        let historical = if value.assignment.is_empty() {
            ensure!(
                profile.reference_rules()? == 3,
                "missing historical assignment"
            );
            assignment.clone()
        } else {
            let bytes = hex::decode(&value.assignment)?;
            let a = dainet_settlement::reference_funding::Assignment::decode(bytes.as_slice())?;
            ensure!(
                a.encode_to_vec() == bytes && bytes.len() <= 2048,
                "historical assignment encoding"
            );
            a
        };
        ensure!(
            historical.genesis == assignment.genesis
                && (profile.reference_rules()? == 8 || historical.policy == assignment.policy)
                && historical.policy == hex32(&value.policy, "stored reservation policy")?
                && (profile.reference_rules()? >= 4 || historical == assignment),
            "historical assignment scope"
        );
        ensure!(
            funding.payer == hex32(&value.payer, "reservation payer")?
                && funding.intent == hex32(&value.intent, "reservation intent")?
                && funding.genesis == assignment.genesis
                && funding.reservation_genesis
                    == hex32(&profile.reservation_genesis, "reservation genesis")?
                && funding.assignment == historical.id()?,
            "stored reservation funding relationship"
        );
        ensure!(
            !reservations.iter().any(
                |old: &dainet_settlement::reference_funding::Reservation| old
                    .funding
                    .as_ref()
                    .is_some_and(|old| old.intent == funding.intent)
            ),
            "duplicate stored reservation"
        );
        assignments.insert(historical.id()?, historical);
        reservations.push(reservation);
    }
    Ok(Some(SettlementState {
        current,
        height: stored.finalized_state_height,
        available: stored.available,
        sequence: stored.sequence,
        policy_enabled: stored.policy_enabled,
        assignment,
        registry,
        reservations,
        assignments,
    }))
}

/// Recover authority for a closed hold after its live watch was retired. The
/// immutable archived pair was verified before closure; fresh state still gates
/// callers. This is never used to select authority for new funding.
pub fn historical_assignment(
    config: &Config,
    state: &SettlementState,
    funding: &dainet_settlement::reference_funding::Funding,
) -> Result<dainet_settlement::reference_funding::Assignment> {
    if let Ok(assignment) = state.assignment_for(funding) {
        return Ok(assignment.clone());
    }
    let jobs = dainet_scheduler::Journal::open(&config.data_dir.join("jobs.sqlite3"))?;
    let (_, reservation) = jobs
        .closed_public_reservation(&funding.intent)?
        .context("closed reservation unavailable")?;
    let reservation =
        dainet_settlement::reference_funding::Reservation::decode(reservation.as_slice())?;
    ensure!(
        reservation.funding.as_ref() == Some(funding) && reservation.remaining == 0,
        "archived assignment funding mismatch"
    );
    let bytes = jobs
        .closed_public_assignment(&funding.intent)?
        .context("closed assignment unavailable")?;
    let assignment = dainet_settlement::reference_funding::Assignment::decode(bytes.as_slice())?;
    ensure!(
        assignment.encode_to_vec() == bytes
            && bytes.len() <= 2048
            && assignment.genesis == state.assignment.genesis
            && assignment.genesis == funding.genesis
            && (config
                .network_profile
                .as_ref()
                .map(|p| p.reference_rules())
                .transpose()?
                .is_some_and(|r| r == 8)
                || assignment.policy == state.assignment.policy)
            && funding.lines.iter().all(|line| line
                .terms
                .as_ref()
                .is_some_and(|t| t.policy == assignment.policy))
            && assignment.id()? == funding.assignment,
        "archived assignment mismatch"
    );
    Ok(assignment)
}

pub fn preview_funding(
    config: &Config,
    identity: &dainet_identity::Identity,
    funding: dainet_settlement::reference_funding::Funding,
) -> Result<serde_json::Value> {
    ensure!(
        config.mode != "private",
        "public funding unavailable in private mode"
    );
    let profile = config.network_profile.as_ref().context("network profile")?;
    let state = settlement_state(config)?
        .context("fresh settlement state unavailable")?
        .select_current(&funding.assignment)?;
    ensure!(
        state.policy_enabled,
        "work policy is retired; new funding is disabled"
    );
    ensure!(
        funding.payer == identity.public_key()
            && funding.sequence
                == state
                    .sequence
                    .checked_add(1)
                    .context("payer sequence exhausted")?
            && funding.reservation_genesis
                == hex32(&profile.reservation_genesis, "reservation genesis")?,
        "funding payer, sequence or reservation genesis mismatch"
    );
    let validated =
        dainet_settlement::reference_funding::ValidatedFunding::verify_unsigned_decision_for_rules(
            profile.reference_rules()?,
            funding,
            &state.assignment,
            state.height,
        )?;
    ensure!(
        validated.reserved() <= state.available,
        "insufficient finalized public balance"
    );
    let terms = validated.terms();
    let lines = terms
        .lines
        .iter()
        .zip(validated.line_caps())
        .map(|(line, cap)| {
            let value = line.terms.as_ref().context("missing role terms")?;
            Ok(serde_json::json!({
                "role":line.role,
                "payee":hex::encode(&value.payee),
                "maximum_units":value.maximum_units,
                "maximum_charge":cap
            }))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(serde_json::json!({
        "version":1,
        "intent":hex::encode(&terms.intent),
        "assignment":hex::encode(&terms.assignment),
        "policy":hex::encode(&state.assignment.policy),
        "provider":hex::encode(&terms.provider),
        "job":hex::encode(&terms.job),
        "available":state.available,
        "reserved":validated.reserved(),
        "maximum_debit":terms.maximum_debit,
        "provider_deadline":terms.provider_deadline,
        "review_deadline":terms.review_deadline,
        "final_deadline":terms.final_deadline,
        "verification":"independent funded review with challenge/adjudication",
        "privacy":"The provider receives the prompt; funded reviewers receive the exact prompt and runtime transcript, and funded adjudicators receive them after a challenge.",
        "lines":lines
    }))
}

fn persist(path: &Path, value: &serde_json::Value) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    ensure!(
        bytes.len() <= MAX_RESPONSE,
        "finality snapshot exceeds bound"
    );
    let parent = path.parent().context("finality snapshot parent")?;
    let temporary = parent.join(format!(
        ".finality-{}-{}.tmp",
        std::process::id(),
        hex::encode(rand::random::<[u8; 8]>())
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    let result = (|| -> Result<()> {
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        fs::File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

pub fn record_submission(
    config: &Config,
    transaction: &[u8],
    intent: &[u8],
    status: &str,
    height: Option<u64>,
    error: Option<&str>,
) -> Result<String> {
    ensure!(
        matches!(status, "submitted" | "included" | "pending"),
        "invalid submission status"
    );
    let hash = hex::encode(Sha256::digest(transaction));
    ensure!(intent.len() == 32, "invalid submission intent");
    let (_, observed_at_unix) = now()?;
    persist(
        &config.data_dir.join("public-submission.json"),
        &serde_json::json!({
            "schema_version":1,"status":status,"transaction_hash":hash,
            "intent":hex::encode(intent),
            "height":height,"observed_at_unix":observed_at_unix,"finality":false,
            "error":error
        }),
    )?;
    Ok(hash)
}

pub async fn submit_operation(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    intent: &[u8],
    operation: dainet_settlement::reference_funding::Operation,
) -> Result<dainet_api::consensus::CommitReceipt> {
    let transaction = dainet_public_application::Transaction {
        kind: 2,
        payload: operation.encode_to_vec(),
    }
    .encode_to_vec();
    submit_transaction(config, network, intent, &transaction).await
}

async fn submit_transaction(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    intent: &[u8],
    transaction: &[u8],
) -> Result<dainet_api::consensus::CommitReceipt> {
    record_submission(config, transaction, intent, "submitted", None, None)?;
    let result = if let Some(rpc) = config.consensus_rpc.as_deref() {
        dainet_api::consensus::submit_loopback(rpc, transaction, 65_536).await
    } else {
        let network = network.context("peer submission transport unavailable")?;
        let profile = config.network_profile.as_ref().context("network profile")?;
        let expected = hex::encode(Sha256::digest(transaction));
        let mut accepted = None;
        for node in &profile.finality_peers {
            let peer = dainet_p2p::node_peer(node)?;
            if let Ok(reply) = network
                .submit(
                    peer,
                    dainet_p2p::submission::Request {
                        transaction: transaction.to_vec(),
                    },
                )
                .await
            {
                ensure!(
                    reply.transaction_hash.eq_ignore_ascii_case(&expected),
                    "peer submission transaction hash mismatch"
                );
                accepted = Some(dainet_api::consensus::CommitReceipt {
                    version: 1,
                    status: "peer-consensus-mempool-accepted".into(),
                    height: 0,
                    transaction_hash: expected.clone(),
                    check_code: 0,
                    execution_code: 0,
                    finality: false,
                });
                break;
            }
        }
        accepted.context("no pinned finality peer accepted transaction")
    };
    match result {
        Ok(receipt) => {
            let expected = record_submission(config, transaction, intent, "submitted", None, None)?;
            ensure!(
                expected == receipt.transaction_hash,
                "consensus transaction hash mismatch"
            );
            Ok(receipt)
        }
        Err(error) => {
            let _ = record_submission(
                config,
                transaction,
                intent,
                "pending",
                None,
                Some(&error.to_string()),
            );
            Err(error)
        }
    }
}

pub async fn authorize_role_start(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    identity: &dainet_identity::Identity,
    payer: [u8; 32],
    intent: [u8; 32],
    role: u32,
) -> Result<dainet_api::consensus::CommitReceipt> {
    ensure!(matches!(role, 2 | 3), "invalid funded role");
    let bundles = synchronize(config, network, identity.public_key()).await?;
    let profile = config.network_profile.as_ref().context("network profile")?;
    let view = bundles[0]
        .views
        .iter()
        .find(|view| view.payer == hex::encode(payer) && view.intent == hex::encode(intent))
        .context("finalized reservation view unavailable")?;
    let state = settlement_state(config)?.context("fresh settlement state unavailable")?;
    let funded = state
        .reservations
        .iter()
        .filter_map(|r| r.funding.as_ref())
        .find(|f| f.payer == payer && f.intent == intent)
        .context("fresh reservation unavailable")?;
    let assignment = state.assignment_for(funded)?;
    let local = identity.public_key();
    let committee = if role == 2 {
        &assignment.reviewers
    } else {
        &assignment.adjudicators
    };
    ensure!(
        committee.contains(&local.to_vec()),
        "local identity is not assigned"
    );
    let reservation = state
        .reservations
        .iter()
        .find(|reservation| {
            reservation
                .funding
                .as_ref()
                .is_some_and(|funding| funding.payer == payer && funding.intent == intent)
        })
        .context("fresh reservation unavailable")?;
    let funding = reservation.funding.as_ref().context("missing funding")?;
    let work_id: [u8; 32] = funding
        .lines
        .iter()
        .find(|line| {
            line.role == role
                && line
                    .terms
                    .as_ref()
                    .is_some_and(|terms| terms.payee == local)
        })
        .and_then(|line| line.terms.as_ref())
        .context("missing local funded role line")?
        .work_id
        .as_slice()
        .try_into()?;
    let (time, _) = now()?;
    let initial = serde_json::to_vec(&bundles[0].checkpoint_light_block)?;
    let mut verifier = open_verifier(
        config,
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(profile.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
        time,
    )?;
    let account_proof = hex::decode(payer_account_proof(view))?;
    let reservation_proof = hex::decode(&view.reservation_proof)?;
    let assignment_proof = hex::decode(&view.assignment_proof)?;
    let policy_proof = hex::decode(&view.policy_proof)?;
    let role_account_proof = hex::decode(&bundles[0].account_proof)?;
    let start = verifier.sign_governed_reference_role_start_for_rules(
        profile.reference_rules()?,
        role,
        work_id,
        identity,
        &ReferenceQuery {
            application_genesis: hex32(&profile.genesis_hash, "application genesis")?,
            payer,
            intent,
            policy: hex32(&view.policy, "funded policy")?,
            maximum_header_age_seconds: profile.maximum_header_age_seconds,
        },
        GovernedRoleStartProofs {
            reference: ReferenceProofs {
                account: &account_proof,
                reservation: &reservation_proof,
                assignment: &assignment_proof,
                policy: &policy_proof,
            },
            role_account: &role_account_proof,
        },
        time,
    )?;
    submit_transaction(config, network, &intent, start.bytes()).await
}

fn observe_finalized_submission(config: &Config, intents: &[String], height: u64) -> Result<()> {
    let path = config.data_dir.join("public-submission.json");
    let bytes = match read_private(&path, 4096)? {
        Some(bytes) => bytes,
        None => return Ok(()),
    };
    ensure!(bytes.len() <= 4096, "submission state exceeds bound");
    let mut value: serde_json::Value = serde_json::from_slice(&bytes)?;
    let intent = value
        .get("intent")
        .and_then(serde_json::Value::as_str)
        .context("missing submission intent")?;
    if intents.iter().any(|candidate| candidate == intent) {
        value["status"] = serde_json::json!("finalized");
        value["height"] = serde_json::json!(height);
        value["finality"] = serde_json::json!(true);
        value["error"] = serde_json::Value::Null;
        persist(&path, &value)?;
    }
    Ok(())
}

fn checkpoint(profile: &NetworkProfile) -> Result<Checkpoint> {
    Ok(Checkpoint {
        chain_id: profile.chain_id.parse()?,
        height: profile.checkpoint_height,
        block_hash: Hash::Sha256(hex32(&profile.trusted_checkpoint, "checkpoint hash")?),
    })
}

fn durable_height(config: &Config, bundles: &[Bundle]) -> Result<u64> {
    ensure!(
        bundles.len() >= 2,
        "fewer than two finality sources available"
    );
    let profile = config.network_profile.as_ref().context("network profile")?;
    let (time, _) = now()?;
    let initial = serde_json::to_vec(&bundles[0].checkpoint_light_block)?;
    let verifier = open_verifier(
        config,
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(profile.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
        time,
    )?;
    Ok(verifier.checkpoint().height)
}

fn finality_height_hint(config: &Config, profile: &NetworkProfile) -> u64 {
    let fallback = profile.checkpoint_height.saturating_add(1);
    let Ok(Some(bytes)) = read_private(&config.data_dir.join("public-finality.json"), MAX_RESPONSE)
    else {
        return fallback;
    };
    let Ok(snapshot) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return fallback;
    };
    let trusted = snapshot
        .get("schema_version")
        .and_then(|value| value.as_u64())
        == Some(1)
        && snapshot.get("status").and_then(|value| value.as_str()) == Some("finalized")
        && snapshot
            .get("profile_fingerprint")
            .and_then(|value| value.as_str())
            == config.trusted_profile_fingerprint.as_deref();
    if !trusted {
        return fallback;
    }
    snapshot
        .get("proof_header_height")
        .and_then(|value| value.as_u64())
        .filter(|height| *height >= profile.checkpoint_height)
        .map(|height| height.max(fallback))
        .unwrap_or(fallback)
}

fn publish_projection(config: &Config, projection: &serde_json::Value) -> Result<()> {
    persist(&config.data_dir.join("public-finality.json"), projection)?;
    persist(
        &config.data_dir.join("public-finality-status.json"),
        &serde_json::json!({
            "schema_version":1,"status":"finalized","observed_at_unix":projection["observed_at_unix"]
        }),
    )
}

fn verify_and_persist(
    config: &Config,
    bundles: &[Bundle],
    account: [u8; 32],
    admission: Option<&ReservationAdmission>,
) -> Result<serde_json::Value> {
    ensure!(
        bundles.len() >= 2,
        "fewer than two finality sources available"
    );
    let profile = config.network_profile.as_ref().context("network profile")?;
    let (time, observed_at) = now()?;
    let pin = checkpoint(profile)?;
    let trust = TrustPolicy {
        trusting_period: Duration::from_secs(profile.trust_period_seconds),
        clock_drift: Duration::from_secs(2),
    };
    let initial: Vec<_> = bundles
        .iter()
        .map(|bundle| serde_json::to_vec(&bundle.checkpoint_light_block))
        .collect::<std::result::Result<_, _>>()?;
    for bytes in &initial {
        let block = decode_light_block_json(bytes)?;
        ensure!(
            block.height().value() == pin.height
                && block.signed_header.header.chain_id == pin.chain_id
                && block.signed_header.header.hash() == pin.block_hash,
            "original checkpoint identity mismatch"
        );
    }
    let candidates: Vec<Vec<Vec<u8>>> = bundles
        .iter()
        .map(|bundle| {
            let blocks: Vec<&serde_json::Value> = if bundle.schema_version == 1 {
                vec![bundle.light_block.as_ref().context("missing light block")?]
            } else {
                bundle.light_blocks.iter().collect()
            };
            blocks
                .into_iter()
                .map(serde_json::to_vec)
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(Into::into)
        })
        .collect::<Result<_>>()?;
    // Witnesses can observe adjacent tips while a block is committing. Use only
    // their common prefix and proofs from a source ending at that exact head.
    // Extra headers grant no trust, and differing hashes in the prefix retain
    // the existing conflict latch. No rollback or skipped header is accepted.
    let (proof_source, common_length) = candidates
        .iter()
        .enumerate()
        .map(|(index, blocks)| (index, blocks.len()))
        .min_by_key(|(_, length)| *length)
        .context("missing finality headers")?;
    ensure!(common_length > 0, "empty finality batch");
    let proof_bundle = &bundles[proof_source];
    let decoded: Vec<Vec<_>> = candidates
        .iter()
        .map(|candidate| {
            candidate
                .iter()
                .map(|bytes| decode_light_block_json(bytes))
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<_>>()?;
    let mut verifier = open_verifier(
        config,
        &config.data_dir.join("public-finality.sqlite3"),
        &pin,
        &initial[0],
        trust,
        time,
    )?;
    for index in 0..common_length {
        let height = decoded[0][index].height().value();
        let hash = decoded[0][index].signed_header.header.hash();
        ensure!(
            decoded
                .iter()
                .all(|batch| batch[index].height().value() == height),
            "inconsistent finality source heights"
        );
        let current = verifier.checkpoint();
        if height == current.height + 1 {
            // Preserve a valid conflicting witness before rejecting the batch.
            // Comparing raw hashes alone would hide the durable safety latch.
            for (source, batch) in decoded.iter().enumerate().skip(1) {
                if batch[index].signed_header.header.hash() != hash {
                    verifier.advance_with_witness(
                        &candidates[0][index],
                        &candidates[source][index],
                        time,
                    )?;
                    anyhow::bail!("conflicting finality sources");
                }
            }
            verifier.advance_with_witness(&candidates[0][index], &candidates[1][index], time)?;
        } else {
            ensure!(
                height == current.height
                    && hash == current.block_hash
                    && decoded
                        .iter()
                        .all(|batch| batch[index].signed_header.header.hash() == hash),
                "non-adjacent finality response"
            );
        }
    }
    let root = verifier.verified_head(time)?;
    let genesis = hex32(&profile.genesis_hash, "application genesis")?;
    if profile.reference_rules()? == 8 {
        ensure!(proof_bundle.schema_version == 5, "catalog bundle required");
        verifier.reference_catalog_for_rules(
            8,
            &dainet_finality_verifier::reference::CatalogQuery {
                application_genesis: genesis,
                maximum_header_age_seconds: profile.maximum_header_age_seconds,
            },
            &hex::decode(&proof_bundle.catalog_proof)?,
            time,
        )?;
    }
    let account_proof =
        hex::decode(&proof_bundle.account_proof).context("invalid account proof")?;
    let account_state = dainet_public_application::reference::proof::verify_account_for_rules(
        &account_proof,
        &genesis,
        root.state_height,
        &root.root,
        &account,
        profile.reference_rules()?,
    )?;
    let account_totals = if profile.schema_version == 9 {
        let totals = if let Some(totals) = &account_state.totals {
            totals.clone()
        } else {
            ensure!(
                account_proof.first() == Some(&8),
                "totals-enabled profile requires committed account totals"
            );
            // Absence was authenticated above. Accounts with economic history are retained.
            dainet_settlement::account_totals::AccountTotals::initial(0)
        };
        Some(totals.report(account_state.available)?)
    } else {
        None
    };
    let current = verifier.reference_current_for_rules(
        profile.reference_rules()?,
        &dainet_finality_verifier::reference::CurrentReferenceQuery {
            application_genesis: genesis,
            policy: hex32(&profile.work_policy, "work policy")?,
            maximum_header_age_seconds: profile.maximum_header_age_seconds,
        },
        dainet_finality_verifier::reference::CurrentReferenceProofs {
            assignment: &hex::decode(&proof_bundle.assignment_proof)?,
            policy: &hex::decode(&proof_bundle.policy_proof)?,
            registry: &hex::decode(&proof_bundle.registry_proof)?,
        },
        time,
    )?;
    let assignment = current.assignment().clone();
    let registry = current.registry();
    ensure!(
        registry.is_none_or(|p| p.network == profile.network_id),
        "registry network mismatch"
    );
    let policy_enabled = current.policy_enabled();
    let retention_identity = if profile.reference_rules()? >= 7 {
        let identity = dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?;
        dainet_scheduler::Journal::open(&config.data_dir.join("jobs.sqlite3"))?
            .enable_scoped_retention(&genesis, &identity)?;
        Some(identity)
    } else {
        None
    };
    let mut snapshots = Vec::new();
    let mut closed_intents = Vec::new();
    let incoming_watch = admission.map(ReservationAdmission::watch);
    let mut admitted = false;
    for view in &proof_bundle.views {
        let payer = hex32(&view.payer, "payer")?;
        let intent = hex32(&view.intent, "intent")?;
        let policy = hex32(&view.policy, "policy")?;
        let decode = |value: &str| hex::decode(value).context("invalid proof encoding");
        let view_account_proof = decode(&view.account_proof)?;
        let reservation_proof = decode(&view.reservation_proof)?;
        let assignment_proof = decode(&view.assignment_proof)?;
        let policy_proof = decode(&view.policy_proof)?;
        if reservation_proof.first() == Some(&8) {
            dainet_public_application::reference::proof::verify_absence_for_rules(
                &reservation_proof,
                &genesis,
                root.state_height,
                &root.root,
                2,
                &intent,
                profile.reference_rules()?,
            )?;
            // Preserve the watch for payer reconciliation. An incoming dispatch
            // or artifact still fails the required funded admission below.
            if profile.reference_rules()? >= 7 {
                let mut jobs =
                    dainet_scheduler::Journal::open(&config.data_dir.join("jobs.sqlite3"))?;
                jobs.retain_terminal_proof_for_rules(
                    profile.reference_rules()?,
                    retention_identity.as_ref().context("retention identity")?,
                    dainet_scheduler::TerminalEvidence {
                        genesis: &genesis,
                        height: root.state_height,
                        root: &root.root,
                        intent: &intent,
                        proof: &reservation_proof,
                    },
                )?;
                if jobs.terminal_watch_complete(&intent, root.state_height)? {
                    closed_intents.push(Watch {
                        payer: view.payer.clone(),
                        intent: view.intent.clone(),
                    });
                }
                verifier.retire_observed_work_for_rules(
                    profile.reference_rules()?,
                    dainet_finality_verifier::journal::WorkRetirement {
                        genesis,
                        intent,
                        reservation_proof: &reservation_proof,
                        maximum_header_age_seconds: profile.maximum_header_age_seconds,
                    },
                    time,
                )?;
            }
            continue;
        }
        let snapshot = verifier.reference_account_snapshot_for_rules(
            profile.reference_rules()?,
            &ReferenceQuery {
                application_genesis: genesis,
                payer,
                intent,
                policy,
                maximum_header_age_seconds: profile.maximum_header_age_seconds,
            },
            account,
            ReferenceProofs {
                account: &view_account_proof,
                reservation: &reservation_proof,
                assignment: &assignment_proof,
                policy: &policy_proof,
            },
            time,
        )?;
        let view_account_state = snapshot.account();
        let reservation = snapshot.reservation();
        if retention_identity.is_some() {
            dainet_scheduler::Journal::open(&config.data_dir.join("jobs.sqlite3"))?
                .register_scoped_settlement(
                    reservation.funding.as_ref().context("scoped funding")?,
                    root.state_height,
                )?;
        }
        if !view.registry_proof.is_empty() {
            let original_registry =
                dainet_public_application::reference::proof::verify_registry_for_rules(
                    &decode(&view.registry_proof)?,
                    &genesis,
                    root.state_height,
                    &root.root,
                    &snapshot.assignment().registry_policy,
                    profile.reference_rules()?,
                )?;
            ensure!(
                original_registry.network == profile.network_id,
                "funded registry network mismatch"
            );
        }
        if incoming_watch
            .as_ref()
            .is_some_and(|watch| watch.payer == view.payer && watch.intent == view.intent)
        {
            ensure!(!admitted, "duplicate incoming reservation proof");
            admission.context("reservation admission")?.validate(
                &snapshot,
                &account,
                profile.maximum_header_age_seconds,
            )?;
            admitted = true;
        }
        if reservation.remaining == 0 {
            // Commit the terminal proof-derived state before removing its watch.
            // An expiring transport envelope must not erase unfinished evidence.
            let mut jobs = dainet_scheduler::Journal::open(&config.data_dir.join("jobs.sqlite3"))?;
            jobs.close_settlement_with_assignment(
                &intent,
                root.state_height,
                &reservation.encode_to_vec(),
                snapshot.assignment(),
            )?;
            if profile.reference_rules()? >= 7 {
                jobs.retain_terminal_proof_for_rules(
                    profile.reference_rules()?,
                    retention_identity.as_ref().context("retention identity")?,
                    dainet_scheduler::TerminalEvidence {
                        genesis: &genesis,
                        height: root.state_height,
                        root: &root.root,
                        intent: &intent,
                        proof: &reservation_proof,
                    },
                )?;
                verifier.retire_scoped_work_for_rules(
                    profile.reference_rules()?,
                    dainet_finality_verifier::journal::WorkRetirement {
                        genesis,
                        intent,
                        reservation_proof: &reservation_proof,
                        maximum_header_age_seconds: profile.maximum_header_age_seconds,
                    },
                    time,
                )?;
            }
            let funding = reservation.funding.as_ref().context("closed funding")?;
            let pending_delivery = if funding.provider == account
                && !reservation.result.is_empty()
                && dainet_settlement::reference_funding::finalized_outcome(
                    reservation,
                    root.state_height,
                )?
                .0
            {
                if let Some(evidence) = jobs.provider_evidence(&intent)? {
                    let peer =
                        dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&funding.payer)))?
                            .to_string();
                    !jobs.settlement_delivered(
                        61,
                        &intent,
                        &peer,
                        &blake3::hash(&evidence).into(),
                    )?
                } else {
                    false
                }
            } else {
                false
            };
            if !pending_delivery {
                closed_intents.push(Watch {
                    payer: view.payer.clone(),
                    intent: view.intent.clone(),
                });
            }
        }
        snapshots.push(serde_json::json!({
            "payer":view.payer,"account":hex::encode(account),"intent":view.intent,"policy":view.policy,
            "available":view_account_state.available,"sequence":view_account_state.sequence,
            "reservation_remaining":reservation.remaining,"cancelled":reservation.cancelled,
            "provider_result":hex::encode(&reservation.result),"result_conflict":hex::encode(&reservation.result_conflict),
            "review_committed":reservation.review.is_some(),"conflicting_review":reservation.conflicting_review.is_some(),
            "challenge":hex::encode(&reservation.challenge),"adjudication_committed":reservation.adjudication.is_some(),
            "adjudication_conflict":hex::encode(&reservation.adjudication_conflict),"settle_at":reservation.settle_at,
            "policy_enabled":snapshot.policy_enabled(),"reservation":hex::encode(reservation.encode_to_vec()),
            "assignment":hex::encode(snapshot.assignment().encode_to_vec())
        }));
    }
    ensure!(
        admission.is_none() || admitted,
        "incoming finalized reservation proof unavailable"
    );
    if let Some(admission) = admission {
        admission.ensure_live()?;
    }
    // Node journals have no external execution markers. Broker cleanup is
    // independently verified and acknowledged in its own protected namespace.
    for item in verifier.pending_work_cleanup()? {
        verifier.acknowledge_work_cleanup(&item.funding.intent.as_slice().try_into()?)?;
    }
    if let Some(identity) = retention_identity {
        dainet_scheduler::Journal::open(&config.data_dir.join("jobs.sqlite3"))?
            .archive_terminal_settlements(&identity, &genesis, root.state_height)?;
    }
    let finalized_intents: Vec<String> = snapshots
        .iter()
        .filter_map(|value| value.get("intent")?.as_str().map(str::to_owned))
        .collect();
    let projection = serde_json::json!({
        "schema_version":1,"status":"finalized","profile_fingerprint":config.trusted_profile_fingerprint,
        "application_genesis":profile.genesis_hash,"observed_at_unix":observed_at,
        "maximum_header_age_seconds":profile.maximum_header_age_seconds,
        "finalized_state_height":root.state_height,"proof_header_height":root.proof_header_height,
        "proof_header_hash":root.proof_header_hash.to_string(),"account":hex::encode(account),"reservations":snapshots
        ,"available":account_state.available,"sequence":account_state.sequence,"account_totals":account_totals
        ,"reservation_genesis":profile.reservation_genesis,"work_policy":profile.work_policy,
        "assignment":hex::encode(assignment.encode_to_vec()),"policy_enabled":policy_enabled,
        "registry":registry.map(|p| hex::encode(p.encode_to_vec())).unwrap_or_default()
    });
    if profile.reference_rules()? != 8 {
        publish_projection(config, &projection)?;
    }
    observe_finalized_submission(config, &finalized_intents, root.state_height)?;
    if let Some(watch) = incoming_watch
        .as_ref()
        .filter(|watch| !closed_intents.contains(watch))
    {
        watch_reservation(
            config,
            &account,
            &hex32(&watch.payer, "payer")?,
            &hex32(&watch.intent, "intent")?,
        )?;
    }
    if !closed_intents.is_empty() {
        let _lock = WATCH_LOCK
            .lock()
            .map_err(|_| anyhow::anyhow!("watch lock"))?;
        let mut active = watched(config, &account)?;
        active.retain(|watch| !closed_intents.contains(watch));
        persist(
            &config.data_dir.join("public-finality-watch.json"),
            &serde_json::to_value(active)?,
        )?;
    }
    Ok(projection)
}

pub async fn refresh(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    account: [u8; 32],
) -> Result<()> {
    synchronize(config, network, account).await?;
    Ok(())
}

async fn synchronize(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    account: [u8; 32],
) -> Result<Vec<Bundle>> {
    synchronize_admitting(config, network, account, None).await
}

/// Query an authenticated request's hold without persisting a speculative watch.
/// Pinned sources and the local verifier authenticate it; only an exact funded
/// participant/prompt may extend the durable watch list. No peer-supplied proof
/// or queue acknowledgement is spending/execution authority.
pub async fn admit_reservation(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    account: [u8; 32],
    admission: ReservationAdmission,
) -> Result<()> {
    tokio::time::timeout(
        Duration::from_secs(6),
        synchronize_admitting(config, network, account, Some(&admission)),
    )
    .await
    .context("reservation synchronization deadline; retry after synchronization")??;
    Ok(())
}

async fn synchronize_admitting(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    account: [u8; 32],
    admission: Option<&ReservationAdmission>,
) -> Result<Vec<Bundle>> {
    let _lock = SYNCHRONIZE_LOCK.lock().await;
    synchronize_admitting_locked(config, network, account, admission).await
}
async fn synchronize_admitting_locked(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    account: [u8; 32],
    admission: Option<&ReservationAdmission>,
) -> Result<Vec<Bundle>> {
    let profile = config.network_profile.as_ref().context("network profile")?;
    let account_hex = hex::encode(account);
    let mut watches = watched(config, &account)?;
    if let Some(admission) = admission {
        let watch = admission.watch();
        hex32(&watch.payer, "incoming payer")?;
        hex32(&watch.intent, "incoming intent")?;
        if !watches.contains(&watch) {
            ensure!(watches.len() < 64, "finality watch list full");
            watches.push(watch);
        }
    }
    let policy = hex32(&profile.work_policy, "work policy")?;
    // A protected finalized snapshot is only a request hint. The durable light
    // client below remains authoritative and still rejects skipped, conflicting,
    // or non-adjacent headers. Include the prior verified head: the next block
    // may not exist yet, while the current head still supplies fresh authority.
    let mut requested = finality_height_hint(config, profile);
    let mut bundles = Vec::new();
    for round in 0..2 {
        bundles.clear();
        if matches!(profile.schema_version, 2..=9) {
            let network = network.context("peer finality transport unavailable")?;
            bundles = fetch_remote_bundles(
                config,
                network,
                account,
                requested,
                policy,
                &watches,
                (3, REQUESTED_FINALITY_HEADERS),
            )
            .await?;
        } else {
            let client = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(3))
                .timeout(Duration::from_secs(8))
                .build()?;
            for source in &profile.finality_sources {
                if let Ok(bundle) = fetch(
                    &client,
                    source,
                    &account_hex,
                    requested,
                    &profile.work_policy,
                    &watches,
                )
                .await
                {
                    bundles.push(bundle);
                }
            }
        }
        bundles.sort_by_key(|bundle| {
            if bundle.schema_version == 1 {
                1
            } else {
                bundle.light_blocks.len()
            }
        });
        let next =
            durable_height(config, &bundles)?.max(profile.checkpoint_height.saturating_add(1));
        if next == requested || round == 1 {
            break;
        }
        requested = next;
    }
    let mut projection = verify_and_persist(config, &bundles, account, admission)?;
    if profile.reference_rules()? == 8 {
        projection["catalog"] = catalog::refresh(
            config,
            network.context("catalog peer transport")?,
            account,
            &bundles,
        )
        .await?;
        publish_projection(config, &projection)?;
    }
    if let Some(bundle) = bundles.first() {
        recent::remember(config, account, bundle);
    }
    Ok(bundles)
}

struct DecodedReferenceProofs {
    account: Vec<u8>,
    reservation: Vec<u8>,
    assignment: Vec<u8>,
    policy: Vec<u8>,
}

// Legacy bundles are usable only when their account proof really authenticates
// the payer. The verifier still checks the exact account key and state root.
fn payer_account_proof(view: &View) -> &str {
    if view.payer_account_proof.is_empty() {
        &view.account_proof
    } else {
        &view.payer_account_proof
    }
}

fn reference_proofs(view: &View) -> Result<DecodedReferenceProofs> {
    Ok(DecodedReferenceProofs {
        account: hex::decode(payer_account_proof(view))?,
        reservation: hex::decode(&view.reservation_proof)?,
        assignment: hex::decode(&view.assignment_proof)?,
        policy: hex::decode(&view.policy_proof)?,
    })
}

/// Run the complete one-use provider path. The returned handoff has not yet
/// published evidence: the caller stages it and submits the result atomically at
/// the daemon boundary, after which the settlement worker waits for finality.
pub async fn execute_provider(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    identity: &dainet_identity::Identity,
    request: ProviderExecution,
) -> Result<ProviderCompletion> {
    ensure!(
        config.mode != "private"
            && request.payer.len() == 32
            && request.intent.len() == 32
            && !request.prompt.is_empty()
            && request.prompt.len() <= 4096
            && (1..=32).contains(&request.maximum_output_tokens),
        "invalid governed provider request"
    );
    let payer: [u8; 32] = request.payer.as_slice().try_into()?;
    let intent: [u8; 32] = request.intent.as_slice().try_into()?;
    watch_reservation(config, &identity.public_key(), &payer, &intent)?;
    let mut bundles = synchronize(config, network, identity.public_key()).await?;
    let profile = config.network_profile.as_ref().context("network profile")?;
    let state = settlement_state(config)?.context("fresh settlement state unavailable")?;
    let reservation = state
        .reservations
        .iter()
        .find(|reservation| {
            reservation
                .funding
                .as_ref()
                .is_some_and(|funding| funding.payer == payer && funding.intent == intent)
        })
        .context("funded provider reservation unavailable")?;
    let funding = reservation.funding.as_ref().context("missing funding")?;
    ensure!(
        funding.provider == identity.public_key()
            && reservation.result.is_empty()
            && reservation.result_conflict.is_empty(),
        "local identity is not the pending funded provider"
    );
    let line = funding
        .lines
        .iter()
        .find(|line| line.role == 1)
        .and_then(|line| line.terms.as_ref())
        .context("missing funded provider line")?;
    let assignment = state.assignment_for(funding)?;
    let policy = WorkPolicy {
        application_genesis: assignment.genesis.clone(),
        provider: funding.provider.clone(),
        policy: assignment.policy.clone(),
        suite: assignment.suite.clone(),
        model: assignment.model.clone(),
        runtime: assignment.runtime.clone(),
        maximum_header_age_seconds: profile.maximum_header_age_seconds,
        minimum_claim_lead_blocks: 2,
    };
    let offer = WorkOffer {
        intent,
        work_id: line.work_id.as_slice().try_into()?,
        payer,
        price_numerator: line.price_numerator,
        price_denominator: line.price_denominator,
    };
    let job = ReferenceJob::new(
        &policy,
        request.prompt.clone(),
        request.maximum_output_tokens,
    )?;
    ensure!(
        job.commitment().as_slice() == funding.job,
        "provider prompt/job mismatch"
    );
    let query = ReferenceQuery {
        application_genesis: hex32(&profile.genesis_hash, "application genesis")?,
        payer,
        intent,
        policy: assignment.policy.as_slice().try_into()?,
        maximum_header_age_seconds: profile.maximum_header_age_seconds,
    };
    let view = bundles[0]
        .views
        .iter()
        .find(|view| view.payer == hex::encode(payer) && view.intent == hex::encode(intent))
        .context("provider finality view unavailable")?;
    let proofs = reference_proofs(view)?;
    let provider_account = hex::decode(&bundles[0].account_proof)?;
    let initial = serde_json::to_vec(&bundles[0].checkpoint_light_block)?;
    let (time, _) = now()?;
    let mut verifier = open_verifier(
        config,
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(profile.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
        time,
    )?;
    let mut ticket = verifier.prepare_governed_reference_start_for_rules(
        profile.reference_rules()?,
        &policy,
        &offer,
        job,
        &query,
        GovernedStartProofs {
            reference: ReferenceProofs {
                account: &proofs.account,
                reservation: &proofs.reservation,
                assignment: &proofs.assignment,
                policy: &proofs.policy,
            },
            provider_account: &provider_account,
        },
        time,
    )?;
    let start = verifier.sign_governed_reference_start(&ticket, identity, time)?;
    drop(verifier);
    // Submission acknowledgments can be lost after consensus accepted the
    // transaction. Only the exact witnessed start authorizes execution, so keep
    // observing it and retry only the already durable signed bytes.
    let _ = submit_transaction(config, network, &intent, start.bytes()).await;
    let wait_until = std::time::Instant::now() + Duration::from_secs(60);
    let mut retry_at = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        ensure!(
            std::time::Instant::now() < wait_until,
            "provider start finality deadline"
        );
        tokio::time::sleep(Duration::from_secs(1)).await;
        if let Ok(next) = synchronize(config, network, identity.public_key()).await {
            let finalized = settlement_state(config)?.is_some_and(|state| {
                state.reservations.iter().any(|reservation| {
                    reservation.funding.as_ref().is_some_and(|funding| {
                        funding.payer == payer
                            && funding.intent == intent
                            && reservation.starts.iter().any(|start| {
                                start.work_id == ticket.command().work_id
                                    && start.nonce == ticket.command().nonce
                            })
                    })
                })
            });
            bundles = next;
            if finalized {
                break;
            }
        }
        if std::time::Instant::now() >= retry_at {
            let _ = submit_transaction(config, network, &intent, start.bytes()).await;
            retry_at = std::time::Instant::now() + Duration::from_secs(5);
        }
    }
    let view = bundles[0]
        .views
        .iter()
        .find(|view| view.payer == hex::encode(payer) && view.intent == hex::encode(intent))
        .context("finalized provider start view unavailable")?;
    let proofs = reference_proofs(view)?;
    let provider_account = hex::decode(&bundles[0].account_proof)?;
    let initial = serde_json::to_vec(&bundles[0].checkpoint_light_block)?;
    let (time, _) = now()?;
    let mut verifier = open_verifier(
        config,
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(profile.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
        time,
    )?;
    let admitted = verifier.admit_governed_reference_start(
        &mut ticket,
        &query,
        GovernedStartProofs {
            reference: ReferenceProofs {
                account: &proofs.account,
                reservation: &proofs.reservation,
                assignment: &proofs.assignment,
                policy: &proofs.policy,
            },
            provider_account: &provider_account,
        },
        time,
    )?;
    drop(verifier);
    let completed = dainet_reference_execution::execute_governed(admitted).await?;
    let evidence = completed.evidence()?;
    ensure!(
        evidence.result == completed.result().commitment(),
        "captured provider evidence/result mismatch"
    );

    bundles = synchronize(config, network, identity.public_key()).await?;
    let view = bundles[0]
        .views
        .iter()
        .find(|view| view.payer == hex::encode(payer) && view.intent == hex::encode(intent))
        .context("provider result finality view unavailable")?;
    let proofs = reference_proofs(view)?;
    let provider_account = hex::decode(&bundles[0].account_proof)?;
    let initial = serde_json::to_vec(&bundles[0].checkpoint_light_block)?;
    let (time, _) = now()?;
    let mut verifier = open_verifier(
        config,
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(profile.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
        time,
    )?;
    let signed = verifier.sign_governed_reference_result(
        completed.admission(),
        identity,
        completed.result().commitment(),
        &query,
        GovernedResultProofs {
            reference: ReferenceProofs {
                account: &proofs.account,
                reservation: &proofs.reservation,
                assignment: &proofs.assignment,
                policy: &proofs.policy,
            },
            provider_account: &provider_account,
        },
        time,
    )?;
    let artifact = Artifact {
        version: 1,
        kind: 2,
        network_id: profile.network_id.clone(),
        profile_fingerprint: config
            .trusted_profile_fingerprint
            .clone()
            .context("trusted profile fingerprint required")?,
        intent: intent.to_vec(),
        payload: evidence.encode_to_vec(),
        payer: payer.to_vec(),
    };
    dainet_protocol::settlement::validate_payload(&artifact, &identity.public_key())?;
    Ok(ProviderCompletion {
        result_transaction: signed.bytes().to_vec(),
        evidence_artifact: artifact.encode_to_vec(),
    })
}

pub async fn cancel_reservation(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    identity: &dainet_identity::Identity,
    intent: [u8; 32],
) -> Result<dainet_api::consensus::CommitReceipt> {
    ensure!(
        config.mode != "private",
        "public cancellation unavailable in private mode"
    );
    let payer = identity.public_key();
    watch_reservation(config, &payer, &payer, &intent)?;
    let bundles = synchronize(config, network, payer).await?;
    let profile = config.network_profile.as_ref().context("network profile")?;
    let view = bundles[0]
        .views
        .iter()
        .find(|view| view.payer == hex::encode(payer) && view.intent == hex::encode(intent))
        .context("finalized payer reservation unavailable")?;
    let (time, _) = now()?;
    let mut verifier = open_verifier(
        config,
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &serde_json::to_vec(&bundles[0].checkpoint_light_block)?,
        TrustPolicy {
            trusting_period: Duration::from_secs(profile.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
        time,
    )?;
    let signed = verifier.sign_reference_cancellation_for_rules(
        profile.reference_rules()?,
        identity,
        &ReferenceQuery {
            application_genesis: hex32(&profile.genesis_hash, "application genesis")?,
            payer,
            intent,
            policy: hex32(&view.policy, "funded policy")?,
            maximum_header_age_seconds: profile.maximum_header_age_seconds,
        },
        ReferenceProofs {
            account: &hex::decode(payer_account_proof(view))?,
            reservation: &hex::decode(&view.reservation_proof)?,
            assignment: &hex::decode(&view.assignment_proof)?,
            policy: &hex::decode(&view.policy_proof)?,
        },
        time,
    )?;
    submit_operation(
        config,
        network,
        &intent,
        dainet_settlement::reference_funding::Operation {
            action: Some(dainet_settlement::reference_funding::operation::Action::Control(signed)),
        },
    )
    .await
}

pub async fn authorize_quoted(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    identity: &dainet_identity::Identity,
    plan: &dainet_protocol::public_work::Plan,
) -> Result<Vec<u8>> {
    let state = settlement_state(config)?
        .context("fresh finalized state unavailable")?
        .select_current(
            &plan
                .specification
                .as_ref()
                .context("quoted specification")?
                .assignment,
        )?;
    let funding =
        dainet_protocol::public_work::funding(plan, &state.assignment, state.height, now()?.1)?;
    authorize_inner(config, network, identity, funding, Some(plan)).await
}

pub async fn recover_funding(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    identity: &dainet_identity::Identity,
    expected: &dainet_settlement::reference_funding::Funding,
) -> Result<Option<Vec<u8>>> {
    ensure!(config.mode != "private", "public funding unavailable");
    let bundles = synchronize(config, network, identity.public_key()).await?;
    let profile = config.network_profile.as_ref().context("network profile")?;
    ensure!(
        hex::encode(&expected.genesis) == profile.genesis_hash
            && hex::encode(&expected.reservation_genesis) == profile.reservation_genesis,
        "funding recovery network mismatch"
    );
    let mut verifier = open_verifier(
        config,
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &serde_json::to_vec(&bundles[0].checkpoint_light_block)?,
        TrustPolicy {
            trusting_period: Duration::from_secs(profile.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
        now()?.0,
    )?;
    verifier.signed_reference_funding(identity, expected)
}

pub async fn reconcile_expired_funding(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    identity: &dainet_identity::Identity,
    expected: &dainet_settlement::reference_funding::Funding,
) -> Result<u64> {
    ensure!(
        config.mode != "private" && expected.payer == identity.public_key(),
        "funding reconciliation scope"
    );
    watch_reservation(
        config,
        &identity.public_key(),
        &expected.payer,
        &expected.intent,
    )?;
    let bundles = synchronize(config, network, identity.public_key()).await?;
    let profile = config.network_profile.as_ref().context("network profile")?;
    ensure!(
        hex::encode(&expected.genesis) == profile.genesis_hash
            && hex::encode(&expected.reservation_genesis) == profile.reservation_genesis,
        "reconciliation network mismatch"
    );
    let view = bundles[0]
        .views
        .iter()
        .find(|view| {
            view.payer == hex::encode(&expected.payer)
                && view.intent == hex::encode(&expected.intent)
        })
        .context("authenticated reservation absence unavailable")?;
    let mut verifier = open_verifier(
        config,
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &serde_json::to_vec(&bundles[0].checkpoint_light_block)?,
        TrustPolicy {
            trusting_period: Duration::from_secs(profile.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
        now()?.0,
    )?;
    let height = verifier.retire_expired_funding_for_rules(
        profile.reference_rules()?,
        identity,
        dainet_finality_verifier::reference_funding::FundingRetirement {
            genesis: hex32(&profile.genesis_hash, "application genesis")?,
            expected,
            account_proof: &hex::decode(&bundles[0].account_proof)?,
            absence_proof: &hex::decode(&view.reservation_proof)?,
            maximum_header_age_seconds: profile.maximum_header_age_seconds,
        },
        now()?.0,
    )?;
    let _lock = WATCH_LOCK
        .lock()
        .map_err(|_| anyhow::anyhow!("watch lock"))?;
    let mut watches = watched(config, &identity.public_key())?;
    watches.retain(|watch| {
        !(watch.payer == hex::encode(&expected.payer)
            && watch.intent == hex::encode(&expected.intent))
    });
    persist(
        &config.data_dir.join("public-finality-watch.json"),
        &serde_json::to_value(watches)?,
    )?;
    Ok(height)
}

pub async fn authorize(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    identity: &dainet_identity::Identity,
    funding: dainet_settlement::reference_funding::Funding,
) -> Result<Vec<u8>> {
    authorize_inner(config, network, identity, funding, None).await
}

async fn authorize_inner(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    identity: &dainet_identity::Identity,
    funding: dainet_settlement::reference_funding::Funding,
    quoted: Option<&dainet_protocol::public_work::Plan>,
) -> Result<Vec<u8>> {
    ensure!(
        config.mode != "private",
        "public funding unavailable in private mode"
    );
    let bundles = synchronize(config, network, identity.public_key()).await?;
    let profile = config.network_profile.as_ref().context("network profile")?;
    let funding_policy: [u8; 32] = funding
        .lines
        .first()
        .and_then(|line| line.terms.as_ref())
        .context("funding policy line")?
        .policy
        .as_slice()
        .try_into()?;
    ensure!(
        profile.reference_rules()? == 8
            || funding_policy == hex32(&profile.work_policy, "work policy")?,
        "funding policy outside legacy profile"
    );
    let selected = if profile.reference_rules()? == 8 {
        Some(
            catalog::selected(
                config,
                network.context("catalog transport")?,
                identity.public_key(),
                funding_policy,
                &bundles,
            )
            .await?,
        )
    } else {
        None
    };
    let (time, _) = now()?;
    let initial = serde_json::to_vec(&bundles[0].checkpoint_light_block)?;
    let mut verifier = open_verifier(
        config,
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(profile.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
        time,
    )?;
    let account = hex::decode(&bundles[0].account_proof)?;
    let assignment = hex::decode(
        selected
            .as_ref()
            .map_or(&bundles[0].assignment_proof, |s| &s.assignment_proof),
    )?;
    let policy = hex::decode(
        selected
            .as_ref()
            .map_or(&bundles[0].policy_proof, |s| &s.policy_proof),
    )?;
    if let Some(plan) = quoted {
        let state = settlement_state(config)?
            .context("fresh finalized quote state unavailable")?
            .select_current(&funding.assignment)?;
        ensure!(
            dainet_protocol::public_work::funding(plan, &state.assignment, state.height, now()?.1)?
                == funding,
            "quote changed before payer signature"
        );
    }
    let intent = funding.intent.clone();
    let signed = verifier.authorize_funding_for_rules(
        profile.reference_rules()?,
        identity,
        FundingAuthorization {
            genesis: hex32(&profile.genesis_hash, "application genesis")?,
            reservation_genesis: hex32(&profile.reservation_genesis, "reservation genesis")?,
            work_policy: funding_policy,
            maximum_header_age_seconds: profile.maximum_header_age_seconds,
            funding,
            proofs: FundingProofs {
                registry: &hex::decode(
                    selected
                        .as_ref()
                        .map_or(&bundles[0].registry_proof, |s| &s.registry_proof),
                )?,
                account: &account,
                assignment: &assignment,
                policy: &policy,
            },
        },
        time,
    )?;
    watch_reservation(
        config,
        &identity.public_key(),
        &identity.public_key(),
        &intent,
    )?;
    Ok(signed)
}

pub fn start(
    config: Arc<Config>,
    network: Option<dainet_p2p::Handle>,
    account: [u8; 32],
) -> Option<tokio::task::JoinHandle<()>> {
    (config.mode != "private").then(|| {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                if let Err(error) = synchronize(&config, network.as_ref(), account).await {
                    let state = if error.to_string().contains("conflict") {
                        "conflict"
                    } else {
                        "unavailable"
                    };
                    let observed_at_unix = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |value| value.as_secs());
                    if state != "conflict" && finalized_snapshot_is_fresh(&config, observed_at_unix)
                    {
                        continue;
                    }
                    let _ = persist(
                        &config.data_dir.join("public-finality-status.json"),
                        &serde_json::json!({
                            "schema_version":1,"status":state,"observed_at_unix":observed_at_unix,
                            "error":error.to_string()
                        }),
                    );
                }
            }
        })
    })
}

pub fn start_peer_service(
    config: Arc<Config>,
    local_node: String,
    mut requests: tokio::sync::mpsc::Receiver<dainet_p2p::FinalityRequest>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        // Match the existing four-request P2P bound. A slow RPC must not
        // serialize all peers; abandoned requests must stop consuming the queue.
        let mut workers = tokio::task::JoinSet::new();
        loop {
            tokio::select! {
                Some(_) = workers.join_next(), if !workers.is_empty() => {},
                next = requests.recv(), if workers.len() < 4 => {
                    let Some(request) = next else { break };
                    if !request.reply.is_closed() {
                        workers.spawn(serve_peer_request(config.clone(), local_node.clone(), request));
                    }
                }
            }
        }
        while workers.join_next().await.is_some() {}
    })
}

async fn serve_peer_request(
    config: Arc<Config>,
    local_node: String,
    mut request: dainet_p2p::FinalityRequest,
) {
    let build = async {
        let profile = config
            .network_profile
            .as_ref()
            .context("network profile unavailable")?;
        ensure!(
            matches!(profile.schema_version, 2..=9) && profile.finality_peers.contains(&local_node),
            "local node is not a pinned finality peer"
        );
        let rpc = config
            .consensus_rpc
            .as_deref()
            .context("local consensus RPC unavailable")?;
        let query = dainet_consensus_adapter::finality_source::Query {
            account: request.query.account.as_slice().try_into()?,
            height: request.query.height,
            policy: request.query.policy.as_slice().try_into()?,
            watches: request
                .query
                .watches
                .iter()
                .map(|watch| {
                    Ok(dainet_consensus_adapter::finality_source::Watch {
                        payer: watch.payer.as_slice().try_into()?,
                        intent: watch.intent.as_slice().try_into()?,
                    })
                })
                .collect::<Result<_>>()?,
            maximum_headers: request.query.maximum_headers,
            headers_only: request.query.headers_only,
            catalog_policies: request
                .query
                .catalog_policies
                .iter()
                .map(|p| p.as_slice().try_into().context("catalog policy selector"))
                .collect::<Result<_>>()?,
            catalog_genesis: if request.query.catalog_genesis.is_empty() {
                None
            } else {
                Some(
                    request
                        .query
                        .catalog_genesis
                        .as_slice()
                        .try_into()
                        .context("catalog genesis selector")?,
                )
            },
        };
        dainet_consensus_adapter::finality_source::bundle(rpc, profile.checkpoint_height, &query)
            .await
    };
    let result = tokio::select! {
        _ = request.reply.closed() => return,
        result = tokio::time::timeout(Duration::from_secs(7), build) => {
            result.context("finality bundle preparation deadline").and_then(|value| value)
        }
    };
    let reply = match result {
        Ok(bundle) => dainet_p2p::finality::Reply {
            bundle,
            error: String::new(),
        },
        Err(error) => {
            eprintln!(
                "{}",
                serde_json::json!({
                    "event":"peer_finality_service_error",
                    "error":error.to_string()
                })
            );
            dainet_p2p::finality::Reply {
                bundle: Vec::new(),
                error: "finality_unavailable".into(),
            }
        }
    };
    let _ = request.reply.send(reply);
}

pub fn start_submission_service(
    config: Arc<Config>,
    local_node: String,
    mut requests: tokio::sync::mpsc::Receiver<dainet_p2p::SubmissionRequest>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            let result = async {
                let profile = config
                    .network_profile
                    .as_ref()
                    .context("network profile unavailable")?;
                ensure!(
                    matches!(profile.schema_version, 2..=9)
                        && profile.finality_peers.contains(&local_node),
                    "local node is not a pinned submission peer"
                );
                let rpc = config
                    .consensus_rpc
                    .as_deref()
                    .context("local consensus RPC unavailable")?;
                let _authenticated_peer = request.peer;
                tokio::time::timeout(
                    Duration::from_secs(6),
                    dainet_api::consensus::submit_loopback(
                        rpc,
                        &request.request.transaction,
                        65_536,
                    ),
                )
                .await
                .context("submission service deadline")?
            }
            .await;
            let reply = match result {
                Ok(receipt) => dainet_p2p::submission::Reply {
                    transaction_hash: receipt.transaction_hash,
                    error: String::new(),
                },
                Err(error) => {
                    // Error categories only: never log signed bytes or prompts.
                    eprintln!(
                        "{}",
                        serde_json::json!({
                            "event":"peer_submission_service_error", "error":error.to_string()
                        })
                    );
                    dainet_p2p::submission::Reply {
                        transaction_hash: String::new(),
                        error: "submission_unavailable_or_rejected".into(),
                    }
                }
            };
            let _ = request.reply.send(reply);
        }
    })
}

#[cfg(test)]
#[path = "finality_admission_tests.rs"]
mod admission_tests;

#[cfg(test)]
mod registry_relay_tests {
    use super::*;
    use crate::runtime_registry::{RegistryPin, RegistryTrust};
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn relay_pairs_exact_common_tip_and_broker_resumes_verified_progress() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../../docs/public/evidence/completion-20261030-runtime-registry-active-bundles.json")).unwrap();
        let mut bundles: Vec<Bundle> = serde_json::from_value(fixture["bundles"].clone()).unwrap();
        let initial = decode_light_block_json(
            &serde_json::to_vec(&bundles[0].checkpoint_light_block).unwrap(),
        )
        .unwrap();
        let pin = RegistryPin {
            rules: 5,
            fingerprint: "42".repeat(32),
            checkpoint: Checkpoint {
                chain_id: initial.signed_header.header.chain_id.clone(),
                height: initial.height().value(),
                block_hash: initial.signed_header.header.hash(),
            },
            genesis: hex::decode(fixture["application_genesis"].as_str().unwrap())
                .unwrap()
                .try_into()
                .unwrap(),
            policy: [2; 32],
            network: "registry-engine-test".into(),
            trust_seconds: 3600,
            maximum_age: 30,
        };
        let expected = registry_update(&pin, &bundles).unwrap();
        // Different tips must select the proofs ending at the common prefix,
        // regardless of response order. The appended tail is deliberately not
        // a valid successor: it must never be relayed as part of that prefix.
        bundles[0]
            .light_blocks
            .push(serde_json::json!({"unverified_tail":true}));
        bundles[0].registry_proof = "00".into();
        let update = registry_update(&pin, &bundles).unwrap();
        assert!(update.primary == expected.witness && update.witness == expected.primary);
        assert!(
            update.assignment == expected.assignment
                && update.policy == expected.policy
                && update.registry == expected.registry
        );
        bundles.swap(0, 1);
        assert!(registry_update(&pin, &bundles).unwrap() == update);
        assert!(registry_update(&pin, &bundles[..1]).is_err());
        let mut bad = bundles.clone();
        bad[1].checkpoint_light_block = bad[1].light_blocks[0].clone();
        assert!(registry_update(&pin, &bad).is_err());
        bad = bundles.clone();
        bad[0].light_blocks.clear();
        assert!(registry_update(&pin, &bad).is_err());
        bad = bundles.clone();
        bad[0].schema_version = 1;
        assert!(registry_update(&pin, &bad).is_err());
        // Keep a disagreeing successor intact for the independent verifier.
        bad = bundles.clone();
        bad[1].light_blocks[0]["signed_header"]["header"]["app_hash"] =
            serde_json::json!("00".repeat(32));
        let conflicting = registry_update(&pin, &bad).unwrap();
        assert_ne!(conflicting.primary, conflicting.witness);
        let now = (decode_light_block_json(update.primary.last().unwrap())
            .unwrap()
            .signed_header
            .header
            .time
            + Duration::from_secs(1))
        .unwrap();
        let directory = std::env::temp_dir().join(format!(
            "dainet-courier-proof-{}",
            hex::encode(rand::random::<[u8; 16]>())
        ));
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let initial_height = pin.checkpoint.height;
        let trust = RegistryTrust::new(&directory, pin).unwrap();
        assert!(trust.update(&conflicting.encode_to_vec(), now).is_err());
        assert_eq!(
            trust.height(&update.checkpoint, now).unwrap(),
            initial_height
        );
        let mut interrupted = update.clone();
        interrupted.registry.clear();
        // An authenticated missing registry is a valid unavailable state; it
        // records progress while authority() still refuses execution.
        assert_eq!(
            trust.update(&interrupted.encode_to_vec(), now).unwrap(),
            initial_height + 1
        );
        assert_eq!(
            trust.height(&update.checkpoint, now).unwrap(),
            initial_height + 1
        );
        assert!(trust.authority(now).is_err());
        interrupted = update.clone();
        interrupted.registry[0] ^= 1;
        assert!(trust.update(&interrupted.encode_to_vec(), now).is_err());
        assert!(trust.authority(now).is_err());
        assert_eq!(
            trust.update(&update.encode_to_vec(), now).unwrap(),
            initial_height + 1
        );
        assert_eq!(trust.authority(now).unwrap().assignment().epoch, 2);
        // A stale intermediate batch can preserve cryptographically verified
        // progress, but it cannot restore authority from an expired proof.
        let late = (now + Duration::from_secs(31)).unwrap();
        assert!(trust.update(&update.encode_to_vec(), late).is_err());
        assert_eq!(
            trust.height(&update.checkpoint, late).unwrap(),
            initial_height + 1
        );
        assert!(trust.authority(late).is_err());
        fs::remove_dir_all(directory).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dainet_settlement::{
        reference_funding::{Assignment, Funding, RoleLine},
        wire::Line,
    };
    use std::os::unix::fs::PermissionsExt;

    fn key() -> Vec<u8> {
        dainet_identity::Identity::generate().public_key().to_vec()
    }

    pub(super) fn funding_fixture(payer: Vec<u8>) -> (Assignment, Funding) {
        let mut assignment = Assignment {
            genesis: vec![1; 32],
            policy: vec![2; 32],
            epoch: 1,
            model: vec![3; 32],
            runtime: vec![4; 32],
            suite: vec![5; 32],
            reviewers: (0..4).map(|_| key()).collect(),
            adjudicators: (0..4).map(|_| key()).collect(),
            challenge_blocks: 5,
            maximum_lifetime_blocks: 100,
            registry_policy: vec![],
        };
        assignment.reviewers.sort();
        assignment.adjudicators.sort();
        let provider = key();
        let mut lines = Vec::new();
        for (role, payees) in [
            (1, vec![provider.clone()]),
            (2, assignment.reviewers.clone()),
            (3, assignment.adjudicators.clone()),
        ] {
            for payee in payees {
                lines.push(RoleLine {
                    role,
                    terms: Some(Line {
                        work_id: vec![u8::try_from(lines.len() + 1).unwrap(); 32],
                        payee,
                        policy: assignment.policy.clone(),
                        job_commitment: vec![8; 32],
                        maximum_units: if role == 1 { 32 } else { 1 },
                        price_numerator: if role == 1 { 3 } else { 2 },
                        price_denominator: 1,
                    }),
                });
            }
        }
        let funding = Funding {
            version: 2,
            genesis: assignment.genesis.clone(),
            payer,
            sequence: 1,
            intent: vec![9; 32],
            assignment: assignment.id().unwrap(),
            job: vec![8; 32],
            provider,
            lines,
            maximum_debit: 200,
            provider_deadline: 10,
            review_deadline: 20,
            final_deadline: 30,
            reservation_genesis: vec![10; 32],
        };
        (assignment, funding)
    }

    #[tokio::test]
    async fn funding_preview_uses_exact_reservation_and_profile_genesis() {
        let directory = std::env::temp_dir().join(format!(
            "dainet-funding-preview-{}-{}",
            std::process::id(),
            hex::encode(rand::random::<[u8; 8]>())
        ));
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let identity =
            dainet_identity::Identity::load_or_create(&directory.join("identity.key")).unwrap();
        let (assignment, funding) = funding_fixture(identity.public_key().to_vec());
        let profile = NetworkProfile {
            schema_version: 1,
            kind: "invited-testnet".into(),
            network_id: "funding-preview-test".into(),
            genesis_hash: "01".repeat(32),
            chain_id: format!("dainet-{}", "11".repeat(20)),
            checkpoint_height: 2,
            trusted_checkpoint: "22".repeat(32),
            trust_period_seconds: 86_400,
            maximum_header_age_seconds: 30,
            reservation_genesis: "0a".repeat(32),
            work_policy: hex::encode(&assignment.policy),
            protocol: "/dainet/identify/6".into(),
            bootstrap: vec!["/ip4/127.0.0.1/tcp/30333/p2p/test".into()],
            relays: vec![],
            finality_sources: vec![
                "http://127.0.0.1:26657".into(),
                "http://127.0.0.1:26658".into(),
            ],
            finality_peers: vec![],
            registry_policy: None,
            invited_nodes: vec![],
        };
        let (_, observed_at_unix) = now().unwrap();
        persist(
            &directory.join("public-finality.json"),
            &serde_json::json!({
                "schema_version":1,
                "profile_fingerprint":"ab".repeat(32),
                "application_genesis":profile.genesis_hash,
                "reservation_genesis":profile.reservation_genesis,
                "work_policy":profile.work_policy,
                "account":hex::encode(identity.public_key()),
                "policy_enabled":true,
                "proof_header_height":2,
                "proof_header_hash":"22".repeat(32),
                "status":"finalized",
                "observed_at_unix":observed_at_unix,
                "finalized_state_height":1,
                "available":112,
                "sequence":0,
                "assignment":hex::encode(assignment.encode_to_vec()),
                "reservations":[]
            }),
        )
        .unwrap();
        let mut config = Config::system();
        config.mode = "public-testnet".into();
        config.data_dir = directory.clone();
        config.network_profile = Some(profile);
        config.trusted_profile_fingerprint = Some("ab".repeat(32));

        let preview = preview_funding(&config, &identity, funding.clone()).unwrap();
        assert_eq!(preview["available"], 112);
        assert_eq!(preview["reserved"], 112);
        assert_eq!(preview["maximum_debit"], 200);

        let mut foreign = funding.clone();
        foreign.reservation_genesis = vec![11; 32];
        assert!(preview_funding(&config, &identity, foreign).is_err());
        let snapshot_path = directory.join("public-finality.json");
        let original: serde_json::Value =
            serde_json::from_slice(&fs::read(&snapshot_path).unwrap()).unwrap();
        for (field, value) in [
            ("profile_fingerprint", serde_json::json!("foreign")),
            ("application_genesis", serde_json::json!("ff".repeat(32))),
            ("reservation_genesis", serde_json::json!("ff".repeat(32))),
            ("account", serde_json::json!(hex::encode(key()))),
            ("proof_header_height", serde_json::json!(3)),
            (
                "observed_at_unix",
                serde_json::json!(observed_at_unix + 120),
            ),
            (
                "observed_at_unix",
                serde_json::json!(observed_at_unix.saturating_sub(60)),
            ),
        ] {
            let mut altered = original.clone();
            altered[field] = value;
            persist(&snapshot_path, &altered).unwrap();
            assert!(
                settlement_state(&config).is_err(),
                "accepted altered {field}"
            );
        }
        persist(&snapshot_path, &original).unwrap();
        let mut retired = original.clone();
        retired["policy_enabled"] = serde_json::json!(false);
        persist(&snapshot_path, &retired).unwrap();
        assert!(!settlement_state(&config).unwrap().unwrap().policy_enabled);
        assert!(preview_funding(&config, &identity, funding.clone()).is_err());
        persist(&snapshot_path, &original).unwrap();
        for status in ["conflict", "unavailable", "invalid"] {
            persist(
                &directory.join("public-finality-status.json"),
                &serde_json::json!({"schema_version":1,"status":status}),
            )
            .unwrap();
            assert!(
                settlement_state(&config).is_err(),
                "accepted status {status}"
            );
        }
        persist(
            &directory.join("public-finality-status.json"),
            &serde_json::json!({"schema_version":1,"status":"finalized"}),
        )
        .unwrap();
        assert!(settlement_state(&config).unwrap().is_some());
        // Real identities, owner-only snapshot and SQLite journal; this tests
        // admission only. It does not stand in for consensus or runtime evidence.
        let payer = dainet_identity::Identity::generate();
        let mut funded = funding;
        funded.payer = payer.public_key().to_vec();
        funded.provider = identity.public_key().to_vec();
        let job = ReferenceJob::new(
            &WorkPolicy {
                application_genesis: assignment.genesis.clone(),
                provider: funded.provider.clone(),
                policy: assignment.policy.clone(),
                model: assignment.model.clone(),
                runtime: assignment.runtime.clone(),
                suite: assignment.suite.clone(),
                maximum_header_age_seconds: 30,
                minimum_claim_lead_blocks: 2,
            },
            "a committed prompt".into(),
            2,
        )
        .unwrap();
        funded.job = job.commitment().to_vec();
        for line in &mut funded.lines {
            let terms = line.terms.as_mut().unwrap();
            terms.job_commitment = funded.job.clone();
            if line.role == 1 {
                terms.payee = funded.provider.clone();
            }
        }
        let reservation = dainet_settlement::reference_funding::Reservation {
            funding: Some(funded.clone()),
            remaining: 112,
            ..Default::default()
        };
        let mut with_hold = original.clone();
        with_hold["reservations"] = serde_json::json!([{
            "payer":hex::encode(payer.public_key()),"account":hex::encode(identity.public_key()),
            "intent":hex::encode(&funded.intent),"policy":hex::encode(&assignment.policy),
            "reservation":hex::encode(reservation.encode_to_vec())
        }]);
        persist(&snapshot_path, &with_hold).unwrap();
        config.sharing = true;
        config.cache_dir = directory.join("cache");
        let store = Arc::new(std::sync::Mutex::new(
            dainet_store::Store::open(&config.cache_dir, 1_048_576).unwrap(),
        ));
        let engine =
            crate::runtime_client::Engine::new(config.clone(), None, store, identity, None)
                .unwrap();
        assert!(crate::public_quotes::require_offer(&engine, &funded, 1).is_err());
        crate::public_quotes::test_offer(&engine, &funded, 1);
        crate::public_quotes::require_offer(&engine, &funded, 1).unwrap();
        let mut cheaper = funded.clone();
        cheaper
            .lines
            .iter_mut()
            .find(|line| line.role == 1)
            .unwrap()
            .terms
            .as_mut()
            .unwrap()
            .price_numerator += 1;
        assert!(crate::public_quotes::require_offer(&engine, &cheaper, 1).is_err());
        let dispatch = dainet_protocol::settlement::ProviderDispatch {
            version: 1,
            network_id: "funding-preview-test".into(),
            profile_fingerprint: "ab".repeat(32),
            execution: Some(ProviderExecution {
                payer: payer.public_key().to_vec(),
                intent: funded.intent.clone(),
                prompt: "a committed prompt".into(),
                maximum_output_tokens: 2,
            }),
        };
        let sign = |value: &dainet_protocol::settlement::ProviderDispatch| {
            dainet_protocol::sign(
                &payer,
                20,
                1,
                observed_at_unix,
                observed_at_unix + 60,
                value.encode_to_vec(),
            )
            .unwrap()
        };
        let rpc = dainet_store::rpc::Request {
            operation: 67,
            id: hex::encode(&funded.intent),
            data: sign(&dispatch),
            ..Default::default()
        };
        let peer = payer.peer_id().unwrap();
        persist(&snapshot_path, &original).unwrap();
        assert!(crate::public_dispatch::receive(&engine, &peer, &rpc)
            .await
            .is_err());
        assert!(!directory.join("public-finality-watch.json").exists());
        persist(&snapshot_path, &with_hold).unwrap();
        assert!(crate::public_dispatch::receive(&engine, "wrong-peer", &rpc)
            .await
            .is_err());
        let mut altered = dispatch.clone();
        altered.profile_fingerprint = "foreign".into();
        assert!(crate::public_dispatch::receive(
            &engine,
            &peer,
            &dainet_store::rpc::Request {
                data: sign(&altered),
                ..rpc.clone()
            }
        )
        .await
        .is_err());
        altered = dispatch.clone();
        altered.execution.as_mut().unwrap().prompt = "different prompt".into();
        assert!(crate::public_dispatch::receive(
            &engine,
            &peer,
            &dainet_store::rpc::Request {
                data: sign(&altered),
                ..rpc.clone()
            }
        )
        .await
        .is_err());
        assert!(engine
            .jobs
            .lock()
            .unwrap()
            .claim_dispatch()
            .unwrap()
            .is_none());
        engine.paused.send_replace(true);
        assert!(crate::public_dispatch::receive(&engine, &peer, &rpc)
            .await
            .is_err());
        engine.paused.send_replace(false);
        let evidence = dainet_protocol::settlement::EvidenceReference {
            version: 1,
            result: vec![1; 32],
            transcript: vec![2; 32],
            content_root: format!("blake3:{}", "03".repeat(32)),
            ..Default::default()
        };
        let artifact = Artifact {
            version: 1,
            kind: 2,
            network_id: "funding-preview-test".into(),
            profile_fingerprint: "ab".repeat(32),
            payer: funded.payer.clone(),
            intent: funded.intent.clone(),
            payload: evidence.encode_to_vec(),
        };
        let artifact_rpc =
            |issuer: &dainet_identity::Identity, value: &Artifact| dainet_store::rpc::Request {
                operation: 61,
                id: hex::encode(&value.intent),
                data: dainet_protocol::sign(
                    issuer,
                    14,
                    1,
                    observed_at_unix,
                    observed_at_unix + 60,
                    value.encode_to_vec(),
                )
                .unwrap(),
                ..Default::default()
            };
        // A valid signature from an unrelated peer cannot allocate inbox/watch state.
        assert!(crate::market::settlement_transport(
            &engine,
            &peer,
            &artifact_rpc(&payer, &artifact)
        )
        .await
        .is_err());
        let mut unknown = artifact.clone();
        unknown.intent = vec![77; 32];
        assert!(crate::market::settlement_transport(
            &engine,
            &engine.identity.peer_id().unwrap(),
            &artifact_rpc(&engine.identity, &unknown)
        )
        .await
        .is_err());
        assert!(engine
            .jobs
            .lock()
            .unwrap()
            .settlement_inbox(observed_at_unix)
            .unwrap()
            .is_empty());
        assert!(!directory.join("public-finality-watch.json").exists());
        let provider_rpc = artifact_rpc(&engine.identity, &artifact);
        for _ in 0..2 {
            crate::market::settlement_transport(
                &engine,
                &engine.identity.peer_id().unwrap(),
                &provider_rpc,
            )
            .await
            .unwrap();
        }
        assert_eq!(
            engine
                .jobs
                .lock()
                .unwrap()
                .settlement_inbox(observed_at_unix)
                .unwrap()
                .len(),
            1
        );
        for _ in 0..2 {
            let reply = crate::public_dispatch::receive(&engine, &peer, &rpc)
                .await
                .unwrap();
            let value: serde_json::Value = serde_json::from_slice(&reply.data).unwrap();
            assert_eq!(value["state"], "QUEUED");
            assert_eq!(value["finality"], false);
        }
        assert!(engine
            .jobs
            .lock()
            .unwrap()
            .claim_dispatch()
            .unwrap()
            .is_some());
        assert!(engine
            .jobs
            .lock()
            .unwrap()
            .claim_dispatch()
            .unwrap()
            .is_none());
        persist(
            &directory.join("public-finality-status.json"),
            &serde_json::json!({"schema_version":1,"status":"conflict"}),
        )
        .unwrap();
        assert!(crate::public_dispatch::receive(&engine, &peer, &rpc)
            .await
            .is_err());
        drop(engine);
        fs::remove_dir_all(directory).unwrap();
    }
}
