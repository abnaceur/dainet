mod credits;
mod finality;
mod funded_registry;
mod gateway;
mod limited_listener;
mod management;
mod market;
mod market_client;
mod pipeline;
mod public_custody;
mod public_dispatch;
mod public_pipeline;
mod public_quotes;
mod public_replicas;
mod public_requester;
mod public_transfer;
mod public_validation;
mod replication;
mod runtime_broker;
mod runtime_client;
mod runtime_hardware;
mod runtime_registry;
mod runtime_registry_client;
mod settlement_worker;
mod trust_recovery;
use anyhow::{bail, Context, Result};
use dainet_api::{Config, ControlRequest, ControlResponse};
use prost::Message;
use std::{
    env, fs,
    os::unix::fs::{FileTypeExt, OpenOptionsExt},
    path::PathBuf,
    sync::Arc,
    time::Instant,
};
use tokio::io::AsyncReadExt;
use tokio::{net::UnixListener, sync::Semaphore};

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("dainetd: {error:#}");
        std::process::exit(1);
    }
}
async fn run() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args == ["--runtime-broker"] {
        return runtime_broker::run().await;
    }
    if args == ["--version"] || args == ["-V"] {
        println!("dainetd {} (experimental M10)", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args == ["--help"] || args == ["-h"] {
        println!(
            "Usage: dainetd [--config PATH]\nUnprivileged private-mode daemon; sharing disabled."
        );
        return Ok(());
    }
    let path = match args.as_slice() {
        [] => PathBuf::from("/etc/dainet/config.toml"),
        [flag, path] if flag == "--config" => path.into(),
        _ => bail!("invalid arguments; use --help"),
    };
    if dainet_api::is_root() {
        bail!("daemon must run as an unprivileged user");
    }
    let config = Config::load(&path)?;
    for dir in [
        &config.data_dir,
        &config.cache_dir,
        config.socket_path.parent().context("socket parent")?,
    ] {
        dainet_api::secure_dir(dir)?;
    }
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(config.data_dir.join("daemon.lock"))?;
    dainet_api::lock_exclusive(&lock)?;
    let identity =
        dainet_identity::Identity::load_or_create(&config.data_dir.join("identity.key"))?;
    let journal = dainet_accounting::Journal::open(&config.data_dir.join("node.sqlite3"))?;
    journal.audit(now()?, "daemon_start", &identity.public_key())?;
    if let Ok(meta) = fs::symlink_metadata(&config.socket_path) {
        if !meta.file_type().is_socket() {
            bail!("refusing to replace a non-socket control path");
        }
        fs::remove_file(&config.socket_path)?;
    }
    let store = Arc::new(std::sync::Mutex::new(dainet_store::Store::open(
        &config.cache_dir,
        config.storage_quota,
    )?));
    let registry = config
        .registry
        .clone()
        .map(|policy| {
            dainet_registry::Registry::open(&config.data_dir.join("registry.sqlite3"), policy).map(
                |mut r| {
                    if config
                        .network_profile
                        .as_ref()
                        .is_some_and(|p| p.reference_rules().is_ok_and(|rules| rules >= 5))
                    {
                        let authority_config = config.clone();
                        r.set_authority_reader(move || {
                            finality::current_registry(&authority_config)
                        });
                        if config
                            .network_profile
                            .as_ref()
                            .is_some_and(|p| p.reference_rules().is_ok_and(|r| r == 8))
                        {
                            let model_config = config.clone();
                            r.set_model_authority_reader(move |root| {
                                finality::current_registry_for_model(&model_config, root)
                            });
                        }
                    }
                    Arc::new(std::sync::Mutex::new(r))
                },
            )
        })
        .transpose()?;
    let (execution_tx, execution_rx) = tokio::sync::mpsc::channel(16);
    let (finality_tx, finality_rx) = tokio::sync::mpsc::channel(8);
    let (submission_tx, submission_rx) = tokio::sync::mpsc::channel(8);
    let (network, mut network_task) = if let Some(settings) = config.network.clone() {
        let network_identity =
            dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?;
        let local_peer = dainet_p2p::node_peer(&network_identity.node_id())?.to_string();
        let relays = config
            .network_profile
            .as_ref()
            .map(|p| p.relays.clone())
            .unwrap_or_default();
        let serve_relay = relays
            .iter()
            .any(|value| value.ends_with(&format!("/p2p/{local_peer}")));
        let (handle, task) = dainet_p2p::start(
            settings,
            dainet_p2p::StartOptions {
                epoch_capabilities: config
                    .network_profile
                    .as_ref()
                    .is_some_and(|p| p.schema_version >= 7),
                relays,
                serve_relay,
                ingress: config.resources.ingress_bytes_per_second,
                egress: config.resources.egress_bytes_per_second,
            },
            network_identity,
            &config.data_dir.join("node.sqlite3"),
            dainet_p2p::LocalServices {
                store: store.clone(),
                registry: registry.clone(),
                execution: execution_tx,
                finality: finality_tx,
                submission: submission_tx,
            },
        )?;
        (Some(handle), Some(task))
    } else {
        (None, None)
    };
    let engine = runtime_client::Engine::new(
        config.clone(),
        registry.clone(),
        store.clone(),
        dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?,
        network.clone(),
    )?;
    let recovery_task = trust_recovery::start(engine.clone());
    let finality_task = finality::start(
        engine.config.clone(),
        engine.network.clone(),
        engine.identity.public_key(),
    );
    let runtime_registry_task = runtime_registry_client::start(
        engine.config.clone(),
        engine.network.clone(),
        engine.identity.public_key(),
    );
    let finality_service_task = finality::start_peer_service(
        engine.config.clone(),
        engine.identity.node_id(),
        finality_rx,
    );
    let submission_service_task = finality::start_submission_service(
        engine.config.clone(),
        engine.identity.node_id(),
        submission_rx,
    );
    let market_task = market::start(engine.clone(), execution_rx);
    let settlement_task = settlement_worker::start(engine.clone());
    let dispatch_task = public_dispatch::start(engine.clone());
    let requester_task = public_requester::start(engine.clone());
    let replica_task = public_replicas::start(engine.clone());
    let pipeline_task = public_pipeline::start(engine.clone());
    let repair_task = replication::start(engine.clone());
    let mut gateway_task = gateway::start(engine.clone()).await?;
    let listener = UnixListener::bind(&config.socket_path)?;
    dainet_api::restrict_socket(&config.socket_path)?;
    let start = Instant::now();
    let capacity = Arc::new(Semaphore::new(16));
    let mut tasks = tokio::task::JoinSet::new();
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let mut interrupt = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
    println!(
        "{}",
        serde_json::json!({"event":"daemon_ready","maturity":"experimental","sharing":config.sharing})
    );
    loop {
        tokio::select! {
            _ = terminate.recv() => break,
            _ = interrupt.recv() => break,
            result = async { if let Some(task)=&mut network_task { task.await } else { std::future::pending().await } } => {
                result??; bail!("peer service stopped unexpectedly");
            },
            result=async {if let Some(task)=&mut gateway_task {task.await}else{std::future::pending().await}}=>{result??;bail!("gateway stopped unexpectedly");},
            Some(_) = tasks.join_next(), if !tasks.is_empty() => {},
            connection = listener.accept() => {
                let (mut stream, _) = connection?;
                let permit = match capacity.clone().try_acquire_owned() { Ok(p) => p, Err(_) => continue };
                let cred = stream.peer_cred()?;
                if cred.uid() != 0 && cred.uid() != dainet_api::uid() { continue; }
                let network=network.clone();
                let engine=engine.clone();
                let store=store.clone();let registry=registry.clone();
                tasks.spawn(async move {
                    let _permit = permit;
                    let Ok(request) = dainet_api::read_message::<ControlRequest>(&mut stream).await else { return; };
                    if request.command=="infer" && request.version==dainet_api::CONTROL_VERSION {
                        if let Some(runtime)=request.runtime {
                            match engine.submit(runtime).await {
                                Ok(mut events)=>{loop {let event=tokio::select!{_=stream.read_u8()=>break,value=events.recv()=>{let Some(event)=value else{break;};event}};let end=event.kind==2 || event.kind==3;if dainet_api::write_message(&mut stream,&event).await.is_err() || end {break;}}},
                                Err(error)=>{let _=dainet_api::write_message(&mut stream,&dainet_protocol::runtime::Event {version:1,kind:3,error:error.to_string(),..Default::default()}).await;}
                            }
                        }
                        return;
                    }
                    let mut error=String::new();
                    let mut store_reply=None;
                    if request.version!=dainet_api::CONTROL_VERSION { error="unsupported_version".into(); }
                    else if request.command=="pause" || request.command=="resume" {engine.paused.send_replace(request.command=="pause");}
                    else if request.command=="management_snapshot" {match management::snapshot(&engine,start.elapsed().as_secs()){Ok(data)=>store_reply=Some(dainet_store::rpc::Response{data,..Default::default()}),Err(e)=>error=e.to_string()}}
                    else if request.command=="management_credits" {match management::credits(&engine){Ok(data)=>store_reply=Some(dainet_store::rpc::Response{data,..Default::default()}),Err(e)=>error=e.to_string()}}
                    else if request.command=="management_public_model_catalog" {match management::public_model_catalog(&engine){Ok(data)=>store_reply=Some(dainet_store::rpc::Response{data,..Default::default()}),Err(e)=>error=e.to_string()}}
                    else if request.command=="management_web_ui_url" {match management::web_ui_url(&engine){Ok(data)=>store_reply=Some(dainet_store::rpc::Response{data,..Default::default()}),Err(e)=>error=e.to_string()}}
                    else if request.command.starts_with("public_recovery_") {
                        let data=request.store.map(|r|r.data).unwrap_or_default();
                        match trust_recovery::operation(&engine,&request.command,&data).await {
                            Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),
                            Err(e)=>error=e.to_string(),
                        }
                    }
                    else if request.command.starts_with("public_replica_") {
                        let data=request.store.map(|r|r.data).unwrap_or_default();
                        match public_replicas::operation(&engine,&request.command,&data).await {
                            Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),
                            Err(e)=>error=e.to_string(),
                        }
                    }
                    else if request.command=="public_transfer_quote" {
                        if let Some(operation)=request.store {
                            match public_transfer::prepare(&engine,&operation.data).await {
                                Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),
                                Err(e)=>error=e.to_string(),
                            }
                        } else {error="missing_transfer_quote_request".into();}
                    }
                    else if request.command=="public_custody_quote" {
                        if let Some(operation)=request.store {
                            match public_custody::prepare(&engine,&operation.data).await {
                                Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),
                                Err(e)=>error=e.to_string(),
                            }
                        } else {error="missing_custody_quote_request".into();}
                    }
                    else if let Some(action)=request.command.strip_prefix("public_pipeline_") {
                        if let Some(operation)=request.store {
                            match public_pipeline::manage(&engine,action,&operation.data).await {
                                Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),
                                Err(e)=>error=e.to_string(),
                            }
                        } else {error="missing_pipeline_request".into();}
                    }
                    else if request.command=="public_validation_quote" {
                        if let Some(operation)=request.store {
                            match public_validation::prepare(&engine,&operation.data).await {
                                Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),
                                Err(e)=>error=e.to_string(),
                            }
                        } else {error="missing_validation_quote_request".into();}
                    }
                    else if request.command=="public_quote" {
                        if let Some(operation)=request.store {
                            match public_quotes::prepare(&engine,&operation.data).await {
                                Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),
                                Err(e)=>error=e.to_string(),
                            }
                        } else {error="missing_quote_request".into();}
                    }
                    else if request.command=="public_transfer_submit" {
                        if let Some(operation)=request.store {
                            match public_transfer::submit(&engine,&operation.data).await {
                                Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),
                                Err(e)=>error=e.to_string(),
                            }
                        } else {error="missing_transfer_approval".into();}
                    }
                    else if request.command=="public_custody_submit" {
                        if let Some(operation)=request.store {
                            match public_custody::submit(&engine,&operation.data).await {
                                Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),
                                Err(e)=>error=e.to_string(),
                            }
                        } else {error="missing_custody_approval".into();}
                    }
                    else if request.command=="public_validation_submit" {
                        if let Some(operation)=request.store {
                            match public_validation::submit(&engine,&operation.data).await {
                                Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),
                                Err(e)=>error=e.to_string(),
                            }
                        } else {error="missing_validation_approval".into();}
                    }
                    else if request.command=="public_quote_submit" {
                        if let Some(operation)=request.store {
                            match public_quotes::submit(&engine,&operation.data).await {
                                Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),
                                Err(e)=>error=e.to_string(),
                            }
                        } else {error="missing_quote_approval".into();}
                    }
                    else if request.command=="public_cancel" {
                        if let Some(operation)=request.store {
                            match <[u8;32]>::try_from(operation.data.as_slice()) {
                                Ok(intent)=>match public_requester::cancel(&engine,&intent) {
                                    Ok(receipt)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&receipt).unwrap_or_default(),..Default::default()}),
                                    Err(e)=>error=e.to_string(),
                                },
                                Err(_)=>error="invalid_cancellation_intent".into(),
                            }
                        } else {error="missing_cancellation_intent".into();}
                    }
                    else if request.command=="public_request_status" || request.command=="public_requests" {
                        let result=if request.command=="public_requests" {public_requester::list(&engine)}
                            else {request.store.as_ref().ok_or_else(||anyhow::anyhow!("missing intent")).and_then(|r|public_requester::status(&engine,&r.data))};
                        match result {Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),Err(e)=>error=e.to_string()}
                    }
                    else if request.command=="public_fund" {
                        if let Some(operation)=request.store {
                            let decoded=dainet_settlement::reference_funding::Funding::decode(operation.data.as_slice());
                            match decoded {
                                Ok(funding) if operation.data.len()<=dainet_settlement::reference_funding::MAX_FUNDING_BYTES && funding.encode_to_vec()==operation.data => {
                                    let intent=funding.intent.clone();
                                    match finality::authorize(&engine.config,engine.network.as_ref(),&engine.identity,funding).await {
                                        Ok(signed)=>{
                                            let operation=dainet_settlement::reference_funding::Operation{action:Some(dainet_settlement::reference_funding::operation::Action::Fund(signed))};
                                            match finality::submit_operation(&engine.config,engine.network.as_ref(),&intent,operation).await {
                                                Ok(receipt)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&receipt).unwrap_or_default(),..Default::default()}),
                                                Err(e)=>error=e.to_string(),
                                            }
                                        }
                                        Err(e)=>error=e.to_string()
                                    }
                                },
                                _=>error="invalid_noncanonical_funding".into(),
                            }
                        } else { error="missing_funding".into(); }
                    }
                    else if request.command=="public_funding_preview" {
                        if let Some(operation)=request.store {
                            let decoded=dainet_settlement::reference_funding::Funding::decode(operation.data.as_slice());
                            match decoded {
                                Ok(funding) if operation.data.len()<=dainet_settlement::reference_funding::MAX_FUNDING_BYTES && funding.encode_to_vec()==operation.data => {
                                    match finality::preview_funding(&engine.config,&engine.identity,funding) {
                                        Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),
                                        Err(e)=>error=e.to_string(),
                                    }
                                },
                                _=>error="invalid_noncanonical_funding".into(),
                            }
                        } else { error="missing_funding".into(); }
                    }
                    else if request.command=="public_settlement_send" {
                        if let Some(operation)=request.store {
                            match settlement_worker::send_artifact(&engine,operation.operation,&operation.peer,&operation.data).await {
                                Ok(reply)=>store_reply=Some(reply),
                                Err(e)=>error=e.to_string(),
                            }
                        } else { error="missing_settlement_artifact".into(); }
                    }
                    else if request.command=="public_provider_complete" {
                        if let Some(operation)=request.store {
                            match settlement_worker::complete_provider(&engine,&operation.data).await {
                                Ok(receipt)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&receipt).unwrap_or_default(),..Default::default()}),
                                Err(e)=>error=e.to_string(),
                            }
                        } else { error="missing_provider_completion".into(); }
                    }
                    else if request.command=="public_provider_execute" {
                        if let Some(operation)=request.store {
                            match settlement_worker::execute_provider(&engine,&operation.data).await {
                                Ok(receipt)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&receipt).unwrap_or_default(),..Default::default()}),
                                Err(e)=>error=e.to_string(),
                            }
                        } else { error="missing_provider_execution".into(); }
                    }
                    else if request.command=="public_provider_dispatch" {
                        if let Some(operation)=request.store {
                            match public_dispatch::send(&engine,&operation.data).await {
                                Ok(reply)=>store_reply=Some(reply),
                                Err(e)=>error=e.to_string(),
                            }
                        } else { error="missing_provider_dispatch".into(); }
                    }
                    else if request.command=="replication_health" {match engine.replication_health(){Ok(data)=>store_reply=Some(dainet_store::rpc::Response{data,..Default::default()}),Err(e)=>error=e.to_string()}}
                    else if request.command.starts_with("reputation:") {let node=request.command.trim_start_matches("reputation:");let node=if node.is_empty(){engine.identity.node_id()}else{node.into()};match engine.reputation_report(&node){Ok(value)=>store_reply=Some(dainet_store::rpc::Response{data:serde_json::to_vec(&value).unwrap_or_default(),..Default::default()}),Err(e)=>error=e.to_string()}}
                    else if request.command.starts_with("job_") || request.command=="credits_receipts" {match job_control(&engine,&request.command) {Ok(data)=>store_reply=Some(dainet_store::rpc::Response{data,..Default::default()}),Err(e)=>error=e.to_string()}}
                    else if request.command=="store" {
                        if let Some(operation)=request.store {
                            if !operation.peer.is_empty() {
                                if let Some(handle)=&network { match handle.transfer(operation).await { Ok(reply)=>store_reply=Some(reply),Err(e)=>error=e.to_string() } }
                                else {error="network_disabled".into();}
                            }
                            else if (40..=42).contains(&operation.operation) {match engine.credit_rpc(&operation){Ok(reply)=>store_reply=Some(reply),Err(e)=>error=e.to_string()}}
                            else if operation.operation==21 && engine.check_registry_role(&operation.data).is_err(){error="registry_role_or_evidence_invalid".into();}
                            else {
                                match tokio::task::spawn_blocking(move || { let mut store=store.lock().map_err(|_|anyhow::anyhow!("store unavailable"))?; if matches!(operation.operation,4|21|22|23) {let r=registry.as_ref().ok_or_else(||anyhow::anyhow!("registry disabled"))?;let mut r=r.lock().map_err(|_|anyhow::anyhow!("registry lock"))?;if operation.operation==4 && operation.path.is_empty() {r.page_for_policy(&operation.id,operation.offset,&operation.data)}else if operation.operation==23 && operation.data.is_empty() && operation.path.is_empty() && operation.offset==0 {Ok(dainet_store::rpc::Response{data:serde_json::to_vec(&if operation.id.is_empty(){r.current_policy()?}else{r.current_policy_for(&operation.id)?})?,..Default::default()})}else if matches!(operation.operation,21|22){let model=dainet_store::manifest::verify(&store.manifest(&operation.id)?)?;if operation.operation==21 {r.ingest(&model,&operation.data,now()?)?;}Ok(dainet_store::rpc::Response{data:serde_json::to_vec(&r.status(&model,now()?)?)?,..Default::default()})}else{bail!("invalid registry request")}}else{dainet_store::rpc::execute(&mut store,&operation,true)} }).await {
                                    Ok(Ok(reply))=>store_reply=Some(reply),
                                    Ok(Err(e))=>error=e.to_string(),
                                    Err(_)=>error="store worker failed".into(),
                                }
                            }
                        } else { error="missing_store_request".into(); }
                    }
                    else if request.command!="status" {
                        let action=request.command.split_once(':');
                        if let (Some(handle),Some((action,peer)))=(&network,action) {
                            if action=="peer_ban" || action=="peer_unban" {
                                if let Err(e)=handle.ban(peer.into(),action=="peer_ban").await { error=e.to_string(); }
                            } else { error="unsupported_command".into(); }
                        } else { error="unsupported_command_or_network_disabled".into(); }
                    }
                    let reply=ControlResponse {version:dainet_api::CONTROL_VERSION,healthy:error.is_empty(),software_version:env!("CARGO_PKG_VERSION").into(),maturity:"experimental M10; local runtime experimental".into(),sharing:engine.config.sharing,uptime_seconds:start.elapsed().as_secs(),error,network:network.map(|h|h.snapshot()),store:store_reply};
                    let _ = dainet_api::write_message(&mut stream, &reply).await;
                });
            }
        }
    }
    repair_task.abort();
    if let Some(task) = finality_task {
        task.abort();
    }
    if let Some(task) = recovery_task {
        task.abort();
    }
    if let Some(task) = runtime_registry_task {
        task.abort();
    }
    finality_service_task.abort();
    submission_service_task.abort();
    if let Some(task) = settlement_task {
        task.abort();
    }
    market_task.abort();
    if let Some(task) = dispatch_task {
        task.abort();
    }
    if let Some(task) = pipeline_task {
        task.abort();
    }
    if let Some(task) = replica_task {
        task.abort();
    }
    if let Some(task) = requester_task {
        task.abort();
    }
    if let Some(task) = gateway_task {
        task.abort();
    }
    engine.paused.send_replace(true);
    tasks.shutdown().await;
    if let Some(network) = network {
        network.stop().await;
    }
    if let Some(task) = network_task {
        tokio::time::timeout(std::time::Duration::from_secs(3), task).await???;
    }
    journal.audit(now()?, "daemon_stop", &identity.public_key())?;
    drop(listener);
    fs::remove_file(&config.socket_path)?;
    println!("{{\"event\":\"daemon_stopped\"}}");
    Ok(())
}

