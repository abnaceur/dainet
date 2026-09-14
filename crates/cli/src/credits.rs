use crate::models::call as base_call;
use anyhow::{bail, Result};
use dainet_accounting::credits::Page;
use dainet_api::Config;
// These operations are reads or content-addressed idempotent inserts.
async fn call(
    config: &Config,
    operation: u32,
    id: &str,
    offset: u64,
    data: Vec<u8>,
    peer: &str,
) -> Result<dainet_store::rpc::Response> {
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        for attempt in 0..6 {
            let result = base_call(config, operation, id, offset, data.clone(), peer).await;
            if !peer.is_empty()
                && attempt < 5
                && result
                    .as_ref()
                    .err()
                    .is_some_and(|e| e.to_string().contains("peer_transfer_failed"))
            {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            } else {
                return result;
            }
        }
        unreachable!()
    })
    .await
    .map_err(|_| anyhow::anyhow!("credit exchange deadline; peer remains unavailable"))?
}
async fn copy(config: &Config, source: &str, target: &str) -> Result<()> {
    let mut offset = 0;
    for _ in 0..2048 {
        let reply = call(config, 41, "", offset, vec![], source).await?;
        let page: Page = dainet_scheduler::decode(&reply.data)?;
        if page.version != 1
            || page.objects.len() > 2
            || reply.total > 4096
            || reply.next_offset != offset + page.objects.len() as u64
            || reply.next_offset > reply.total
        {
            bail!("credit page bounds");
        }
        for object in page.objects {
            call(config, 42, "", 0, object, target).await?;
        }
        if reply.next_offset == reply.total {
            return Ok(());
        }
        if reply.next_offset == offset {
            bail!("credit pagination stalled");
        }
        offset = reply.next_offset;
    }
    bail!("credit page limit")
}
pub async fn run(config: &Config, args: &[&str]) -> Result<()> {
    match args {
        ["balance"] | ["balance", "--json"] => println!(
            "{}",
            String::from_utf8(call(config, 40, "", 0, vec![], "").await?.data)?
        ),
        ["balance", account, "--json"] => println!(
            "{}",
            String::from_utf8(call(config, 40, account, 0, vec![], "").await?.data)?
        ),
        ["reconcile", peers] => {
            let peers: Vec<_> = peers.split(',').collect();
            if peers.is_empty() || peers.len() > 8 {
                bail!("one to eight peers");
            }
            let mut converged = false;
            for _ in 0..3 {
                for peer in &peers {
                    copy(config, peer, "").await?;
                    copy(config, "", peer).await?;
                }
                let local: serde_json::Value =
                    serde_json::from_slice(&call(config, 40, "", 0, vec![], "").await?.data)?;
                converged = true;
                for peer in &peers {
                    let remote: serde_json::Value =
                        serde_json::from_slice(&call(config, 40, "", 0, vec![], peer).await?.data)?;
                    if remote["digest"] != local["digest"] {
                        converged = false;
                    }
                }
                if converged {
                    break;
                }
            }
            let balance: serde_json::Value =
                serde_json::from_slice(&call(config, 40, "", 0, vec![], "").await?.data)?;
            println!(
                "{}",
                serde_json::json!({"converged":converged,"balance":balance})
            );
        }
        ["export", path] => {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)?;
            let mut offset = 0;
            for _ in 0..2048 {
                let r = call(config, 41, "", offset, vec![], "").await?;
                let page: Page = dainet_scheduler::decode(&r.data)?;
                if page.version != 1 {
                    bail!("credit page version");
                }
                for bytes in page.objects {
                    writeln!(file, "{}", hex::encode(bytes))?;
                }
                if r.next_offset == r.total {
                    file.sync_all()?;
                    return Ok(());
                }
                if r.next_offset <= offset {
                    bail!("page stalled");
                }
                offset = r.next_offset;
            }
            bail!("export limit");
        }
        ["import", path] => {
            use std::io::{BufRead, BufReader, Read};
            let file = std::fs::File::open(path)?;
            if file.metadata()?.len() > 4096 * 49154 {
                bail!("credit import file bound");
            }
            let mut reader = BufReader::new(file.take(4096 * 49154));
            let mut line = String::new();
            let mut count = 0;
            loop {
                line.clear();
                let read = reader.by_ref().take(49154).read_line(&mut line)?;
                if read == 0 {
                    break;
                }
                if line.len() > 49153 || count >= 4096 || !line.ends_with('\n') {
                    bail!("credit import bounds");
                }
                let bytes = hex::decode(line.trim_end())?;
                call(config, 42, "", 0, bytes, "").await?;
                count += 1;
            }
            println!("{}", serde_json::json!({"verified_objects":count}));
        }
        _ => bail!("credits balance [--json] | reconcile PEERS | export NEW_FILE | import FILE"),
    }
    Ok(())
}
