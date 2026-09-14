use async_trait::async_trait;
pub use dainet_store::rpc::{Request, Response};
use futures::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use libp2p::{request_response, StreamProtocol};
use prost::Message;
use std::io;
#[derive(Clone, Default)]
pub struct Codec;
async fn read<T: AsyncRead + Unpin + Send, M: Message + Default>(io: &mut T) -> io::Result<M> {
    let mut header = [0u8; 4];
    io.read_exact(&mut header).await?;
    let size = u32::from_be_bytes(header) as usize;
    if size == 0 || size > 65536 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "transfer frame size",
        ));
    }
    let mut bytes = vec![0; size];
    io.read_exact(&mut bytes).await?;
    let message = M::decode(bytes.as_slice())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "transfer encoding"))?;
    if message.encode_to_vec() != bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "noncanonical transfer",
        ));
    }
    Ok(message)
}
async fn write<T: AsyncWrite + Unpin + Send, M: Message>(io: &mut T, message: M) -> io::Result<()> {
    let bytes = message.encode_to_vec();
    if bytes.is_empty() || bytes.len() > 65536 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "transfer frame size",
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
    type Response = Response;
    async fn read_request<T: AsyncRead + Unpin + Send>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
    ) -> io::Result<Request> {
        read(io).await
    }
    async fn read_response<T: AsyncRead + Unpin + Send>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
    ) -> io::Result<Response> {
        read(io).await
    }
    async fn write_request<T: AsyncWrite + Unpin + Send>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
        value: Request,
    ) -> io::Result<()> {
        write(io, value).await
    }
    async fn write_response<T: AsyncWrite + Unpin + Send>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
        value: Response,
    ) -> io::Result<()> {
        write(io, value).await
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct Inventory {
    #[prost(string, tag = "1")]
    pub root: String,
    #[prost(uint64, tag = "2")]
    pub offset: u64,
    #[prost(uint64, tag = "3")]
    pub total: u64,
    #[prost(string, repeated, tag = "4")]
    pub ids: Vec<String>,
    #[prost(uint64, tag = "5")]
    pub next_offset: u64,
}
