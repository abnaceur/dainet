use async_trait::async_trait;
use futures::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use libp2p::{request_response, StreamProtocol};
use prost::Message;
use std::io;

const MAX_QUERY: usize = 16 * 1024;
pub const MAX_BUNDLE: usize = 1_048_576;
pub const MAX_HEADERS: u32 = 32;
const MAX_REPLY_FRAME: usize = MAX_BUNDLE + 1024;

#[derive(Clone, PartialEq, Message)]
pub struct Watch {
    #[prost(bytes = "vec", tag = "1")]
    pub payer: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub intent: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Query {
    #[prost(bytes = "vec", tag = "1")]
    pub account: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub height: u64,
    #[prost(bytes = "vec", tag = "3")]
    pub policy: Vec<u8>,
    #[prost(message, repeated, tag = "4")]
    pub watches: Vec<Watch>,
    #[prost(uint32, tag = "5")]
    pub maximum_headers: u32,
    /// Bounded historical header transport for explicitly approved recovery.
    /// No state proof, checkpoint approval or execution authority is implied.
    #[prost(bool, tag = "6")]
    pub headers_only: bool,
    /// Explicit rules-8 discovery. Empty retains legacy query encoding.
    #[prost(bytes = "vec", tag = "7")]
    pub catalog_genesis: Vec<u8>,
    /// Bounded current-slot page; empty requests only the complete index.
    #[prost(bytes = "vec", repeated, tag = "8")]
    pub catalog_policies: Vec<Vec<u8>>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Reply {
    #[prost(bytes = "vec", tag = "1")]
    pub bundle: Vec<u8>,
    #[prost(string, tag = "2")]
    pub error: String,
}

#[derive(Clone, Default)]
pub struct Codec;

async fn read<T: AsyncRead + Unpin + Send, M: Message + Default>(
    io: &mut T,
    maximum: usize,
) -> io::Result<M> {
    let mut header = [0u8; 4];
    io.read_exact(&mut header).await?;
    let size = u32::from_be_bytes(header) as usize;
    if size == 0 || size > maximum {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "finality frame size",
        ));
    }
    let mut bytes = vec![0; size];
    io.read_exact(&mut bytes).await?;
    let message = M::decode(bytes.as_slice())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "finality encoding"))?;
    if message.encode_to_vec() != bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "noncanonical finality message",
        ));
    }
    Ok(message)
}

async fn write<T: AsyncWrite + Unpin + Send, M: Message>(
    io: &mut T,
    message: M,
    maximum: usize,
) -> io::Result<()> {
    let bytes = message.encode_to_vec();
    if bytes.is_empty() || bytes.len() > maximum {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "finality frame size",
        ));
    }
    io.write_all(&(bytes.len() as u32).to_be_bytes()).await?;
    io.write_all(&bytes).await?;
    io.close().await
}

#[async_trait]
impl request_response::Codec for Codec {
    type Protocol = StreamProtocol;
    type Request = Query;
    type Response = Reply;

    async fn read_request<T: AsyncRead + Unpin + Send>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
    ) -> io::Result<Query> {
        read(io, MAX_QUERY).await
    }

    async fn read_response<T: AsyncRead + Unpin + Send>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
    ) -> io::Result<Reply> {
        read(io, MAX_REPLY_FRAME).await
    }

    async fn write_request<T: AsyncWrite + Unpin + Send>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
        value: Query,
    ) -> io::Result<()> {
        write(io, value, MAX_QUERY).await
    }

    async fn write_response<T: AsyncWrite + Unpin + Send>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
        value: Reply,
    ) -> io::Result<()> {
        write(io, value, MAX_REPLY_FRAME).await
    }
}

pub fn validate_query(query: &Query) -> bool {
    query.account.len() == 32
        && query.policy.len() == 32
        && (query.catalog_genesis.is_empty()
            || (!query.headers_only
                && query.catalog_genesis.len() == 32
                && query.catalog_genesis.iter().any(|b| *b != 0)))
        && query.catalog_policies.len() <= 8
        && (query.catalog_policies.is_empty() || !query.catalog_genesis.is_empty())
        && query
            .catalog_policies
            .iter()
            .all(|p| p.len() == 32 && p.iter().any(|b| *b != 0))
        && query.catalog_policies.windows(2).all(|p| p[0] < p[1])
        && (if query.headers_only {
            query.height > 0 && query.maximum_headers <= 4 && query.watches.is_empty()
        } else {
            query.height > 1
        })
        && (1..=MAX_HEADERS).contains(&query.maximum_headers)
        && query.watches.len() <= 64
        && query
            .watches
            .iter()
            .all(|watch| watch.payer.len() == 32 && watch.intent.len() == 32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_requests_are_explicit_bounded_and_separate_from_recovery() {
        let mut query = Query {
            account: vec![1; 32],
            policy: vec![2; 32],
            height: 3,
            maximum_headers: 1,
            headers_only: false,
            watches: vec![],
            catalog_genesis: vec![],
            catalog_policies: vec![],
        };
        assert!(validate_query(&query));
        let legacy = query.encode_to_vec();
        query.catalog_genesis = vec![3; 32];
        assert!(validate_query(&query));
        assert_ne!(query.encode_to_vec(), legacy);
        query.catalog_policies = vec![vec![4; 32], vec![5; 32]];
        assert!(validate_query(&query));
        query.catalog_policies.reverse();
        assert!(!validate_query(&query));
        query.catalog_policies = vec![vec![4; 32]; 2];
        assert!(!validate_query(&query));
        query.catalog_policies = (1..=9).map(|n| vec![n; 32]).collect();
        assert!(!validate_query(&query));
        query.catalog_policies = vec![vec![0; 32]];
        assert!(!validate_query(&query));
        query.catalog_policies = vec![vec![4; 31]];
        assert!(!validate_query(&query));
        query.catalog_policies = vec![vec![4; 32]];
        query.catalog_genesis.clear();
        assert!(!validate_query(&query));
        query.catalog_genesis = vec![3; 32];
        query.catalog_policies.clear();
        query.headers_only = true;
        assert!(!validate_query(&query));
        query.headers_only = false;
        query.catalog_genesis = vec![0; 32];
        assert!(!validate_query(&query));
        query.catalog_genesis = vec![3; 33];
        assert!(!validate_query(&query));
        query.catalog_genesis.clear();
        assert_eq!(query.encode_to_vec(), legacy);
    }
    #[test]
    fn recovery_headers_allow_genesis_history_but_reject_state_queries_and_large_batches() {
        let mut query = Query {
            account: vec![1; 32],
            policy: vec![2; 32],
            height: 1,
            maximum_headers: 4,
            headers_only: true,
            catalog_genesis: vec![],
            catalog_policies: vec![],
            watches: vec![],
        };
        assert!(validate_query(&query));
        query.headers_only = false;
        assert!(!validate_query(&query));
        query.headers_only = true;
        query.maximum_headers = 5;
        assert!(!validate_query(&query));
        query.maximum_headers = 4;
        query.watches.push(Watch {
            payer: vec![1; 32],
            intent: vec![2; 32],
        });
        assert!(!validate_query(&query));
        query.watches.clear();
        query.height = 0;
        assert!(!validate_query(&query));
    }
}
