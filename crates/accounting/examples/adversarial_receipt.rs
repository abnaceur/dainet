//! Test-only colluding-peer fixture. Never installed in the application package.
use anyhow::{bail, Context, Result};
use dainet_accounting::credits::{node, Object};
use dainet_identity::Identity;
use dainet_scheduler::{self as work, Ack, Journal, Settlement};
use prost::Message;
use std::{fs, io::Write, os::unix::fs::OpenOptionsExt, path::Path};
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    if a.len() != 7 {
        bail!("MODE KEY JOURNAL INPUT OUTPUT REQUESTER_NODE");
    }
    let identity = Identity::load(Path::new(&a[2]))?;
    let mut journal = Journal::open(Path::new(&a[3]))?;
    if fs::metadata(&a[4])?.len() > 4096 * 49154 {
        bail!("fixture bound");
    }
    let input = fs::read_to_string(&a[4])?;
    let object = match a[1].as_str() {
        "alter" => {
            let mut selected = None;
            for line in input.lines() {
                let object: Object = work::decode(&hex::decode(line)?)?;
                if let Some(value) = object.work {
                    let mut r = work::settlement(&value)?;
                    if r.provider == identity.public_key() && node(&r.requester) == a[6] {
                        r.output[0] ^= 1;
                        selected = Some(Object {
                            custody: None,
                            work: Some(Settlement {
                                receipt: journal.sign(&identity, 6, work::now()? + 86400, &r)?,
                                ack: vec![],
                            }),
                            grant: None,
                        });
                        break;
                    }
                }
            }
            selected.context("no matching completed work")?
        }
        "ack" => {
            let mut object: Object = work::decode(&hex::decode(input.trim())?)?;
            let value = object.work.as_mut().context("work required")?;
            let r = work::receipt(&value.receipt)?;
            if r.requester != identity.public_key() {
                bail!("requester key mismatch");
            }
            value.ack = journal.sign(
                &identity,
                7,
                work::now()? + 86400,
                &Ack {
                    job: r.job,
                    receipt: work::hash(&value.receipt),
                },
            )?;
            object
        }
        _ => bail!("fixture mode"),
    };
    let mut out = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&a[5])?;
    writeln!(out, "{}", hex::encode(object.encode_to_vec()))?;
    out.sync_all()?;
    Ok(())
}
