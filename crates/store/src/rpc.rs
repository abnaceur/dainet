use crate::Store;
use anyhow::{bail, Result};
use prost::Message;
use serde::Serialize;
#[derive(Clone, PartialEq, Message)]
pub struct Request {
    #[prost(uint32, tag = "1")]
    pub operation: u32,
    #[prost(string, tag = "2")]
    pub id: String,
    #[prost(uint64, tag = "3")]
    pub offset: u64,
    #[prost(bytes = "vec", tag = "4")]
    pub data: Vec<u8>,
    #[prost(string, tag = "5")]
    pub peer: String,
    #[prost(string, tag = "6")]
    pub path: String,
}
#[derive(Clone, PartialEq, Message, Serialize)]
pub struct Response {
    #[prost(bytes = "vec", tag = "1")]
    pub data: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub total: u64,
    #[prost(string, repeated, tag = "3")]
    pub ids: Vec<String>,
    #[prost(string, tag = "4")]
    pub error: String,
    #[prost(uint64, tag = "5")]
    pub next_offset: u64,
}
pub fn execute(store: &mut Store, r: &Request, local: bool) -> Result<Response> {
    let mut reply = Response::default();
    if !local && (r.operation > 3 || !r.data.is_empty() || !r.path.is_empty() || !r.peer.is_empty())
    {
        bail!("read_only_protocol");
    }
    match r.operation {
        1 => {
            let bytes = store.manifest(&r.id)?;
            reply.total = bytes.len() as u64;
            if r.offset >= reply.total {
                bail!("invalid_offset");
            }
            reply.data = bytes[r.offset as usize..]
                .iter()
                .take(crate::RANGE)
                .copied()
                .collect();
        }
        2 => {
            reply.data = store.range(&r.id, r.offset)?;
        }
        3 => {
            let model = crate::manifest::verify(&store.manifest(&r.id)?)?;
            let chunks = model.chunks();
            reply.total = chunks.len() as u64;
            if r.offset > reply.total {
                bail!("invalid_inventory_offset");
            }
            let mut scanned = 0u64;
            reply.next_offset = r.offset;
            for chunk in chunks.iter().skip(r.offset as usize).take(256) {
                if scanned.saturating_add(chunk.size) > crate::manifest::MAX_CHUNK {
                    break;
                }
                scanned += chunk.size;
                reply.next_offset += 1;
                if store.valid_chunk(&chunk.hash)? {
                    reply.ids.push(chunk.hash.clone());
                }
            }
        }
        10 if local => {
            let f = Store::file(std::path::Path::new(&r.path))?;
            use std::io::Read;
            let mut bytes = Vec::new();
            f.take(crate::manifest::MAX_MANIFEST as u64 + 129)
                .read_to_end(&mut bytes)?;
            reply.ids.push(store.add_manifest(&bytes)?);
        }
        11 if local => {
            reply.total = store.append(&r.id, r.offset, &r.data)?;
        }
        12 if local => {
            reply.total = store.offset(&r.id)?;
        }
        13 if local => {
            store.pin(&r.id, true)?;
        }
        14 if local => {
            store.pin(&r.id, false)?;
        }
        15 if local => {
            reply.ids = store.list()?;
            reply.total = store.usage()?;
        }
        16 if local => {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs();
            reply.ids = store.gc(now)?;
        }
        17 if local => {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs();
            store.lease(&r.id, &r.path, r.offset, now)?;
        }
        18 if local => {
            let path = std::path::Path::new(&r.path);
            if !r.data.is_empty()
                || !r.peer.is_empty()
                || !path.is_absolute()
                || r.path.len() > 4096
            {
                bail!("invalid local chunk import");
            }
            reply.total = store.import_local_chunk(&r.id, path, r.offset)?;
        }
        _ => bail!("unsupported_store_operation"),
    }
    Ok(reply)
}
