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
    Checkpoint, FinalityVerifier, TrustPolicy,
};
use dainet_protocol::settlement::{Artifact, ProviderCompletion, ProviderExecution};
use futures::StreamExt;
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

pub struct SettlementState {
    pub height: u64,
    pub available: u64,
    pub sequence: u64,
    pub assignment: dainet_settlement::reference_funding::Assignment,
    pub reservations: Vec<dainet_settlement::reference_funding::Reservation>,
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
    reservation_proof: String,
    assignment_proof: String,
    policy_proof: String,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    schema_version: u32,
    checkpoint_light_block: serde_json::Value,
    light_block: serde_json::Value,
    account_proof: String,
    assignment_proof: String,
    policy_proof: String,
    views: Vec<View>,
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
        bundle.schema_version == 1 && bundle.views.len() <= 64,
        "unsupported finality bundle"
    );
    Ok(bundle)
}

async fn fetch_peer(
    network: &dainet_p2p::Handle,
    node: &str,
    account: [u8; 32],
    height: u64,
    policy: [u8; 32],
    watches: &[Watch],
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
    };
    let reply = network.finality(peer, query).await?;
    ensure!(
        reply.bundle.len() <= MAX_RESPONSE,
        "finality response exceeds bound"
    );
    let bundle: Bundle = serde_json::from_slice(&reply.bundle)?;
    ensure!(
        bundle.schema_version == 1 && bundle.views.len() <= 64,
        "unsupported finality bundle"
    );
    Ok(bundle)
}

