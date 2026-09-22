use async_trait::async_trait;
use futures::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use libp2p::{request_response, StreamProtocol};
use prost::Message;
use std::io;

const MAX_QUERY: usize = 16 * 1024;
pub const MAX_BUNDLE: usize = 1_048_576;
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
        && query.height > 1
        && query.watches.len() <= 64
        && query
            .watches
            .iter()
            .all(|watch| watch.payer.len() == 32 && watch.intent.len() == 32)
}
