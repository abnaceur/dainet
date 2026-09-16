//! Convert a quorum-backed adjudication certificate into the exact governed
//! application transaction consumed by rules-v3 settlement.
use anyhow::{ensure, Context, Result};
use dainet_public_application::Transaction as ApplicationTransaction;
use dainet_settlement::reference_funding::{operation, DecisionCertificate, Operation};
use prost::Message;
use std::{env, fs, io::Write, os::unix::fs::OpenOptionsExt};

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    ensure!(
        args.len() == 3,
        "usage: dainet-reference-adjudication-transaction <certificate.pb> <output.pb>"
    );
    let bytes = fs::read(&args[1])?;
    ensure!(
        !bytes.is_empty() && bytes.len() <= 16_384,
        "certificate size"
    );
    let certificate = DecisionCertificate::decode(bytes.as_slice())
        .context("invalid adjudication certificate encoding")?;
    ensure!(
        certificate.encode_to_vec() == bytes,
        "noncanonical adjudication certificate"
    );
    let decision = certificate
        .decision
        .as_ref()
        .context("missing adjudication decision")?;
    ensure!(
        decision.version == 1
            && decision.phase == 2
            && !decision.challenge.is_empty()
            && !certificate.votes.is_empty(),
        "certificate is not an adjudication decision"
    );
    let transaction = ApplicationTransaction {
        kind: 2,
        payload: Operation {
            action: Some(operation::Action::Adjudicate(certificate)),
        }
        .encode_to_vec(),
    };
    let output = transaction.encode_to_vec();
    ensure!(
        output.len() <= dainet_public_application::MAX_TRANSACTION_BYTES,
        "adjudication transaction exceeds application bound"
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
