//! Convert a quorum-backed decision certificate into the exact governed
//! application transaction consumed by rules-v3 settlement.
//!
//! This is a transaction builder only. It does not submit to consensus, prove
//! ordering/finality, or bypass the state machine's signature/quorum checks.
use anyhow::{ensure, Context, Result};
use dainet_public_application::Transaction as ApplicationTransaction;
use dainet_settlement::reference_funding::{operation, DecisionCertificate, Operation};
use prost::Message;
use std::{env, fs, io::Write, os::unix::fs::OpenOptionsExt};

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    ensure!(
        args.len() == 3,
        "usage: dainet-reference-review-transaction <certificate.pb> <output.pb>"
    );
    let bytes = fs::read(&args[1])?;
    ensure!(
        !bytes.is_empty() && bytes.len() <= 16_384,
        "certificate size"
    );
    let certificate = DecisionCertificate::decode(bytes.as_slice())
        .context("invalid decision certificate encoding")?;
    ensure!(
        certificate.encode_to_vec() == bytes,
        "noncanonical decision certificate"
    );
    let decision = certificate.decision.as_ref().context("missing decision")?;
    ensure!(
        decision.version == 1 && !certificate.votes.is_empty(),
        "invalid decision certificate"
    );
    if decision.accepted {
        ensure!(
            decision.expected_result == decision.provider_result && decision.provider_units > 0,
            "invalid accepted decision"
        );
    } else {
        ensure!(
            decision.expected_result.len() == 32
                && decision.expected_result != decision.provider_result
                && decision.provider_units == 0,
            "invalid rejected decision"
        );
    }
    let action = match decision.phase {
        1 => {
            ensure!(
                decision.challenge.is_empty(),
                "review cannot bind challenge"
            );
            operation::Action::Review(certificate)
        }
        2 => {
            ensure!(
                decision.challenge.len() == 32,
                "adjudication requires challenge commitment"
            );
            operation::Action::Adjudicate(certificate)
        }
        _ => anyhow::bail!("unsupported decision phase"),
    };
    let transaction = ApplicationTransaction {
        kind: 2,
        payload: Operation {
            action: Some(action),
        }
        .encode_to_vec(),
    };
    let output = transaction.encode_to_vec();
    ensure!(
        output.len() <= dainet_public_application::MAX_TRANSACTION_BYTES,
        "decision transaction exceeds application bound"
    );
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&args[2])?;
    file.write_all(&output)?;
    file.sync_all()?;
    Ok(())
}
