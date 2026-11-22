//! Controlled live-header fixture verifier, not public onboarding or a worker.
use anyhow::{ensure, Context, Result};
use base64::Engine;
use dainet_finality_verifier::{
    decode_light_block_json,
    journal::DurableVerifier,
    reference::{ReferenceProofs, ReferenceQuery},
    Checkpoint, TrustPolicy,
};
use serde::Deserialize;
use std::{fs, io::Read, os::unix::fs::PermissionsExt, time::Duration};
use tendermint::Time;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    application_genesis: String,
    payer: String,
    intent: String,
    policy: String,
    now_unix_nanos: u64,
    blocks: Vec<serde_json::Value>,
    witness_blocks: Vec<serde_json::Value>,
    account: String,
    reservation: String,
    assignment: String,
    approval: String,
    #[serde(default)]
    current_assignment: String,
    #[serde(default)]
    registry: String,
    #[serde(default)]
    funded_registry: String,
    absent_account: String,
    absent_reservation: String,
}
fn key(value: &str) -> Result<[u8; 32]> {
    hex::decode(value)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("key length"))
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let scoped_retirement = args.len() == 3 && args[2] == "--scoped-retirement";
    let equivalent_quorums =
        scoped_retirement || (args.len() == 3 && args[2] == "--equivalent-quorums");
    let registry = equivalent_quorums || (args.len() == 3 && args[2] == "--registry");
    let rotation = registry || (args.len() == 3 && args[2] == "--rotation");
    let controls = rotation || (args.len() == 3 && args[2] == "--controls");
    ensure!(
        args.len() == 2 || controls,
        "verify-reference-fixture INPUT.json [--controls|--rotation|--registry|--equivalent-quorums]"
    );
    let rules = if scoped_retirement {
        7
    } else if equivalent_quorums {
        6
    } else if registry {
        5
    } else if rotation {
        4
    } else if controls {
        2
    } else {
        1
    };
    let mut bytes = Vec::new();
    fs::File::open(&args[1])?
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 4 * 1024 * 1024, "fixture bound");
    let f: Fixture = serde_json::from_slice(&bytes)?;
    ensure!(
        f.blocks.len() == 2 && f.witness_blocks.len() == 2,
        "exact checkpoint and successor required"
    );
    let first = serde_json::to_vec(&f.blocks[0])?;
    let b = decode_light_block_json(&first)?;
    let pin = Checkpoint {
        chain_id: b.signed_header.header.chain_id.clone(),
        height: b.height().value(),
        block_hash: b.signed_header.header.hash(),
    };
    ensure!(
        decode_light_block_json(&serde_json::to_vec(&f.witness_blocks[0])?)?
            .signed_header
            .header
            .hash()
            == pin.block_hash,
        "checkpoint witness mismatch"
    );
    let now = Time::from_unix_timestamp(
        (f.now_unix_nanos / 1_000_000_000).try_into()?,
        (f.now_unix_nanos % 1_000_000_000).try_into()?,
    )?;
    let q = ReferenceQuery {
        application_genesis: key(&f.application_genesis)?,
        payer: key(&f.payer)?,
        intent: key(&f.intent)?,
        policy: key(&f.policy)?,
        maximum_header_age_seconds: 30,
    };
    let b64 = base64::engine::general_purpose::STANDARD;
    let account = b64.decode(f.account)?;
    let reservation = b64.decode(f.reservation)?;
    let assignment = b64.decode(f.assignment)?;
    let approval = b64.decode(f.approval)?;
    let proofs = || ReferenceProofs {
        account: &account,
        reservation: &reservation,
        assignment: &assignment,
        policy: &approval,
    };
    let dir = std::env::temp_dir().join(format!(
        "dainet-live-reference-client-{}",
        hex::encode(dainet_identity::Identity::generate().public_key())
    ));
    fs::create_dir(&dir)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    let result = (|| -> Result<()> {
        let policy = TrustPolicy {
            trusting_period: Duration::from_secs(3600),
            clock_drift: Duration::from_secs(5),
        };
        let path = dir.join("trust.sqlite");
        let mut v = DurableVerifier::open(&path, &pin, &first, policy, now)?;
        v.advance_with_witness(
            &serde_json::to_vec(&f.blocks[1])?,
            &serde_json::to_vec(&f.witness_blocks[1])?,
            now,
        )?;
        if registry {
            use dainet_finality_verifier::reference::{
                CurrentReferenceProofs, CurrentReferenceQuery,
            };
            let current = v.reference_current_for_rules(
                rules,
                &CurrentReferenceQuery {
                    application_genesis: q.application_genesis,
                    policy: q.policy,
                    maximum_header_age_seconds: 30,
                },
                CurrentReferenceProofs {
                    assignment: &b64.decode(&f.current_assignment)?,
                    policy: &approval,
                    registry: &b64.decode(&f.registry)?,
                },
                now,
            )?;
            ensure!(
                !current.policy_enabled()
                    && current.registry().is_some()
                    && current.assignment().epoch == 2,
                "unexpected retired current registry authority"
            );
        }
        let snapshot = v.reference_snapshot_for_rules(rules, &q, proofs(), now)?;
        if registry {
            let original = dainet_public_application::reference::proof::verify_registry_for_rules(
                &b64.decode(&f.funded_registry)?,
                &q.application_genesis,
                snapshot.finalized().state_height,
                &snapshot.finalized().root,
                &snapshot.assignment().registry_policy,
                rules,
            )?;
            ensure!(
                original.digest()? == snapshot.assignment().registry_policy,
                "original funded registry mismatch"
            );
            ensure!(
                dainet_public_application::reference::proof::verify_registry_for_rules(
                    &b64.decode(&f.registry)?,
                    &q.application_genesis,
                    snapshot.finalized().state_height,
                    &snapshot.finalized().root,
                    &snapshot.assignment().registry_policy,
                    rules,
                )
                .is_err(),
                "current registry substituted for funded authority"
            );
            println!("LIVE_FUNDED_REGISTRY_HISTORY_AND_CURRENT_SUBSTITUTION_REJECTION_PASS");
        }
        ensure!(
            snapshot.reservation().remaining == 18
                && snapshot.account().available == 2
                && snapshot.policy_enabled() != rotation,
            "unexpected live funded snapshot"
        );
        if controls {
            let r = snapshot.reservation();
            ensure!(
                r.cancelled
                    && r.starts.len() == 1
                    && r.starts[0].nonce == [55; 32]
                    && r.result == [66; 32]
                    && r.result_conflict.is_empty(),
                "unexpected ordered control state"
            );
            ensure!(
                v.reference_snapshot(&q, proofs(), now).is_err(),
                "old client accepted new rules"
            );
        }
        let authenticated = snapshot.finalized().clone();
        let zero = dainet_public_application::reference::proof::verify_account_for_rules(
            &b64.decode(&f.absent_account)?,
            &q.application_genesis,
            authenticated.state_height,
            &authenticated.root,
            &[250; 32],
            rules,
        )?;
        ensure!(
            zero.available == 0 && zero.sequence == 0,
            "absent account projection"
        );
        dainet_public_application::reference::proof::verify_absence_for_rules(
            &b64.decode(&f.absent_reservation)?,
            &q.application_genesis,
            authenticated.state_height,
            &authenticated.root,
            2,
            &[251; 32],
            rules,
        )?;
        ensure!(
            dainet_public_application::reference::proof::verify_account_for_rules(
                &b64.decode(&f.absent_account)?,
                &q.application_genesis,
                authenticated.state_height,
                &authenticated.root,
                &q.payer,
                rules,
            )
            .is_err(),
            "absence proof hid funded payer"
        );
        println!("LIVE_REFERENCE_AUTHENTICATED_ABSENCE_PASS");
        ensure!(
            v.reference_snapshot_for_rules(
                rules,
                &q,
                proofs(),
                (now + Duration::from_secs(31)).context("time overflow")?
            )
            .is_err(),
            "stale snapshot accepted"
        );
        drop(v);
        let mut v = DurableVerifier::open(&path, &pin, &first, policy, now)?;
        ensure!(
            v.reference_snapshot_for_rules(rules, &q, proofs(), now)?
                .finalized()
                == &authenticated,
            "restart changed authenticated snapshot"
        );
        println!(
            "LIVE_REFERENCE_DURABLE_CLIENT_PROOFS_PASS state_height={} header_height={} root={}",
            authenticated.state_height,
            authenticated.proof_header_height,
            hex::encode(authenticated.root)
        );
        Ok(())
    })();
    fs::remove_dir_all(dir)?;
    result
}
