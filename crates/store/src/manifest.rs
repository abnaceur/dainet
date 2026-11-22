use anyhow::{bail, Result};
use dainet_identity::Identity;
use ed25519_dalek::{Signature, VerifyingKey};
use prost::Message;
use serde::{Deserialize, Serialize};

pub const MAX_MANIFEST: usize = 1024 * 1024;
pub const MAX_CHUNKS: usize = 16384;
pub const MAX_CHUNK: u64 = 64 * 1024 * 1024;
const DOMAIN: &[u8] = b"dainet/manifest-signature/v1\0";
#[derive(Clone, PartialEq, Message, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Chunk {
    #[prost(string, tag = "1")]
    pub hash: String,
    #[prost(uint64, tag = "2")]
    pub size: u64,
}
#[derive(Clone, PartialEq, Message, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Artifact {
    #[prost(string, tag = "1")]
    pub path: String,
    #[prost(string, tag = "2")]
    pub hash: String,
    #[prost(uint64, tag = "3")]
    pub size: u64,
    #[prost(message, repeated, tag = "4")]
    pub chunks: Vec<Chunk>,
}
#[derive(Clone, PartialEq, Message, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Manifest {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(string, tag = "2")]
    pub name: String,
    #[prost(string, tag = "3")]
    pub model_version: String,
    #[prost(string, tag = "4")]
    pub source: String,
    #[prost(string, tag = "5")]
    pub author: String,
    #[prost(string, tag = "6")]
    pub license: String,
    #[prost(string, tag = "7")]
    pub architecture: String,
    #[prost(string, tag = "8")]
    pub task: String,
    #[prost(string, tag = "9")]
    pub quantization: String,
    #[prost(string, tag = "10")]
    pub runtime: String,
    #[prost(string, tag = "11")]
    pub runtime_version: String,
    #[prost(string, repeated, tag = "12")]
    pub strategies: Vec<String>,
    #[prost(uint32, repeated, tag = "13")]
    pub stage_boundaries: Vec<u32>,
    #[prost(uint64, tag = "14")]
    pub minimum_ram: u64,
    #[prost(uint64, tag = "15")]
    pub minimum_vram: u64,
    #[prost(string, tag = "16")]
    pub tested_compatibility: String,
    #[prost(string, tag = "17")]
    pub validation_suite: String,
    #[prost(uint64, tag = "18")]
    pub chunk_size: u64,
    #[prost(message, repeated, tag = "19")]
    pub artifacts: Vec<Artifact>,
    #[prost(string, tag = "20")]
    pub merkle_root: String,
    #[prost(uint64, tag = "21")]
    pub total_size: u64,
    #[prost(bytes = "vec", tag = "22")]
    pub proposer: Vec<u8>,
    #[prost(bool, tag = "23")]
    pub remote_code: bool,
    #[prost(string, tag = "24")]
    pub weight_format: String,
}
#[derive(Clone, PartialEq, Message)]
pub struct SignedManifest {
    #[prost(bytes = "vec", tag = "1")]
    pub manifest: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub signature: Vec<u8>,
}
pub fn hash(domain: &str, bytes: &[u8]) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(domain);
    hasher.update(bytes);
    format!("blake3:{}", hasher.finalize().to_hex())
}
pub fn validate_hash(value: &str) -> Result<()> {
    let raw = value.strip_prefix("blake3:").unwrap_or("");
    if raw.len() != 64
        || !raw
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        bail!("invalid BLAKE3 content ID");
    }
    Ok(())
}
pub fn merkle(chunks: &[Chunk]) -> Result<String> {
    if chunks.is_empty() || chunks.len() > MAX_CHUNKS {
        bail!("invalid Merkle leaf count");
    }
    let mut level: Vec<String> = chunks
        .iter()
        .map(|c| hash("dainet/merkle-leaf/v1", &c.encode_to_vec()))
        .collect();
    while level.len() > 1 {
        level = level
            .chunks(2)
            .map(|pair| {
                let right = pair.get(1).unwrap_or(&pair[0]);
                hash(
                    "dainet/merkle-node/v1",
                    format!("{}{}", pair[0], right).as_bytes(),
                )
            })
            .collect();
    }
    Ok(level.remove(0))
}
impl Manifest {
    pub fn chunks(&self) -> Vec<Chunk> {
        self.artifacts
            .iter()
            .flat_map(|a| a.chunks.clone())
            .collect()
    }
    pub fn validate(&self) -> Result<()> {
        if self.version != 1
            || self.remote_code
            || self.weight_format != "safetensors"
            || self.proposer.len() != 32
            || self.encode_to_vec().len() > MAX_MANIFEST
        {
            bail!("unsupported or oversized manifest");
        }
        for value in [
            &self.name,
            &self.model_version,
            &self.source,
            &self.author,
            &self.license,
            &self.architecture,
            &self.task,
            &self.quantization,
            &self.runtime,
            &self.runtime_version,
            &self.tested_compatibility,
            &self.validation_suite,
        ] {
            if value.is_empty() || value.len() > 2048 || value.chars().any(char::is_control) {
                bail!("invalid manifest metadata");
            }
        }
        if self.strategies.is_empty()
            || self.strategies.len() > 3
            || self
                .strategies
                .iter()
                .any(|s| !matches!(s.as_str(), "whole" | "pipeline" | "hybrid"))
            || self.stage_boundaries.len() > 128
            || self.stage_boundaries.windows(2).any(|p| p[0] >= p[1])
        {
            bail!("invalid execution declaration");
        }
        if !(4096..=MAX_CHUNK).contains(&self.chunk_size)
            || self.artifacts.is_empty()
            || self.artifacts.len() > 128
        {
            bail!("invalid chunk size or artifact count");
        }
        let mut total = 0u64;
        let mut previous = "";
        for artifact in &self.artifacts {
            if artifact.path.len() > 200
                || artifact.path.as_str() <= previous
                || artifact.path.split('/').any(|s| {
                    s.is_empty()
                        || s == "."
                        || s == ".."
                        || !s
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                })
            {
                bail!("artifact paths must be safe and uniquely sorted");
            }
            previous = &artifact.path;
            validate_hash(&artifact.hash)?;
            if artifact.chunks.is_empty() {
                bail!("empty artifact");
            }
            let mut size = 0u64;
            for (index, chunk) in artifact.chunks.iter().enumerate() {
                validate_hash(&chunk.hash)?;
                if chunk.size == 0
                    || chunk.size > self.chunk_size
                    || (index + 1 < artifact.chunks.len() && chunk.size != self.chunk_size)
                {
                    bail!("invalid artifact chunk size");
                }
                size = size
                    .checked_add(chunk.size)
                    .ok_or_else(|| anyhow::anyhow!("size overflow"))?;
            }
            if size != artifact.size {
                bail!("artifact size mismatch");
            }
            total = total
                .checked_add(size)
                .ok_or_else(|| anyhow::anyhow!("size overflow"))?;
        }
        if total != self.total_size || merkle(&self.chunks())? != self.merkle_root {
            bail!("manifest total or Merkle root mismatch");
        }
        Ok(())
    }
    pub fn id(&self) -> Result<String> {
        self.validate()?;
        Ok(hash("dainet/manifest/v1", &self.encode_to_vec()))
    }
    pub fn sign(mut self, identity: &Identity) -> Result<Vec<u8>> {
        self.proposer = identity.public_key().to_vec();
        self.validate()?;
        let manifest = self.encode_to_vec();
        let mut signed = DOMAIN.to_vec();
        signed.extend_from_slice(&manifest);
        Ok(SignedManifest {
            manifest,
            signature: identity.sign(&signed).to_vec(),
        }
        .encode_to_vec())
    }
}
pub fn verify(bytes: &[u8]) -> Result<Manifest> {
    if bytes.len() > MAX_MANIFEST + 128 {
        bail!("manifest envelope too large");
    }
    let signed = SignedManifest::decode(bytes)?;
    let manifest = Manifest::decode(signed.manifest.as_slice())?;
    if signed.encode_to_vec() != bytes || manifest.encode_to_vec() != signed.manifest {
        bail!("noncanonical manifest");
    }
    manifest.validate()?;
    let public: [u8; 32] = manifest.proposer.as_slice().try_into()?;
    let mut message = DOMAIN.to_vec();
    message.extend_from_slice(&signed.manifest);
    VerifyingKey::from_bytes(&public)?
        .verify_strict(&message, &Signature::from_slice(&signed.signature)?)?;
    Ok(manifest)
}

