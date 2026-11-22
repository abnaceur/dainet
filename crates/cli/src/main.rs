mod credits;
mod management;
mod models;
mod public_models;
mod registry;
mod trust_recovery;
mod work_archive;
use anyhow::{bail, Context, Result};
use dainet_api::Config;
use std::{env, path::PathBuf};
#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("dainet: {error:#}");
        std::process::exit(1);
    }
}
async fn run() -> Result<()> {
    let mut args: Vec<String> = env::args().skip(1).collect();
    let mut config = PathBuf::from("/etc/dainet/config.toml");
    if args.first().map(String::as_str) == Some("--config") {
        if args.len() < 2 {
            bail!("--config requires a path");
        }
        config = args.remove(1).into();
        args.remove(0);
    }
    if dainet_api::is_root()
        && matches!(
            args.iter()
                .take(2)
                .map(String::as_str)
                .collect::<Vec<_>>()
                .as_slice(),
            ["model", "import" | "propose" | "validate" | "revoke"]
                | ["identity", "show"]
                | [
                    "node",
                    "diagnostics"
                        | "history-export"
                        | "capabilities-export"
                        | "custody-plans-export"
                ]
                | [
                    "public",
                    "fund"
                        | "complete"
                        | "execute"
                        | "dispatch"
                        | "work-archive-export"
                        | "settlement-archive-export"
                ]
        )
    {
        use std::os::unix::fs::MetadataExt;
        let value = Config::load(&config)?;
        let owner = std::fs::symlink_metadata(value.data_dir.join("identity.key"))?.uid();
        if owner != 0 {
            let passwd = std::fs::read_to_string("/etc/passwd")?;
            let user = passwd
                .lines()
                .find(|line| {
                    line.split(':').nth(2).and_then(|s| s.parse::<u32>().ok()) == Some(owner)
                })
                .and_then(|line| line.split(':').next())
                .ok_or_else(|| anyhow::anyhow!("node identity owner has no local account"))?;
            let status = std::process::Command::new("/usr/sbin/runuser")
                .args(["-u", user, "--"])
                .arg(std::env::current_exe()?)
                .arg("--config")
                .arg(&config)
                .args(&args)
                .status()?;
            if !status.success() {
                bail!("node-owner command failed");
            }
            return Ok(());
        }
    }
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["--version" | "-V" | "version"] => println!("dainet {} (experimental M10)", env!("CARGO_PKG_VERSION")),
        [] | ["--help" | "-h"] => println!("Usage: dainet [--config PATH] COMMAND\n  model import|register|fetch|list|inspect|health|pin|unpin|gc  Verified storage\n  init --user       Create private configuration at PATH (never overwrites)\n  peer list|inspect|ban|unban  Private peer controls\n  network status [--json]  Discovery state\n  identity show [--json]  Show public node identity\n  node diagnostics PATH  Create a redacted archive\n  node custody-plans-export NEW_OUTPUT  Export signed finite custody consent history\n  node custody-plans-verify ARCHIVE EXPECTED_KEY_HEX  Verify custody consent archive\n  node pipeline-history-export NEW_OUTPUT  Export signed expired pipeline consent history\n  node pipeline-history-verify ARCHIVE EXPECTED_KEY_HEX  Verify pipeline consent archive\n  node history-export NEW_OUTPUT  Export signed uncharged local activity\n  node history-verify ARCHIVE EXPECTED_KEY_HEX  Verify local activity archive\n  node pause|resume  Control execution\n  resource show|hardware|set  Resource policy\n  credits balance|receipts|reconcile|export|import  Provisional evidence\n  public settlement-archive-export NEW_OUTPUT  Export scheduler history\n  public settlement-archive-verify ARCHIVE EXPECTED_KEY_HEX  Verify local scheduler audit\n  public work-archive-export CHECKPOINT.json NEW_OUTPUT  Export local signed work history\n  public work-archive-verify ARCHIVE EXPECTED_KEY_HEX  Verify against configured original pin\n  public fund UNSIGNED.pb RECEIPT.json  Authorize and submit public funding\n  public execute PAYER INTENT PROMPT.txt MAX_TOKENS RECEIPT.json  Run the governed provider lifecycle\n  public dispatch PAYER INTENT PROMPT.txt MAX_TOKENS ACK.json  Send a finalized funded job directly to its provider\n  public complete RESULT_TX.pb EVIDENCE.pb RECEIPT.json  Submit result and stage automatic evidence publication\n  public send PEER OP ARTIFACT.pb  Deliver an authorized settlement artifact\n  reputation show [NODE]  Evidence dimensions and thresholds\n  job submit ROOT PROMPT [--mode local|community|auto|pipeline|hybrid] [--budget N] [--max-tokens N] [--device cpu|cuda:N]\n  config validate   Validate configuration without starting daemon\n  node status [--json]  Query daemon health\n  node capabilities-export NEW_FILE  Export signed aggregate discovery history\n  node capabilities-verify FILE OWNER_KEY_HEX  Verify discovery history\n  daemon start|stop|status  Show systemd service commands\n  --version\nExperimental M10: private networking and local reference inference are opt-in."),
        ["node", "custody-plans-export", output] => work_archive::replicas(&Config::load(&config)?, "export", "", output)?,
        ["node", "custody-plans-verify", input, key] => work_archive::replicas(&Config::load(&config)?, "verify", input, key)?,
        ["node", "pipeline-history-export", output] => work_archive::pipeline(&Config::load(&config)?, "export", "", output)?,
        ["node", "pipeline-history-verify", input, key] => work_archive::pipeline(&Config::load(&config)?, "verify", input, key)?,
        ["node", "capabilities-export", output] => work_archive::capabilities(&Config::load(&config)?, "capabilities-export", "", output)?,
        ["node", "capabilities-verify", input, key] => work_archive::capabilities(&Config::load(&config)?, "capabilities-verify", input, key)?,
        ["node", "history-export", output] => work_archive::local(&Config::load(&config)?, "history-export", "", output)?,
        ["node", "history-verify", input, key] => work_archive::local(&Config::load(&config)?, "history-verify", input, key)?,
        ["public", "settlement-archive-export", output] => work_archive::run(&Config::load(&config)?, "settlement-archive-export", "", output)?,
        ["public", action @ ("work-archive-export" | "work-archive-verify" | "settlement-archive-verify"), input, output] => work_archive::run(&Config::load(&config)?, action, input, output)?,
        ["public","fund",input,output]=>public_fund(&Config::load(&config)?,std::path::Path::new(input),std::path::Path::new(output)).await?,
        ["public","execute",payer,intent,prompt,tokens,output]=>public_execute(&Config::load(&config)?,payer,intent,std::path::Path::new(prompt),tokens,std::path::Path::new(output)).await?,
        ["public","dispatch",payer,intent,prompt,tokens,output]=>public_dispatch(&Config::load(&config)?,payer,intent,std::path::Path::new(prompt),tokens,std::path::Path::new(output)).await?,
        ["public","complete",result,evidence,output]=>public_complete(&Config::load(&config)?,std::path::Path::new(result),std::path::Path::new(evidence),std::path::Path::new(output)).await?,
        ["public","send",peer,operation,input]=>public_send(&Config::load(&config)?,peer,operation,std::path::Path::new(input)).await?,
        ["management", action]=>management::run(&config, action).await?,
        ["reputation","show"]|["reputation","show","--json"]=>{let config=Config::load(&config)?;let value=dainet_api::request(&config,"reputation:").await?;println!("{}",String::from_utf8(value.store.context("reputation response")?.data)?);},
        ["reputation","show",node]|["reputation","show",node,"--json"]=>{let config=Config::load(&config)?;let value=dainet_api::request(&config,&format!("reputation:{node}")).await?;println!("{}",String::from_utf8(value.store.context("reputation response")?.data)?);},
        ["credits", rest @ ..] if !rest.starts_with(&["receipts"]) => credits::run(&Config::load(&config)?,rest).await?,
        ["model", rest @ ..] => models::run(&Config::load(&config)?, rest).await?,
        ["init", "--user"] => { let value = Config::user()?;
            value.create(&config)?;
            dainet_api::secure_dir(&value.data_dir)?;
            dainet_identity::Identity::load_or_create(&value.data_dir.join("identity.key"))?; println!("Private configuration and node identity created; sharing disabled."); }
        ["identity", "show"] | ["identity", "show", "--json"] => {
            let value = Config::load(&config)?;
            let identity = dainet_identity::Identity::load(&value.data_dir.join("identity.key"))?;
            if args.last().map(String::as_str)==Some("--json") { println!("{}",serde_json::json!({"node_id":identity.node_id(),"peer_id":identity.peer_id()?})); }
            else { println!("{}",identity.node_id()); }
        }
        ["node", action @ ("pause"|"resume")] => { dainet_api::request(&Config::load(&config)?,action).await?; println!("Node {}d.",action); },
        ["resource", "hardware"] => println!("{}",serde_json::to_string_pretty(&dainet_resource_agent::inventory::inspect().await?)?),
        ["resource", "set", field, input] => {
            let mut value=Config::load(&config)?;let expected=dainet_api::management::revision(&value)?;let mut policy=serde_json::to_value(&value.resources)?;
            let fields=policy.as_object_mut().ok_or_else(||anyhow::anyhow!("resource policy encoding"))?;
            if !fields.contains_key(*field) {bail!("unknown resource field");}
            fields.insert((*field).into(),serde_json::from_str(input)?);value.resources=serde_json::from_value(policy)?;value.save_if_current(&config,&expected)?;
            if config==std::path::Path::new("/etc/dainet/config.toml") && dainet_api::is_root() {
                let status=std::process::Command::new("/usr/bin/systemctl").args(["restart","dainet.service"]).status()?;if !status.success() {bail!("policy saved but daemon restart failed");}
                if std::process::Command::new("/usr/bin/systemctl").args(["is-active","--quiet","dainet-runtime.service"]).status()?.success() && !std::process::Command::new("/usr/bin/systemctl").args(["restart","dainet-runtime.service"]).status()?.success() {bail!("policy saved but runtime restart failed");}
                println!("Resource policy saved and active services restarted.");
            }else{println!("Resource policy saved; restart this node to apply it.");}
        },
        ["resource", "show"] => {let value=Config::load(&config)?;println!("{}",serde_json::to_string_pretty(&value.resources)?);},
        ["job","submit",root,prompt,options @ ..]=>infer(&Config::load(&config)?,root,prompt,options).await?,
        ["job","history"] | ["job","history","--json"]=>job_control(&Config::load(&config)?,"job_history").await?,
        ["job",action @ ("status"|"cancel"),id]=>job_control(&Config::load(&config)?,&format!("job_{action}:{id}")).await?,
        ["credits","receipts"] | ["credits","receipts","--json"]=>job_control(&Config::load(&config)?,"credits_receipts").await?,
        ["node", "diagnostics", output] => diagnostics(&Config::load(&config)?, std::path::Path::new(output))?,
        ["peer", "list"] | ["peer", "list", "--json"] | ["network", "status"] | ["network", "status", "--json"] => {
            let reply=dainet_api::status(&Config::load(&config)?).await?;
            let network=reply.network.ok_or_else(||anyhow::anyhow!("networking is disabled in this configuration"))?;
            println!("{}",serde_json::to_string_pretty(&network)?);
        }
        ["peer", action @ ("ban"|"unban"|"inspect"), peer] => {
            let config=Config::load(&config)?;
            if *action=="inspect" {
                let network=dainet_api::status(&config).await?.network.ok_or_else(||anyhow::anyhow!("networking disabled"))?;
                let value=network.peers.iter().find(|p|p.peer_id==*peer).ok_or_else(||anyhow::anyhow!("unknown peer"))?;
                println!("{}",serde_json::to_string_pretty(value)?);
            } else { dainet_api::request(&config,&format!("peer_{action}:{peer}")).await?; println!("Peer policy updated."); }
        }
        ["config", "validate"] => {
            let value = Config::load(&config)?;
            println!(
                "Configuration valid ({}, sharing {}).",
                value.mode,
                if value.sharing { "enabled" } else { "disabled" }
            );
        }
        ["node", "status"] | ["node", "status", "--json"] => {
            let reply = dainet_api::status(&Config::load(&config)?).await?;
            if args.last().map(String::as_str) == Some("--json") { println!("{}", serde_json::to_string(&reply)?); }
            else { println!("Healthy: {}\nVersion: {}\nState: {}\nSharing: {}", reply.healthy, reply.software_version, reply.maturity, reply.sharing); }
        }
        ["daemon", operation @ ("start" | "stop" | "status")] => println!("Run: sudo systemctl {operation} dainet.service"),
        _ => bail!("unsupported command; use --help"),
    }
    Ok(())
}