fn watched(config: &Config, local_account: &[u8; 32]) -> Result<Vec<Watch>> {
    let path = config.data_dir.join("public-finality-watch.json");
    let bytes = match read_private(&path, 8192)? {
        Some(bytes) => bytes,
        None => return Ok(Vec::new()),
    };
    ensure!(bytes.len() <= 8192, "finality watch list exceeds bound");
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

pub fn settlement_state(config: &Config) -> Result<Option<SettlementState>> {
    #[derive(Deserialize)]
    struct StoredReservation {
        reservation: String,
    }
    #[derive(Deserialize)]
    struct StoredState {
        status: String,
        observed_at_unix: u64,
        finalized_state_height: u64,
        available: u64,
        sequence: u64,
        assignment: String,
        reservations: Vec<StoredReservation>,
    }
    let Some(bytes) = read_private(&config.data_dir.join("public-finality.json"), MAX_RESPONSE)?
    else {
        return Ok(None);
    };
    let stored: StoredState = serde_json::from_slice(&bytes)?;
    let profile = config.network_profile.as_ref().context("network profile")?;
    let (_, at) = now()?;
    ensure!(
        stored.status == "finalized"
            && at.saturating_sub(stored.observed_at_unix) <= profile.maximum_header_age_seconds,
        "settlement finality is stale"
    );
    let assignment_bytes = hex::decode(stored.assignment)?;
    let assignment =
        dainet_settlement::reference_funding::Assignment::decode(assignment_bytes.as_slice())?;
    ensure!(
        assignment.encode_to_vec() == assignment_bytes
            && assignment.id()? == hex32(&profile.work_policy, "work policy")?,
        "stored assignment mismatch"
    );
    let mut reservations = Vec::with_capacity(stored.reservations.len());
    for value in stored.reservations {
        let bytes = hex::decode(value.reservation)?;
        let reservation =
            dainet_settlement::reference_funding::Reservation::decode(bytes.as_slice())?;
        ensure!(
            reservation.encode_to_vec() == bytes,
            "stored reservation encoding"
        );
        reservations.push(reservation);
    }
    Ok(Some(SettlementState {
        height: stored.finalized_state_height,
        available: stored.available,
        sequence: stored.sequence,
        assignment,
        reservations,
    }))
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
    let state = settlement_state(config)?.context("fresh settlement state unavailable")?;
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
        dainet_settlement::reference_funding::ValidatedFunding::verify_unsigned_decision(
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
    let temporary = parent.join(format!(".finality-{}.tmp", std::process::id()));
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
    intent: &[u8],
    operation: dainet_settlement::reference_funding::Operation,
) -> Result<dainet_api::consensus::CommitReceipt> {
    let transaction = dainet_public_application::Transaction {
        kind: 2,
        payload: operation.encode_to_vec(),
    }
    .encode_to_vec();
    submit_transaction(config, intent, &transaction).await
}

async fn submit_transaction(
    config: &Config,
    intent: &[u8],
    transaction: &[u8],
) -> Result<dainet_api::consensus::CommitReceipt> {
    let rpc = config
        .consensus_rpc
        .as_deref()
        .context("local consensus RPC is not configured")?;
    record_submission(config, transaction, intent, "submitted", None, None)?;
    match dainet_api::consensus::submit_loopback(rpc, transaction, 65_536).await {
        Ok(receipt) => {
            let expected = record_submission(
                config,
                transaction,
                intent,
                "included",
                Some(receipt.height),
                None,
            )?;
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
    let assignment = state.assignment;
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
    let mut verifier = DurableVerifier::open(
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(profile.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
        time,
    )?;
    let account_proof = hex::decode(&view.account_proof)?;
    let reservation_proof = hex::decode(&view.reservation_proof)?;
    let assignment_proof = hex::decode(&view.assignment_proof)?;
    let policy_proof = hex::decode(&view.policy_proof)?;
    let role_account_proof = hex::decode(&bundles[0].account_proof)?;
    let start = verifier.sign_governed_reference_role_start(
        role,
        work_id,
        identity,
        &ReferenceQuery {
            application_genesis: hex32(&profile.genesis_hash, "application genesis")?,
            payer,
            intent,
            policy: hex32(&profile.work_policy, "work policy")?,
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
    submit_transaction(config, &intent, start.bytes()).await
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
    let verifier = DurableVerifier::open(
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

fn verify_and_persist(config: &Config, bundles: &[Bundle], account: [u8; 32]) -> Result<()> {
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
        FinalityVerifier::from_checkpoint(&pin, decode_light_block_json(bytes)?, trust, time)?;
    }
    let candidates: Vec<_> = bundles
        .iter()
        .map(|bundle| serde_json::to_vec(&bundle.light_block))
        .collect::<std::result::Result<_, _>>()?;
    let decoded: Vec<_> = candidates
        .iter()
        .map(|bytes| decode_light_block_json(bytes))
        .collect::<Result<_>>()?;
    let height = decoded[0].height().value();
    let hash = decoded[0].signed_header.header.hash();
    ensure!(
        decoded
            .iter()
            .all(|block| block.height().value() == height
                && block.signed_header.header.hash() == hash),
        "conflicting finality sources"
    );
    let mut verifier = DurableVerifier::open(
        &config.data_dir.join("public-finality.sqlite3"),
        &pin,
        &initial[0],
        trust,
        time,
    )?;
    let current = verifier.checkpoint();
    if height == current.height + 1 {
        verifier.advance_with_witness(&candidates[0], &candidates[1], time)?;
    } else {
        ensure!(
            height == current.height && hash == current.block_hash,
            "non-adjacent finality response"
        );
    }
    let root = verifier.verified_head(time)?;
    let genesis = hex32(&profile.genesis_hash, "application genesis")?;
    let account_proof = hex::decode(&bundles[0].account_proof).context("invalid account proof")?;
    let account_state = dainet_public_application::reference::proof::verify_account_for_rules(
        &account_proof,
        &genesis,
        root.state_height,
        &root.root,
        &account,
        3,
    )?;
    let work_policy = hex32(&profile.work_policy, "work policy")?;
    let assignment = dainet_public_application::reference::proof::verify_assignment_for_rules(
        &hex::decode(&bundles[0].assignment_proof).context("invalid assignment proof")?,
        &genesis,
        root.state_height,
        &root.root,
        &work_policy,
        3,
    )?;
    let approval = dainet_public_application::reference::proof::verify_policy_for_rules(
        &hex::decode(&bundles[0].policy_proof).context("invalid policy proof")?,
        &genesis,
        root.state_height,
        &root.root,
        &work_policy,
        3,
    )?;
    ensure!(
        assignment.genesis == genesis
            && approval.enabled
            && approval.specification_root == assignment.id()?,
        "inactive or mismatched work policy"
    );
    let mut snapshots = Vec::new();
    let mut closed_intents = Vec::new();
    for view in &bundles[0].views {
        let payer = hex32(&view.payer, "payer")?;
        let intent = hex32(&view.intent, "intent")?;
        let policy = hex32(&view.policy, "policy")?;
        let decode = |value: &str| hex::decode(value).context("invalid proof encoding");
        let view_account_proof = decode(&view.account_proof)?;
        let reservation_proof = decode(&view.reservation_proof)?;
        let assignment_proof = decode(&view.assignment_proof)?;
        let policy_proof = decode(&view.policy_proof)?;
        let snapshot = verifier.reference_account_snapshot_for_rules(
            3,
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
        if reservation.remaining == 0 {
            closed_intents.push(Watch {
                payer: view.payer.clone(),
                intent: view.intent.clone(),
            });
        }
        snapshots.push(serde_json::json!({
            "payer":view.payer,"account":hex::encode(account),"intent":view.intent,"policy":view.policy,
            "available":view_account_state.available,"sequence":view_account_state.sequence,
            "reservation_remaining":reservation.remaining,"cancelled":reservation.cancelled,
            "provider_result":hex::encode(&reservation.result),"result_conflict":hex::encode(&reservation.result_conflict),
            "review_committed":reservation.review.is_some(),"conflicting_review":reservation.conflicting_review.is_some(),
            "challenge":hex::encode(&reservation.challenge),"adjudication_committed":reservation.adjudication.is_some(),
            "adjudication_conflict":hex::encode(&reservation.adjudication_conflict),"settle_at":reservation.settle_at,
            "policy_enabled":snapshot.policy_enabled(),"reservation":hex::encode(reservation.encode_to_vec())
        }));
    }
    let finalized_intents: Vec<String> = snapshots
        .iter()
        .filter_map(|value| value.get("intent")?.as_str().map(str::to_owned))
        .collect();
    persist(
        &config.data_dir.join("public-finality.json"),
        &serde_json::json!({
            "schema_version":1,"status":"finalized","profile_fingerprint":config.trusted_profile_fingerprint,
            "application_genesis":profile.genesis_hash,"observed_at_unix":observed_at,
            "maximum_header_age_seconds":profile.maximum_header_age_seconds,
            "finalized_state_height":root.state_height,"proof_header_height":root.proof_header_height,
            "proof_header_hash":root.proof_header_hash.to_string(),"account":hex::encode(account),"reservations":snapshots
            ,"available":account_state.available,"sequence":account_state.sequence
            ,"reservation_genesis":profile.reservation_genesis,"work_policy":profile.work_policy,
            "assignment":hex::encode(assignment.encode_to_vec()),"policy_enabled":approval.enabled
        }),
    )?;
    persist(
        &config.data_dir.join("public-finality-status.json"),
        &serde_json::json!({"schema_version":1,"status":"finalized","observed_at_unix":observed_at}),
    )?;
    observe_finalized_submission(config, &finalized_intents, root.state_height)?;
    if !closed_intents.is_empty() {
        let mut active = watched(config, &account)?;
        active.retain(|watch| !closed_intents.contains(watch));
        persist(
            &config.data_dir.join("public-finality-watch.json"),
            &serde_json::to_value(active)?,
        )?;
    }
    Ok(())
}

async fn synchronize(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    account: [u8; 32],
) -> Result<Vec<Bundle>> {
    let profile = config.network_profile.as_ref().context("network profile")?;
    let account_hex = hex::encode(account);
    let watches = watched(config, &account)?;
    let policy = hex32(&profile.work_policy, "work policy")?;
    let mut requested = profile.checkpoint_height.saturating_add(1);
    let mut bundles = Vec::new();
    for round in 0..2 {
        bundles.clear();
        if profile.schema_version == 2 {
            let network = network.context("peer finality transport unavailable")?;
            for peer in &profile.finality_peers {
                if let Ok(bundle) =
                    fetch_peer(network, peer, account, requested, policy, &watches).await
                {
                    bundles.push(bundle);
                }
            }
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
        let next = durable_height(config, &bundles)?.saturating_add(1);
        if next == requested || round == 1 {
            break;
        }
        requested = next;
    }
    verify_and_persist(config, &bundles, account)?;
    Ok(bundles)
}

struct DecodedReferenceProofs {
    account: Vec<u8>,
    reservation: Vec<u8>,
    assignment: Vec<u8>,
    policy: Vec<u8>,
}

fn reference_proofs(view: &View) -> Result<DecodedReferenceProofs> {
    Ok(DecodedReferenceProofs {
        account: hex::decode(&view.account_proof)?,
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
    let policy = WorkPolicy {
        application_genesis: state.assignment.genesis.clone(),
        provider: funding.provider.clone(),
        policy: state.assignment.policy.clone(),
        suite: state.assignment.suite.clone(),
        model: state.assignment.model.clone(),
        runtime: state.assignment.runtime.clone(),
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
        policy: hex32(&profile.work_policy, "work policy")?,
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
    let mut verifier = DurableVerifier::open(
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &initial,
        TrustPolicy {
            trusting_period: Duration::from_secs(profile.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
        time,
    )?;
    let mut ticket = verifier.prepare_governed_reference_start(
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
    submit_transaction(config, &intent, start.bytes()).await?;
    drop(verifier);

    let wait_until = std::time::Instant::now() + Duration::from_secs(60);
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
    let mut verifier = DurableVerifier::open(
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
    let mut verifier = DurableVerifier::open(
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

pub async fn authorize(
    config: &Config,
    network: Option<&dainet_p2p::Handle>,
    identity: &dainet_identity::Identity,
    funding: dainet_settlement::reference_funding::Funding,
) -> Result<Vec<u8>> {
    ensure!(
        config.mode != "private",
        "public funding unavailable in private mode"
    );
    let bundles = synchronize(config, network, identity.public_key()).await?;
    let profile = config.network_profile.as_ref().context("network profile")?;
    let (time, _) = now()?;
    let initial = serde_json::to_vec(&bundles[0].checkpoint_light_block)?;
    let mut verifier = DurableVerifier::open(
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
    let assignment = hex::decode(&bundles[0].assignment_proof)?;
    let policy = hex::decode(&bundles[0].policy_proof)?;
    let intent = funding.intent.clone();
    let signed = verifier.authorize_funding(
        identity,
        FundingAuthorization {
            genesis: hex32(&profile.genesis_hash, "application genesis")?,
            reservation_genesis: hex32(&profile.reservation_genesis, "reservation genesis")?,
            work_policy: hex32(&profile.work_policy, "work policy")?,
            maximum_header_age_seconds: profile.maximum_header_age_seconds,
            funding,
            proofs: FundingProofs {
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
                    if finalized_snapshot_is_fresh(&config, observed_at_unix) {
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
        while let Some(request) = requests.recv().await {
            let result = async {
                let profile = config
                    .network_profile
                    .as_ref()
                    .context("network profile unavailable")?;
                ensure!(
                    profile.schema_version == 2 && profile.finality_peers.contains(&local_node),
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
                };
                dainet_consensus_adapter::finality_source::bundle(
                    rpc,
                    profile.checkpoint_height,
                    &query,
                )
                .await
            }
            .await;
            let reply = match result {
                Ok(bundle) => dainet_p2p::finality::Reply {
                    bundle,
                    error: String::new(),
                },
                Err(_) => dainet_p2p::finality::Reply {
                    bundle: Vec::new(),
                    error: "finality_unavailable".into(),
                },
            };
            let _ = request.reply.send(reply);
        }
    })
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

    fn funding_fixture(payer: Vec<u8>) -> (Assignment, Funding) {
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

    #[test]
    fn funding_preview_uses_exact_reservation_and_profile_genesis() {
        let identity = dainet_identity::Identity::generate();
        let (assignment, funding) = funding_fixture(identity.public_key().to_vec());
        let directory = std::env::temp_dir().join(format!(
            "dainet-funding-preview-{}-{}",
            std::process::id(),
            hex::encode(rand::random::<[u8; 8]>())
        ));
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let profile = NetworkProfile {
            schema_version: 1,
            kind: "invited-testnet".into(),
            network_id: "funding-preview-test".into(),
            genesis_hash: "11".repeat(32),
            chain_id: format!("dainet-{}", "11".repeat(20)),
            checkpoint_height: 2,
            trusted_checkpoint: "22".repeat(32),
            trust_period_seconds: 86_400,
            maximum_header_age_seconds: 30,
            reservation_genesis: "0a".repeat(32),
            work_policy: hex::encode(assignment.id().unwrap()),
            protocol: "/dainet/identify/6".into(),
            bootstrap: vec!["/ip4/127.0.0.1/tcp/30333/p2p/test".into()],
            relays: vec![],
            finality_sources: vec![
                "http://127.0.0.1:26657".into(),
                "http://127.0.0.1:26658".into(),
            ],
            finality_peers: vec![],
            registry_policy: None,
        };
        let (_, observed_at_unix) = now().unwrap();
        persist(
            &directory.join("public-finality.json"),
            &serde_json::json!({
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

        let preview = preview_funding(&config, &identity, funding.clone()).unwrap();
        assert_eq!(preview["available"], 112);
        assert_eq!(preview["reserved"], 112);
        assert_eq!(preview["maximum_debit"], 200);

        let mut foreign = funding;
        foreign.reservation_genesis = vec![11; 32];
        assert!(preview_funding(&config, &identity, foreign).is_err());
        fs::remove_dir_all(directory).unwrap();
    }
}