/// Fixed adapter artifact selection; never changes the signed manifest identity.
pub fn execution_artifacts(model: &Manifest, stage: u32) -> Result<Vec<&Artifact>> {
    let names: Vec<_> = model.artifacts.iter().map(|a| a.path.as_str()).collect();
    if matches!(
        model.runtime.as_str(),
        "smollm2-135m-instruct-v1" | "smollm2-135m-instruct-cuda-v1"
    ) {
        let cuda = model.runtime == "smollm2-135m-instruct-cuda-v1";
        if model.architecture != "llama"
            || model.runtime_version != "1"
            || stage != 0
            || model.strategies != ["whole"]
            || !model.stage_boundaries.is_empty()
            || model.minimum_ram < 2 * 1024 * 1024 * 1024
            || model.minimum_vram != if cuda { 2 * 1024 * 1024 * 1024 } else { 0 }
            || model.quantization != "bfloat16"
            || model.total_size != 271165969
            || names != ["config.json", "model.safetensors", "tokenizer.json"]
            || model.artifacts.iter().map(|a| a.size).collect::<Vec<_>>()
                != [861, 269060552, 2104556]
        {
            bail!("unsupported SmolLM2 execution declaration");
        }
        // The isolated worker independently requires the fixed publisher SHA-256
        // artifacts. A compatible declaration alone cannot authorize other bytes.
        return Ok(model.artifacts.iter().collect());
    }
    let pipeline = model.runtime == "gpt2-pipeline-v1";
    if model.architecture != "gpt2"
        || model.runtime_version != "1"
        || model.total_size > 16 * 1024 * 1024
        || stage > 2
        || (!pipeline
            && (model.runtime != "gpt2-reference-v1"
                || stage != 0
                || names != ["config.json", "model.safetensors", "tokenizer.json"]))
        || (pipeline
            && (model.stage_boundaries != [1, 2]
                || names
                    != [
                        "config.json",
                        "stage1.safetensors",
                        "stage2.safetensors",
                        "tokenizer.json",
                    ]
                || !model.strategies.contains(&"pipeline".into())))
    {
        bail!("unsupported fixed execution adapter");
    }
    Ok(model
        .artifacts
        .iter()
        .filter(|a| {
            stage == 0
                || a.path != "stage1.safetensors" && a.path != "stage2.safetensors"
                || a.path == format!("stage{stage}.safetensors")
        })
        .collect())
}
