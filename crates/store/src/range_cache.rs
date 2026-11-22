//! Range replies use immutable, whole-chunk-verified bytes. This avoids hashing
//! the same 4 MiB chunk for every 32 KiB response and closes the old verify/reopen
//! race. No metadata-only decision can put unverified bytes on the wire.
use crate::{manifest, RANGE};
use anyhow::{ensure, Result};
use std::{collections::VecDeque, fs::File, io::Read, os::unix::fs::MetadataExt};

const ENTRIES: usize = 4;
const MAX_CACHED_BYTES: u64 = 4 * 1024 * 1024; // At most 16 MiB retained.
#[derive(PartialEq, Eq)]
struct Stamp {
    device: u64,
    inode: u64,
    length: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}
impl Stamp {
    fn read(file: &File) -> Result<Self> {
        let m = file.metadata()?;
        ensure!(m.is_file(), "chunk must be a regular file");
        Ok(Self {
            device: m.dev(),
            inode: m.ino(),
            length: m.len(),
            modified: (m.mtime(), m.mtime_nsec()),
            changed: (m.ctime(), m.ctime_nsec()),
        })
    }
}
struct Entry {
    key: String,
    stamp: Stamp,
    bytes: Vec<u8>,
}
#[derive(Default)]
pub(super) struct Cache(VecDeque<Entry>);
impl Cache {
    pub fn read(&mut self, file: File, hash: &str, size: u64, offset: u64) -> Result<Vec<u8>> {
        ensure!(
            size > 0 && size <= manifest::MAX_CHUNK && offset < size,
            "invalid chunk range"
        );
        let stamp = Stamp::read(&file)?;
        ensure!(stamp.length == size, "stored chunk length mismatch");
        if size > MAX_CACHED_BYTES {
            // Protocol chunks can be larger than the cache budget. Verify one
            // bounded streaming snapshot and retain only the requested range.
            return streaming_range(file, hash, size, offset);
        }
        if let Some(index) = self.0.iter().position(|entry| entry.key == hash) {
            let entry = self.0.remove(index).expect("cache index");
            if entry.stamp == stamp {
                self.0.push_front(entry);
                return Ok(slice(&self.0[0].bytes, offset));
            }
        }
        let mut bytes = Vec::with_capacity(size as usize);
        file.take(size + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 == size && manifest::hash("dainet/chunk/v1", &bytes) == hash,
            "stored chunk integrity failure"
        );
        let reply = slice(&bytes, offset);
        if self.0.len() == ENTRIES {
            self.0.pop_back();
        }
        self.0.push_front(Entry {
            key: hash.to_owned(),
            stamp,
            bytes,
        });
        Ok(reply)
    }
}
fn streaming_range(file: File, hash: &str, size: u64, offset: u64) -> Result<Vec<u8>> {
    let mut input = file.take(size + 1);
    let mut hasher = blake3::Hasher::new_derive_key("dainet/chunk/v1");
    let mut buffer = [0; RANGE];
    let mut position = 0u64;
    let end = size.min(offset + RANGE as u64);
    let mut reply = Vec::with_capacity((end - offset) as usize);
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
        let next = position + count as u64;
        let left = position.max(offset);
        let right = next.min(end);
        if left < right {
            reply.extend_from_slice(
                &buffer[(left - position) as usize..(right - position) as usize],
            );
        }
        position = next;
    }
    ensure!(
        position == size && format!("blake3:{}", hasher.finalize().to_hex()) == hash,
        "stored chunk integrity failure"
    );
    Ok(reply)
}
fn slice(bytes: &[u8], offset: u64) -> Vec<u8> {
    let start = offset as usize;
    bytes[start..bytes.len().min(start + RANGE)].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::{Seek, SeekFrom, Write},
        path::PathBuf,
    };
    struct Temporary(PathBuf);
    impl Drop for Temporary {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    #[test]
    fn large_chunks_stream_verify_outside_range_without_entering_cache() {
        let path = Temporary(std::env::temp_dir().join(format!(
            "dainet-range-{}",
            hex::encode(rand::random::<[u8; 16]>())
        )));
        let bytes = vec![23; (MAX_CACHED_BYTES + RANGE as u64) as usize];
        let hash = manifest::hash("dainet/chunk/v1", &bytes);
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path.0)
            .unwrap();
        file.write_all(&bytes).unwrap();
        let mut cache = Cache::default();
        assert_eq!(
            cache
                .read(File::open(&path.0).unwrap(), &hash, bytes.len() as u64, 0)
                .unwrap(),
            bytes[..RANGE]
        );
        assert!(cache.0.is_empty());
        file.seek(SeekFrom::End(-1)).unwrap();
        file.write_all(&[24]).unwrap();
        assert!(cache
            .read(File::open(&path.0).unwrap(), &hash, bytes.len() as u64, 0)
            .is_err());
        assert!(cache.0.is_empty());
    }
}
