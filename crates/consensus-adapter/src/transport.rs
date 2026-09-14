//! Owner-only Unix ABCI endpoint, no public TCP interface. The owner is trusted
//! to run the engine: ABCI itself is not an authenticated consensus proof.
use crate::Adapter;
use anyhow::{ensure, Context, Result};
use prost::Message;
use std::{
    fs,
    io::{Read, Write},
    os::unix::{
        fs::{MetadataExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tendermint_proto::v0_38::abci::{response, Request, Response, ResponseException};
pub const MAX_FRAME: usize = 1_048_576;
const MAX_CONNECTIONS: usize = 8;
const FRAME_DEADLINE: Duration = Duration::from_secs(10);

pub fn read_frame(stream: &mut UnixStream) -> Result<Vec<u8>> {
    stream.set_read_timeout(None)?;
    let mut byte = [0];
    stream.read_exact(&mut byte)?; // idle trusted-engine connections may wait
    let deadline = Instant::now() + FRAME_DEADLINE;
    let mut length = 0_usize;
    let mut count = 0;
    loop {
        ensure!(count < 4, "ABCI length overflow");
        length |= ((byte[0] & 127) as usize) << (count * 7);
        count += 1;
        if byte[0] & 128 == 0 {
            break;
        }
        stream.set_read_timeout(Some(
            deadline
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(1)),
        ))?;
        stream.read_exact(&mut byte)?;
    }
    ensure!(
        length > 0 && length <= MAX_FRAME && (count == 1 || byte[0] != 0),
        "invalid ABCI frame length"
    );
    let mut data = vec![0; length];
    let mut read = 0;
    while read < length {
        ensure!(Instant::now() < deadline, "ABCI frame deadline");
        stream.set_read_timeout(Some(
            deadline
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(1)),
        ))?;
        let n = stream.read(&mut data[read..])?;
        ensure!(n != 0, "incomplete ABCI frame");
        read += n;
    }
    Ok(data)
}
pub fn write_frame(stream: &mut UnixStream, response: &Response) -> Result<()> {
    ensure!(
        response.encoded_len() <= MAX_FRAME,
        "ABCI response exceeds limit"
    );
    stream.set_write_timeout(Some(FRAME_DEADLINE))?;
    stream.write_all(&response.encode_length_delimited_to_vec())?;
    Ok(())
}
struct Permit(Arc<AtomicUsize>);
impl Drop for Permit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}
pub fn serve(path: &Path, adapter: Adapter) -> Result<()> {
    let parent = fs::symlink_metadata(path.parent().context("socket parent missing")?)?;
    ensure!(
        parent.is_dir()
            && parent.uid() == rustix::process::getuid().as_raw()
            && parent.mode() & 0o077 == 0,
        "ABCI socket parent must be an owner-only directory"
    );
    // Refuse existing sockets rather than remove another process's endpoint.
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    let app = Arc::new(Mutex::new(adapter));
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let mut stream = stream?;
        if active
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_CONNECTIONS).then_some(n + 1)
            })
            .is_err()
        {
            continue;
        }
        let permit = Permit(active.clone());
        let app = app.clone();
        thread::spawn(move || {
            let _permit = permit;
            while let Ok(bytes) = read_frame(&mut stream) {
                let result = Request::decode(bytes.as_slice())
                    .map_err(anyhow::Error::from)
                    .and_then(|request| {
                        app.lock()
                            .map_err(|_| anyhow::anyhow!("ABCI application halted"))?
                            .handle(request)
                    });
                match result {
                    Ok(response) => {
                        if write_frame(&mut stream, &response).is_err() {
                            break;
                        }
                    }
                    Err(_) => {
                        let _ = write_frame(&mut stream, &Response { value: Some(response::Value::Exception(ResponseException {
                            error: "dainet ABCI rejected request; preserve engine/application history".into() })) });
                        break;
                    }
                }
            }
        });
    }
    Ok(())
}
