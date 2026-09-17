use anyhow::{bail, ensure, Context, Result};
use dainet_api::{public_profile::NetworkProfile, Config};
use dainet_finality_verifier::{
    decode_light_block_json,
    journal::DurableVerifier,
    reference::{ReferenceProofs, ReferenceQuery},
    reference_funding::{FundingAuthorization, FundingProofs},
    reference_role::GovernedRoleStartProofs,
    Checkpoint, FinalityVerifier, TrustPolicy,
};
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
        assignment,
        reservations,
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
    identity: &dainet_identity::Identity,
    payer: [u8; 32],
    intent: [u8; 32],
    role: u32,
) -> Result<dainet_api::consensus::CommitReceipt> {
    ensure!(matches!(role, 2 | 3), "invalid funded role");
    let bundles = synchronize(config, identity.public_key()).await?;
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

async fn synchronize(config: &Config, account: [u8; 32]) -> Result<Vec<Bundle>> {
    let profile = config.network_profile.as_ref().context("network profile")?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(8))
        .build()?;
    let account_hex = hex::encode(account);
    let watches = watched(config, &account)?;
    let mut requested = profile.checkpoint_height.saturating_add(1);
    let mut bundles = Vec::new();
    for round in 0..2 {
        bundles.clear();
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
        let next = durable_height(config, &bundles)?.saturating_add(1);
        if next == requested || round == 1 {
            break;
        }
        requested = next;
    }
    verify_and_persist(config, &bundles, account)?;
    Ok(bundles)
}

pub async fn authorize(
    config: &Config,
    identity: &dainet_identity::Identity,
    funding: dainet_settlement::reference_funding::Funding,
) -> Result<Vec<u8>> {
    ensure!(
        config.mode != "private",
        "public funding unavailable in private mode"
    );
    let bundles = synchronize(config, identity.public_key()).await?;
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

pub fn start(config: Arc<Config>, account: [u8; 32]) -> Option<tokio::task::JoinHandle<()>> {
    (config.mode != "private").then(|| {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                if let Err(error) = synchronize(&config, account).await {
                    let state = if error.to_string().contains("conflict") {
                        "conflict"
                    } else {
                        "unavailable"
                    };
                    let observed_at_unix = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |value| value.as_secs());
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
