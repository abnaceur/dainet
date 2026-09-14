use anyhow::{bail, Context, Result};
use ed25519_dalek::{Signer, SigningKey};
use rand::rngs::OsRng;
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
use zeroize::Zeroize;

// Deliberately no Debug or serialization implementation for secret key material.
pub struct Identity(SigningKey);
impl Identity {
    pub fn transport_keypair(&self) -> Result<libp2p_identity::Keypair> {
        let mut bytes = self.0.to_bytes();
        let result = libp2p_identity::Keypair::ed25519_from_bytes(&mut bytes);
        bytes.zeroize();
        Ok(result?)
    }
    pub fn peer_id(&self) -> Result<String> {
        Ok(self.transport_keypair()?.public().to_peer_id().to_string())
    }
    pub fn generate() -> Self {
        Self(SigningKey::generate(&mut OsRng))
    }
    pub fn public_key(&self) -> [u8; 32] {
        self.0.verifying_key().to_bytes()
    }
    pub fn node_id(&self) -> String {
        format!("ed25519:{}", hex::encode(self.public_key()))
    }
    pub fn sign(&self, bytes: &[u8]) -> [u8; 64] {
        self.0.sign(bytes).to_bytes()
    }
    pub fn load(path: &Path) -> Result<Self> {
        let mut file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file()
            || meta.len() != 32
            || meta.mode() & 0o777 != 0o600
            || meta.uid() != rustix::process::getuid().as_raw()
        {
            bail!("identity must be an owner-only 32-byte regular file");
        }
        let mut bytes = [0; 32];
        file.read_exact(&mut bytes)?;
        let key = SigningKey::from_bytes(&bytes);
        bytes.zeroize();
        Ok(Self(key))
    }
    pub fn load_or_create(path: &Path) -> Result<Self> {
        match fs::symlink_metadata(path) {
            Ok(_) => return Self::load(path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        let parent = path.parent().context("identity parent missing")?;
        let meta = fs::symlink_metadata(parent)?;
        if !meta.is_dir()
            || meta.uid() != rustix::process::getuid().as_raw()
            || meta.mode() & 0o077 != 0
        {
            bail!("identity parent must be a private owner directory");
        }
        let key = Self::generate();
        let temporary = parent.join(format!(
            ".identity-{}.tmp",
            hex::encode(rand::random::<[u8; 16]>())
        ));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        let result = (|| -> Result<()> {
            let mut bytes = key.0.to_bytes();
            let written = file.write_all(&bytes);
            bytes.zeroize();
            written?;
            file.sync_all()?;
            match fs::hard_link(&temporary, path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
            fs::File::open(parent)?.sync_all()?;
            Ok(())
        })();
        fs::remove_file(temporary)?;
        result?;
        Self::load(path)
    }
}
