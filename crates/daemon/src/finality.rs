use anyhow::{bail, ensure, Context, Result};
use dainet_api::{public_profile::NetworkProfile, Config};
use dainet_finality_verifier::{
    decode_light_block_json,
    journal::DurableVerifier,
    reference::{ReferenceProofs, ReferenceQuery},
    Checkpoint, FinalityVerifier, TrustPolicy,
};
use futures::StreamExt;
use serde::Deserialize;
use std::{
    fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tendermint::{Hash, Time};

const MAX_RESPONSE: usize = 1_048_576;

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

async fn fetch(client: &reqwest::Client, source: &str, account: &str) -> Result<Bundle> {
    let url = format!("{source}/finality/v1/{account}");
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

fn persist(path: &Path, value: &serde_json::Value) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    ensure!(bytes.len() <= 65_536, "finality snapshot exceeds bound");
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

fn checkpoint(profile: &NetworkProfile) -> Result<Checkpoint> {
    Ok(Checkpoint {
        chain_id: profile.chain_id.parse()?,
        height: profile.checkpoint_height,
        block_hash: Hash::Sha256(hex32(&profile.trusted_checkpoint, "checkpoint hash")?),
    })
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
    let mut snapshots = Vec::new();
    for view in &bundles[0].views {
        let payer = hex32(&view.payer, "payer")?;
        let intent = hex32(&view.intent, "intent")?;
        let policy = hex32(&view.policy, "policy")?;
        let decode = |value: &str| hex::decode(value).context("invalid proof encoding");
        ensure!(payer == account, "finality payer is not local account");
        let account_proof = decode(&view.account_proof)?;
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
                account: &account_proof,
                reservation: &reservation_proof,
                assignment: &assignment_proof,
                policy: &policy_proof,
            },
            time,
        )?;
        let account_state = snapshot.account();
        let reservation = snapshot.reservation();
        snapshots.push(serde_json::json!({
            "payer":view.payer,"account":hex::encode(account),"intent":view.intent,"policy":view.policy,
            "available":account_state.available,"sequence":account_state.sequence,
            "reservation_remaining":reservation.remaining,"cancelled":reservation.cancelled,
            "provider_result":hex::encode(&reservation.result),"result_conflict":hex::encode(&reservation.result_conflict),
            "review_committed":reservation.review.is_some(),"conflicting_review":reservation.conflicting_review.is_some(),
            "challenge":hex::encode(&reservation.challenge),"adjudication_committed":reservation.adjudication.is_some(),
            "adjudication_conflict":hex::encode(&reservation.adjudication_conflict),"settle_at":reservation.settle_at,
            "policy_enabled":snapshot.policy_enabled()
        }));
    }
    persist(
        &config.data_dir.join("public-finality.json"),
        &serde_json::json!({
            "schema_version":1,"status":"finalized","profile_fingerprint":config.trusted_profile_fingerprint,
            "application_genesis":profile.genesis_hash,"observed_at_unix":observed_at,
            "maximum_header_age_seconds":profile.maximum_header_age_seconds,
            "finalized_state_height":root.state_height,"proof_header_height":root.proof_header_height,
            "proof_header_hash":root.proof_header_hash.to_string(),"account":hex::encode(account),"reservations":snapshots
        }),
    )?;
    persist(
        &config.data_dir.join("public-finality-status.json"),
        &serde_json::json!({"schema_version":1,"status":"finalized","observed_at_unix":observed_at}),
    )?;
    Ok(())
}

async fn cycle(config: &Config, account: [u8; 32]) -> Result<()> {
    let profile = config.network_profile.as_ref().context("network profile")?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(8))
        .build()?;
    let account_hex = hex::encode(account);
    let mut bundles = Vec::new();
    for source in &profile.finality_sources {
        if let Ok(bundle) = fetch(&client, source, &account_hex).await {
            bundles.push(bundle);
        }
    }
    verify_and_persist(config, &bundles, account)
}

pub fn start(config: Arc<Config>, account: [u8; 32]) -> Option<tokio::task::JoinHandle<()>> {
    (config.mode != "private").then(|| {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(10));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                if let Err(error) = cycle(&config, account).await {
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
