use async_trait::async_trait;
use futures::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use libp2p::{request_response, StreamProtocol};
use prost::Message;
use std::io;

const MAX_TRANSACTION: usize = 65_536;
const MAX_REQUEST: usize = MAX_TRANSACTION + 16;
const MAX_REPLY: usize = 256;

#[derive(Clone, PartialEq, Message)]
pub struct Request {
    #[prost(bytes = "vec", tag = "1")]
    pub transaction: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Reply {
    #[prost(string, tag = "1")]
    pub transaction_hash: String,
    #[prost(string, tag = "2")]
    pub error: String,
}

#[derive(Clone, Default)]
pub struct Codec;

async fn read<T: AsyncRead + Unpin + Send, M: Message + Default>(
    io: &mut T,
    maximum: usize,
) -> io::Result<M> {
    let mut header = [0_u8; 4];
    io.read_exact(&mut header).await?;
    let size = u32::from_be_bytes(header) as usize;
    if size == 0 || size > maximum {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "submission frame size",
        ));
    }
    let mut bytes = vec![0; size];
    io.read_exact(&mut bytes).await?;
    let message = M::decode(bytes.as_slice())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "submission encoding"))?;
    if message.encode_to_vec() != bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "noncanonical submission",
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
            "submission frame size",
        ));
    }
    io.write_all(&(bytes.len() as u32).to_be_bytes()).await?;
    io.write_all(&bytes).await?;
    io.close().await
}

#[async_trait]
impl request_response::Codec for Codec {
    type Protocol = StreamProtocol;
    type Request = Request;
    type Response = Reply;

    async fn read_request<T: AsyncRead + Unpin + Send>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
    ) -> io::Result<Request> {
        read(io, MAX_REQUEST).await
    }

    async fn read_response<T: AsyncRead + Unpin + Send>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
    ) -> io::Result<Reply> {
        read(io, MAX_REPLY).await
    }

    async fn write_request<T: AsyncWrite + Unpin + Send>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
        value: Request,
    ) -> io::Result<()> {
        write(io, value, MAX_REQUEST).await
    }

    async fn write_response<T: AsyncWrite + Unpin + Send>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
        value: Reply,
    ) -> io::Result<()> {
        write(io, value, MAX_REPLY).await
    }
}

pub fn validate_request(request: &Request) -> bool {
    !request.transaction.is_empty() && request.transaction.len() <= MAX_TRANSACTION
}