async fn public_send(
    config: &Config,
    peer: &str,
    operation: &str,
    input: &std::path::Path,
) -> Result<()> {
    use std::{io::Read, os::unix::fs::OpenOptionsExt};

    let operation: u32 = operation.parse().context("invalid settlement operation")?;
    if !(dainet_protocol::settlement::FIRST_OPERATION..=dainet_protocol::settlement::LAST_OPERATION)
        .contains(&operation)
    {
        bail!("settlement operation must be 60 through 66");
    }
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(input)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > 49_152 {
        bail!("settlement artifact must be a bounded regular file");
    }
    let mut data = Vec::with_capacity(metadata.len() as usize);
    file.by_ref().take(49_153).read_to_end(&mut data)?;
    if data.len() > 49_152 {
        bail!("settlement artifact exceeds bound");
    }
    let reply = dainet_api::local_store_request(
        config,
        "public_settlement_send",
        dainet_store::rpc::Request {
            operation,
            data,
            peer: peer.to_owned(),
            ..Default::default()
        },
    )
    .await?;
    if reply.data.len() != 32 {
        bail!("invalid settlement delivery acknowledgment");
    }
    println!("Settlement artifact delivered and durably accepted by the peer.");
    Ok(())
}

async fn public_fund(
    config: &Config,
    input: &std::path::Path,
    output: &std::path::Path,
) -> Result<()> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let metadata = std::fs::symlink_metadata(input)?;
    if !metadata.is_file()
        || metadata.len() == 0
        || metadata.len() > dainet_settlement::reference_funding::MAX_FUNDING_BYTES as u64
    {
        bail!("unsigned funding must be a bounded regular file");
    }
    let data = std::fs::read(input)?;
    let reply = dainet_api::local_store_request(
        config,
        "public_fund",
        dainet_store::rpc::Request {
            data,
            ..Default::default()
        },
    )
    .await?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(output)?;
    file.write_all(&reply.data)?;
    file.sync_all()?;
    println!("Public funding authorized and submitted; mempool acknowledgement written (not inclusion or finality).");
    Ok(())
}