fn now() -> Result<u64> {
    Ok(std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs())
}

fn job_control(engine: &runtime_client::Engine, command: &str) -> Result<Vec<u8>> {
    if let Some(id) = command.strip_prefix("job_cancel:") {
        engine.cancel(id)?;
    }
    let jobs = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job journal lock"))?;
    if command == "job_history" {
        return Ok(serde_json::to_vec(&jobs.list()?)?);
    }
    if command == "credits_receipts" {
        let mut records = vec![];
        for value in jobs.receipts()?.into_iter().take(32) {
            let r = dainet_scheduler::receipt(&value.receipt)?;
            records.push(serde_json::json!({"job":r.job,"work":r.work,"pricing_version":r.pricing_version,"network_policy":r.policy,"model":r.model,"provider":hex::encode(r.provider),"requester":hex::encode(r.requester),"provisional_units":r.price,"acknowledged":!value.ack.is_empty(),"receipt_id":hex::encode(dainet_scheduler::hash(&value.receipt))}));
        }
        drop(jobs);
        if let Some(ledger) = &engine.ledger {
            let ledger = ledger.lock().map_err(|_| anyhow::anyhow!("ledger lock"))?;
            for offset in (0..4096).step_by(2) {
                let (page, total) = ledger.page(offset)?;
                for bytes in page.objects {
                    use prost::Message;
                    let object = dainet_accounting::credits::Object::decode(bytes.as_slice())?;
                    if let Some(c) = object.custody {
                        let evidence = dainet_accounting::custody::verify(
                            &c,
                            engine.config.registry.as_ref().context("registry")?,
                        )?;
                        let answer: dainet_accounting::custody::Answer = dainet_scheduler::decode(
                            &dainet_scheduler::archived(&c.answer, 11)?.body().payload,
                        )?;
                        records.push(serde_json::json!({"receipt_id":evidence.id,"work":"storage-proof","provider":evidence.recipient,"provisional_units":evidence.units,"verified_bytes":answer.sample.len(),"acknowledged":true}));
                    }
                }
                if offset + 2 >= total || records.len() >= 64 {
                    break;
                }
            }
        }
        return Ok(serde_json::to_vec(&records)?);
    }
    if let Some((_, id)) = command.split_once(':') {
        if command.starts_with("job_status:") || command.starts_with("job_cancel:") {
            return Ok(serde_json::to_vec(&jobs.get(id)?)?);
        }
    }
    bail!("unsupported job command")
}
