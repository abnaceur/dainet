//! Shared token buckets over authenticated multiplexed bytes (transport overhead excluded).
use futures::{AsyncRead, AsyncWrite};
use libp2p::core::muxing::{StreamMuxer, StreamMuxerBox, StreamMuxerEvent, SubstreamBox};
use std::{
    future::Future,
    io,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
    time::{Duration, Instant},
};
struct Budget {
    rate: u64,
    tokens: u64,
    fraction: u128,
    last: Instant,
}
impl Budget {
    fn new(rate: u64) -> Self {
        Self {
            rate,
            tokens: rate,
            fraction: 0,
            last: Instant::now(),
        }
    }
    fn refill(&mut self, nanos: u128) {
        let credit = nanos.min(1_000_000_000) * u128::from(self.rate) + self.fraction;
        self.tokens = self
            .rate
            .min(self.tokens.saturating_add((credit / 1_000_000_000) as u64));
        self.fraction = credit % 1_000_000_000;
    }
    fn available(&mut self) -> usize {
        let now = Instant::now();
        self.refill(now.duration_since(self.last).as_nanos());
        self.last = now;
        self.tokens.min(16384) as usize
    }
}
#[derive(Clone)]
pub struct Limits {
    input: Arc<Mutex<Budget>>,
    output: Arc<Mutex<Budget>>,
}
impl Limits {
    pub fn new(input: u64, output: u64) -> Self {
        Self {
            input: Arc::new(Mutex::new(Budget::new(input))),
            output: Arc::new(Mutex::new(Budget::new(output))),
        }
    }
}
pub struct Mux {
    inner: StreamMuxerBox,
    limits: Limits,
}
impl Mux {
    pub fn new(inner: StreamMuxerBox, limits: Limits) -> Self {
        Self { inner, limits }
    }
}
pub struct Stream {
    inner: SubstreamBox,
    limits: Limits,
    read_wait: Option<Pin<Box<tokio::time::Sleep>>>,
    write_wait: Option<Pin<Box<tokio::time::Sleep>>>,
}
fn pending(timer: &mut Option<Pin<Box<tokio::time::Sleep>>>, cx: &mut Context<'_>) {
    if timer
        .as_mut()
        .is_some_and(|sleep| sleep.as_mut().poll(cx).is_ready())
    {
        *timer = None;
    }
    if timer.is_none() {
        let mut sleep = Box::pin(tokio::time::sleep(Duration::from_millis(10)));
        let _ = sleep.as_mut().poll(cx);
        *timer = Some(sleep);
    }
}
impl AsyncRead for Stream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        if buffer.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let mut budget = match this.limits.input.lock() {
            Ok(b) => b,
            Err(_) => return Poll::Ready(Err(io::Error::other("bandwidth state unavailable"))),
        };
        let allowed = budget.available().min(buffer.len());
        if allowed == 0 {
            drop(budget);
            pending(&mut this.read_wait, cx);
            return Poll::Pending;
        }
        let result = Pin::new(&mut this.inner).poll_read(cx, &mut buffer[..allowed]);
        if let Poll::Ready(Ok(n)) = &result {
            budget.tokens -= *n as u64;
        }
        result
    }
}
impl AsyncWrite for Stream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        if buffer.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let mut budget = match this.limits.output.lock() {
            Ok(b) => b,
            Err(_) => return Poll::Ready(Err(io::Error::other("bandwidth state unavailable"))),
        };
        let allowed = budget.available().min(buffer.len());
        if allowed == 0 {
            drop(budget);
            pending(&mut this.write_wait, cx);
            return Poll::Pending;
        }
        let result = Pin::new(&mut this.inner).poll_write(cx, &buffer[..allowed]);
        if let Poll::Ready(Ok(n)) = &result {
            budget.tokens -= *n as u64;
        }
        result
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_flush(cx)
    }
    fn poll_close(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_close(cx)
    }
}
impl StreamMuxer for Mux {
    type Substream = Stream;
    type Error = io::Error;
    fn poll_inbound(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<Stream>> {
        let this = self.get_mut();
        Pin::new(&mut this.inner)
            .poll_inbound(cx)
            .map_ok(|inner| Stream {
                inner,
                limits: this.limits.clone(),
                read_wait: None,
                write_wait: None,
            })
    }
    fn poll_outbound(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<Stream>> {
        let this = self.get_mut();
        Pin::new(&mut this.inner)
            .poll_outbound(cx)
            .map_ok(|inner| Stream {
                inner,
                limits: this.limits.clone(),
                read_wait: None,
                write_wait: None,
            })
    }
    fn poll_close(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_close(cx)
    }
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<StreamMuxerEvent>> {
        Pin::new(&mut self.get_mut().inner).poll(cx)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn token_budget_has_bounded_burst_and_preserves_fractional_credit() {
        let mut budget = Budget::new(100);
        budget.tokens = 0;
        budget.refill(5_000_000);
        assert_eq!(budget.tokens, 0);
        budget.refill(5_000_000);
        assert_eq!(budget.tokens, 1);
        budget.refill(10_000_000_000);
        assert_eq!(budget.tokens, 100);
    }
}
