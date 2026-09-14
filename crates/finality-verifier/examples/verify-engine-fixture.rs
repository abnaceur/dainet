//! Test-only consumer of an operator-pinned checkpoint and actual engine headers.
//! The fixture's checkpoint is an explicit test trust input; this is not a public
//! onboarding mechanism, network client, or durable verification service.
use anyhow::{ensure, Context, Result};
use base64::Engine;
use dainet_finality_verifier::{
    decode_light_block_json, journal::DurableVerifier, Checkpoint, FinalityVerifier, TrustPolicy,
};
use serde::Deserialize;
use std::{io::Read, os::unix::fs::PermissionsExt, time::Duration};
use tendermint::{chain, AppHash, Hash, Time};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    chain_id: chain::Id,
    checkpoint_height: u64,
    checkpoint_hash: Hash,
    now_unix_seconds: i64,
    blocks: Vec<serde_json::Value>,
    witness_blocks: Vec<serde_json::Value>,
    expected_roots: Vec<ExpectedRoot>,
    application_genesis_id: Option<String>,
    state_proofs: Vec<StateProof>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StateProof {
    kind: String,
    key: String,
    height: u64,
    value: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedRoot {
    state_height: u64,
    #[serde(with = "tendermint::serializers::apphash")]
    root: AppHash,
}

fn main() -> Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    ensure!(args.len() == 2, "usage: verify-engine-fixture FIXTURE.json");
    let mut bytes = Vec::new();
    std::fs::File::open(&args[1])?
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 4 * 1024 * 1024, "fixture too large");
    let fixture: Fixture = serde_json::from_slice(&bytes)?;
    ensure!(
        (2..=16).contains(&fixture.blocks.len()),
        "expected 2 to 16 consecutive headers"
    );
    ensure!(
        fixture.blocks.len() == fixture.expected_roots.len(),
        "missing expected roots"
    );
    let mut blocks = fixture
        .blocks
        .iter()
        .map(|value| decode_light_block_json(&serde_json::to_vec(value)?))
        .collect::<Result<Vec<_>>>()?
        .into_iter();
    let first = blocks.next().context("missing checkpoint block")?;
    let checkpoint = Checkpoint {
        chain_id: fixture.chain_id.clone(),
        height: fixture.checkpoint_height,
        block_hash: fixture.checkpoint_hash,
    };
    let now = Time::from_unix_timestamp(fixture.now_unix_seconds, 0)?;
    let mut verifier = FinalityVerifier::from_checkpoint(
        &checkpoint,
        first,
        TrustPolicy {
            trusting_period: Duration::from_secs(3600),
            clock_drift: Duration::from_secs(5),
        },
        now,
    )?;
    let expected = &fixture.expected_roots[0];
    let root: [u8; 32] = expected.root.as_bytes().try_into()?;
    verifier.verify_state_root(expected.state_height, &root)?;
    for (block, expected) in blocks.zip(&fixture.expected_roots[1..]) {
        let old = verifier.checkpoint();
        let mut tampered = block.clone();
        let mut corrupt_root = tampered.signed_header.header.app_hash.as_bytes().to_vec();
        corrupt_root[0] ^= 1;
        tampered.signed_header.header.app_hash = corrupt_root.try_into()?;
        ensure!(
            verifier.advance(tampered, now).is_err(),
            "accepted tampered engine header"
        );
        ensure!(
            verifier.checkpoint().block_hash == old.block_hash,
            "failed proof changed checkpoint"
        );
        let verified = verifier.advance(block, now)?;
        let root: [u8; 32] = expected.root.as_bytes().try_into()?;
        verifier.verify_state_root(expected.state_height, &root)?;
        ensure!(
            verifier
                .verify_state_root(expected.state_height + 1, &root)
                .is_err(),
            "accepted root at wrong height"
        );
        println!(
            "verified engine header {} -> application state {}",
            verified.proof_header_height, verified.state_height
        );
    }
    ensure!(
        fixture.witness_blocks.len() == fixture.blocks.len(),
        "missing witness engine headers"
    );
    let directory =
        std::env::temp_dir().join(format!("dainet-engine-trust-{}", std::process::id()));
    std::fs::create_dir(&directory)?;
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))?;
    ensure!(
        fixture.state_proofs.len() <= 2
            && fixture
                .state_proofs
                .iter()
                .all(|p| p.height >= fixture.checkpoint_height
                    && p.height < fixture.checkpoint_height + fixture.blocks.len() as u64 - 1),
        "state proof outside checked headers"
    );
    let durable = (|| -> Result<()> {
        let path = directory.join("verified.sqlite");
        let initial = serde_json::to_vec(&fixture.blocks[0])?;
        let policy = TrustPolicy {
            trusting_period: Duration::from_secs(3600),
            clock_drift: Duration::from_secs(5),
        };
        let mut persisted = DurableVerifier::open(&path, &checkpoint, &initial, policy, now)?;
        for i in 1..fixture.blocks.len() {
            persisted.advance_with_witness(
                &serde_json::to_vec(&fixture.blocks[i])?,
                &serde_json::to_vec(&fixture.witness_blocks[i])?,
                now,
            )?;
            let expected = &fixture.expected_roots[i];
            persisted.verify_state_root(
                expected.state_height,
                &expected.root.as_bytes().try_into()?,
                now,
            )?;
            for proof in fixture
                .state_proofs
                .iter()
                .filter(|p| p.height == expected.state_height)
            {
                let genesis: [u8; 32] = hex::decode(
                    fixture
                        .application_genesis_id
                        .as_ref()
                        .context("missing application identity")?,
                )?
                .try_into()
                .map_err(|_| anyhow::anyhow!("genesis length"))?;
                let key = hex::decode(&proof.key)?;
                let bytes = base64::engine::general_purpose::STANDARD.decode(&proof.value)?;
                let root: [u8; 32] = expected.root.as_bytes().try_into()?;
                match proof.kind.as_str() {
                    "account" => {
                        let account = dainet_public_application::proof::verify_account(
                            &bytes,
                            &genesis,
                            proof.height,
                            &root,
                            &key,
                        )?;
                        ensure!(account.available == 100, "unexpected test balance");
                    }
                    "hold" => {
                        let hold = dainet_public_application::proof::verify_hold(
                            &bytes,
                            &genesis,
                            proof.height,
                            &root,
                            &key,
                        )?;
                        ensure!(
                            hold.closed && hold.remaining == 0,
                            "ordered refund not proven"
                        );
                    }
                    _ => anyhow::bail!("unsupported proof object"),
                }
                println!(
                    "REAL_ENGINE_AUTHENTICATED_{}_PROOF_PASS",
                    proof.kind.to_uppercase()
                );
            }
        }
        let head = persisted.checkpoint();
        drop(persisted);
        let reopened = DurableVerifier::open(&path, &checkpoint, &initial, policy, now)?;
        ensure!(
            reopened.checkpoint().block_hash == head.block_hash,
            "lost durable trust on restart"
        );
        let last = fixture
            .expected_roots
            .last()
            .context("missing final root")?;
        reopened.verify_state_root(last.state_height, &last.root.as_bytes().try_into()?, now)?;
        println!("REAL_ENGINE_TWO_SOURCE_DURABLE_CLIENT_RESTART_PASS (controlled processes)");
        Ok(())
    })();
    std::fs::remove_dir_all(&directory)?;
    durable?;
    println!(
        "actual engine fixture verified; public trust and service deployment are separate gates"
    );
    Ok(())
}