fn read_public_input(path: &std::path::Path, maximum: usize, label: &str) -> Result<Vec<u8>> {
    use std::{io::Read, os::unix::fs::OpenOptionsExt};
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > maximum as u64 {
        bail!("{label} must be a bounded regular file");
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.by_ref()
        .take(u64::try_from(maximum)?.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() > maximum {
        bail!("{label} exceeds its bound");
    }
    Ok(bytes)
}

async fn public_complete(
    config: &Config,
    result: &std::path::Path,
    evidence: &std::path::Path,
    output: &std::path::Path,
) -> Result<()> {
    use prost::Message;
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let completion = dainet_protocol::settlement::ProviderCompletion {
        result_transaction: read_public_input(result, 4096, "signed result transaction")?,
        evidence_artifact: read_public_input(evidence, 49_152, "provider evidence artifact")?,
    };
    let data = completion.encode_to_vec();
    if data.len() > 60_000 {
        bail!("provider completion exceeds control bound");
    }
    let reply = dainet_api::local_store_request(
        config,
        "public_provider_complete",
        dainet_store::rpc::Request {
            data,
            ..Default::default()
        },
    )
    .await?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(output)?;
    file.write_all(&reply.data)?;
    file.sync_all()?;
    println!(
        "Provider result submitted; exact evidence is staged for automatic publication after finality."
    );
    Ok(())
}

async fn public_execute(
    config: &Config,
    payer: &str,
    intent: &str,
    prompt: &std::path::Path,
    tokens: &str,
    output: &std::path::Path,
) -> Result<()> {
    public_execution_request(
        config,
        "public_provider_execute",
        payer,
        intent,
        prompt,
        tokens,
        output,
    )
    .await
}

async fn public_dispatch(
    config: &Config,
    payer: &str,
    intent: &str,
    prompt: &std::path::Path,
    tokens: &str,
    output: &std::path::Path,
) -> Result<()> {
    public_execution_request(
        config,
        "public_provider_dispatch",
        payer,
        intent,
        prompt,
        tokens,
        output,
    )
    .await
}

async fn public_execution_request(
    config: &Config,
    command: &str,
    payer: &str,
    intent: &str,
    prompt: &std::path::Path,
    tokens: &str,
    output: &std::path::Path,
) -> Result<()> {
    use prost::Message;
    use std::{io::Write, os::unix::fs::OpenOptionsExt, time::Duration};
    let payer = hex::decode(payer).context("invalid payer")?;
    let intent = hex::decode(intent).context("invalid intent")?;
    let maximum_output_tokens: u32 = tokens.parse().context("invalid output limit")?;
    let prompt = String::from_utf8(read_public_input(prompt, 4096, "provider prompt")?)?;
    if payer.len() != 32
        || intent.len() != 32
        || !(1..=32).contains(&maximum_output_tokens)
        || prompt.is_empty()
    {
        bail!("invalid governed provider request");
    }
    let data = dainet_protocol::settlement::ProviderExecution {
        payer,
        intent,
        prompt,
        maximum_output_tokens,
    }
    .encode_to_vec();
    let reply = dainet_api::local_store_request_timeout(
        config,
        command,
        dainet_store::rpc::Request {
            data,
            ..Default::default()
        },
        Duration::from_secs(900),
    )
    .await?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(output)?;
    file.write_all(&reply.data)?;
    file.sync_all()?;
    if command == "public_provider_dispatch" {
        println!("Funded peer dispatch acknowledged; execution and payment still require verified finality.");
    } else {
        println!("Governed provider result submitted; evidence publication will follow finality.");
    }
    Ok(())
}

fn diagnostics(config: &Config, output: &std::path::Path) -> Result<()> {
    use std::{
        fs,
        os::unix::fs::{OpenOptionsExt, PermissionsExt},
        process::{Command, Stdio},
    };
    let identity = dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?;
    let summary = dainet_accounting::Journal::summary(&config.data_dir.join("node.sqlite3"))?;
    let archive = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(output)?;
    let temporary = config
        .data_dir
        .join(format!(".diagnostics-{}", std::process::id()));
    fs::create_dir(&temporary)?;
    fs::set_permissions(&temporary, fs::Permissions::from_mode(0o700))?;
    let result = (|| -> Result<()> {
        let events: Vec<_> = summary
            .recent_event_types
            .iter()
            .filter(|s| {
                matches!(
                    s.as_str(),
                    "daemon_start" | "daemon_stop" | "envelope_accepted"
                )
            })
            .collect();
        let report = serde_json::json!({"software_version":env!("CARGO_PKG_VERSION"),"maturity":"experimental M10", "identity_present":!identity.node_id().is_empty(), "config":{"schema_version":config.schema_version,"mode":config.mode,"sharing":config.sharing},"database":{"schema_version":summary.schema_version,"event_count":summary.event_count,"recent_event_types":events}});
        fs::write(
            temporary.join("diagnostics.json"),
            serde_json::to_vec_pretty(&report)?,
        )?;
        let status = Command::new("tar")
            .args(["-czf", "-", "-C"])
            .arg(&temporary)
            .arg("diagnostics.json")
            .stdout(Stdio::from(archive))
            .status()?;
        if !status.success() {
            bail!("diagnostics archive failed");
        }
        Ok(())
    })();
    fs::remove_file(temporary.join("diagnostics.json"))?;
    fs::remove_dir(temporary)?;
    result?;
    println!("Redacted diagnostics created. Review before sharing; private keys and network identifiers are excluded.");
    Ok(())
}

async fn job_control(config: &Config, command: &str) -> Result<()> {
    let reply = dainet_api::request(config, command).await?;
    let data = reply
        .store
        .ok_or_else(|| anyhow::anyhow!("missing job reply"))?
        .data;
    println!("{}", String::from_utf8(data)?);
    Ok(())
}
async fn infer(config: &Config, root: &str, prompt: &str, options: &[&str]) -> Result<()> {
    use prost::Message;
    use std::io::Write;
    let mut runtime = dainet_protocol::runtime::Request {
        version: 1,
        job_id: dainet_scheduler::id(),
        model_root: root.into(),
        prompt: prompt.into(),
        max_tokens: 16,
        device: String::new(),
        mode: "local".into(),
        max_budget: 32,
        ..Default::default()
    };
    if options.len() % 2 != 0 {
        bail!("job options require values");
    }
    let mut seen = std::collections::BTreeSet::new();
    for pair in options.chunks(2) {
        if !seen.insert(pair[0]) {
            bail!("duplicate job option");
        }
        match pair[0] {
            "--max-tokens" => runtime.max_tokens = pair[1].parse()?,
            "--device" => runtime.device = pair[1].into(),
            "--mode" => runtime.mode = pair[1].into(),
            "--budget" => runtime.max_budget = pair[1].parse()?,
            "--providers" => runtime.providers = pair[1].split(',').map(String::from).collect(),
            _ => bail!("unsupported job option"),
        }
    }
    eprintln!(
        "Job {}; mode {}; maximum provisional units {}.",
        runtime.job_id,
        runtime.mode,
        if runtime.mode == "local" {
            0
        } else {
            runtime.max_budget
        }
    );
    let mut stream = tokio::net::UnixStream::connect(&config.socket_path).await?;
    dainet_api::write_message(
        &mut stream,
        &dainet_api::ControlRequest {
            version: dainet_api::CONTROL_VERSION,
            command: "infer".into(),
            runtime: Some(runtime),
            store: None,
        },
    )
    .await?;
    loop {
        let event: dainet_protocol::runtime::Event = dainet_api::read_message_timeout(
            &mut stream,
            std::time::Duration::from_secs(config.resources.max_seconds as u64 + 5),
        )
        .await?;
        match event.kind {
            1 => {
                print!("{}", event.text);
                std::io::stdout().flush()?;
            }
            2 => {
                if !event.receipt.is_empty() {
                    let settlement =
                        dainet_scheduler::Settlement::decode(event.receipt.as_slice())?;
                    let receipt = dainet_scheduler::settlement(&settlement)?;
                    eprintln!("Signed work receipt: {} provisional units.", receipt.price);
                }
                println!();
                break;
            }
            _ => bail!("inference failed: {}", event.error),
        }
    }
    Ok(())
}
