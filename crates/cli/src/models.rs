use anyhow::{bail, Context, Result};
use dainet_api::Config;
use dainet_store::{
    manifest,
    rpc::{Request, Response},
};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};
// The service has PrivateTmp/ProtectHome: owner-selected paths need not be
// visible in its mount namespace. Stage only one bounded chunk in shared state.
struct StagedChunk(std::path::PathBuf);
impl Drop for StagedChunk {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn stage_chunk(
    config: &Config,
    input: &mut fs::File,
    start: u64,
    size: u64,
) -> Result<StagedChunk> {
    if size == 0
        || size > manifest::MAX_CHUNK
        || start.checked_add(size).context("source offset overflow")? > input.metadata()?.len()
    {
        bail!("invalid staged chunk bounds");
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let path = config
        .data_dir
        .join(format!(".chunk-import-{}-{nonce}", std::process::id()));
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    let staged = StagedChunk(path);
    input.seek(SeekFrom::Start(start))?;
    let copied = std::io::copy(&mut input.take(size), &mut output)?;
    if copied != size {
        bail!("source truncated while staging chunk");
    }
    // This is disposable transport staging. The store fsyncs its own verified
    // copy before acknowledgment; staging does not require durable publication.
    Ok(staged)
}
pub(super) async fn call(
    config: &Config,
    operation: u32,
    id: &str,
    offset: u64,
    data: Vec<u8>,
    peer: &str,
) -> Result<Response> {
    let request = Request {
        operation,
        id: id.into(),
        offset,
        data,
        peer: peer.into(),
        ..Default::default()
    };
    for attempt in 0..20 {
        let result = dainet_api::store_request(config, request.clone()).await;
        if !peer.is_empty()
            && attempt < 19
            && result
                .as_ref()
                .err()
                .is_some_and(|e| e.to_string().contains("rate_limited"))
        {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        } else {
            return result;
        }
    }
    unreachable!()
}
pub(super) async fn register(config: &Config, bytes: &[u8]) -> Result<String> {
    let model = manifest::verify(bytes)?;
    let path = config
        .data_dir
        .join(format!(".manifest-import-{}", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    let result = dainet_api::store_request(
        config,
        Request {
            operation: 10,
            path: path.to_string_lossy().into(),
            ..Default::default()
        },
    )
    .await;
    fs::remove_file(path)?;
    result?;
    model.id()
}
pub async fn run(config: &Config, args: &[&str]) -> Result<()> {
    match args {
        [action @ ("propose"|"validate"|"revoke"|"admission"),root] => crate::registry::run(config,action,root,"").await?,
        ["sync",root,peers] => crate::registry::run(config,"sync",root,peers).await?,
        ["import",spec,directory]=> {
            let mut bytes=Vec::new(); fs::File::open(spec)?.take(manifest::MAX_MANIFEST as u64+1).read_to_end(&mut bytes)?;
            if bytes.len()>manifest::MAX_MANIFEST {bail!("import specification too large");}
            let identity=dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?;
            let signed=dainet_store::prepare(serde_json::from_slice(&bytes)?,Path::new(directory),&identity)?;
            let model=manifest::verify(&signed)?; let root=register(config,&signed).await?;
            call(config,13,&root,0,vec![],"").await?;
            for artifact in &model.artifacts {
                let mut source=fs::OpenOptions::new().read(true)
                    .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
                    .open(Path::new(directory).join(&artifact.path))?;
                if !source.metadata()?.is_file() {bail!("artifact must be a regular file");}
                let mut start=0;
                for chunk in &artifact.chunks {
                    let staged=stage_chunk(config,&mut source,start,chunk.size)?;
                    let reply=dainet_api::store_request(config,Request{operation:18,id:chunk.hash.clone(),offset:0,path:staged.0.to_str().context("local artifact path must be UTF-8")?.into(),..Default::default()}).await?;
                    if reply.total!=chunk.size {bail!("local chunk import incomplete");}
                    start+=chunk.size;
                }
            }
            println!("{}",serde_json::json!({"root":root,"pinned":true,"admitted":false}));
        },
        ["register", signed_manifest] => {
            let mut bytes = Vec::new();
            let input = fs::OpenOptions::new()
                .read(true)
                .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
                .open(signed_manifest)?;
            if !input.metadata()?.is_file() {
                bail!("signed manifest must be a regular file");
            }
            input
                .take(manifest::MAX_MANIFEST as u64 + 129)
                .read_to_end(&mut bytes)?;
            if bytes.len() > manifest::MAX_MANIFEST + 128 {
                bail!("signed manifest too large");
            }
            let root = register(config, &bytes).await?;
            call(config, 13, &root, 0, vec![], "").await?;
            println!(
                "{}",
                serde_json::json!({"root":root,"pinned":true,"admitted":false})
            );
        },
        ["list"] | ["list","--json"]=> {println!("{}",serde_json::to_string(&call(config,15,"",0,vec![],"").await?)?);},
        [action @ ("pin"|"unpin"),root]=> {call(config,if *action=="pin" {13}else{14},root,0,vec![],"").await?; println!("Pin policy updated.");},
        ["gc"]=> {println!("{}",serde_json::to_string(&call(config,16,"",0,vec![],"").await?)?);},
        ["inspect",root]=> {let bytes=manifest_bytes(config,root,&[""]).await?; println!("{}",serde_json::to_string_pretty(&manifest::verify(&bytes)?)?);},
        ["health",root,"--network"]=> {let r=dainet_api::request(config,"replication_health").await?;let all:serde_json::Value=serde_json::from_slice(&r.store.context("replication response")?.data)?;println!("{}",all.get(root).context("root has not been checked; enable replication and wait for the first cycle")?);},
        ["health",root,peer]=> {health(config,root,peer).await?;},
        ["health",root]=> {health(config,root,"").await?;},
        ["fetch",root,providers] | ["fetch",root,providers,"--stage",_]=> {
            let stage=if args.len()==5 {args[4].parse::<u32>()?}else{0};
            if stage>2 {bail!("stage must be 1 or 2");}
            manifest::validate_hash(root)?;
            let peers:Vec<_>=providers.split(',').collect(); if peers.is_empty() || peers.len()>8 || peers.iter().any(|s|s.is_empty()) {bail!("supply 1–8 comma-separated peer IDs");}
            let bytes=manifest_bytes(config,root,&peers).await?;
            let model=manifest::verify(&bytes)?; if model.id()?!=*root {bail!("remote manifest ID mismatch");}
            register(config,&bytes).await?; call(config,13,root,0,vec![],"").await?;
            let mut contributions=std::collections::BTreeMap::<String,u64>::new();
            let chunks=if stage==0 {model.chunks()}else{manifest::execution_artifacts(&model,stage)?.iter().flat_map(|a|a.chunks.clone()).collect()};
            for (index,chunk) in chunks.iter().enumerate() {
                let mut offset=call(config,12,&chunk.hash,0,vec![],"").await?.total;
                let mut preferred=index%peers.len();
                while offset<chunk.size {
                    let mut received=false;
                    for attempt in 0..peers.len() {
                        let peer_index=(preferred+attempt)%peers.len();
                        let peer=peers[peer_index];
                        match call(config,2,&chunk.hash,offset,vec![],peer).await {
                            Ok(reply) if !reply.data.is_empty()=> {
                                let size=reply.data.len() as u64;
                                match call(config,11,&chunk.hash,offset,reply.data,"").await {
                                    Ok(done)=>{offset=done.total; *contributions.entry(peer.into()).or_default()+=size;preferred=peer_index;received=true;break;},
                                    Err(_)=>{offset=call(config,12,&chunk.hash,0,vec![],"").await?.total;}
                                }
                            },
                            _=>{},
                        }
                    }
                    if !received {bail!("all providers failed; verified chunks and partial offset retained; repeat fetch to resume");}
                }
            }
            if stage==0 {dainet_store::verify_artifacts(&config.cache_dir,&model)?;}else{dainet_store::verify_execution(&config.cache_dir,&model,stage)?;}
            println!("{}",serde_json::json!({"root":root,"pinned":true,"admitted":false,"bytes_by_peer":contributions}));
        },
        _=>bail!("model commands: propose ROOT | validate ROOT | revoke ROOT | admission ROOT | sync ROOT PEERS | import SPEC.json DIRECTORY | register SIGNED_MANIFEST.pb | list [--json] | inspect ROOT | health ROOT | pin ROOT | unpin ROOT | fetch ROOT PEER_ID[,PEER_ID] | gc"),
    }
    Ok(())
}
pub(super) async fn manifest_bytes(config: &Config, root: &str, peers: &[&str]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    loop {
        let mut response = None;
        for peer in peers {
            if let Ok(reply) = call(config, 1, root, bytes.len() as u64, vec![], peer).await {
                response = Some(reply);
                break;
            }
        }
        let reply = response.context("no manifest provider responded")?;
        if reply.total > manifest::MAX_MANIFEST as u64 + 128
            || reply.data.is_empty()
            || bytes.len() as u64 + reply.data.len() as u64 > reply.total
        {
            bail!("invalid manifest transfer");
        }
        bytes.extend(reply.data);
        if bytes.len() as u64 == reply.total {
            return Ok(bytes);
        }
    }
}

async fn health(config: &Config, root: &str, peer: &str) -> Result<()> {
    let mut offset = 0;
    let mut count = 0;
    let total = loop {
        let reply = call(config, 3, root, offset, vec![], peer).await?;
        if reply.total > manifest::MAX_CHUNKS as u64
            || reply.next_offset <= offset
            || reply.next_offset > reply.total
        {
            bail!("invalid inventory page");
        }
        count += reply.ids.len();
        offset = reply.next_offset;
        if offset == reply.total {
            break reply.total;
        }
    };
    println!(
        "{}",
        serde_json::json!({"verified_chunks":count,"total_chunks":total,"signed_inventory":!peer.is_empty(),"provider_claim":!peer.is_empty(),"admitted":false})
    );
    Ok(())
}
