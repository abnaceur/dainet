# Controlled POC security review — 2026-09-12

This is an implementation review and dependency audit, not an independent production security assessment. Public network exposure remains disabled. No claim of vulnerability-free dependencies, confidential inference, trustless execution or global credit finality is made.

The [audit record](evidence/M10-dependency-audit.json) contains all retained finding IDs, fixed-version metadata, the RustSec database revision and raw-report hashes. `cargo-audit 0.22.2` parsed the current database; 0.21.2 was unsuitable because it rejected CVSS 4 entries. The upstream musl release binary was verified against SHA-256 `7fb9497f8594b389e5fce5ef9b92db08432996895b2e0c5a0167a69ed445c428`. Python checks used pip-audit 2.9.0 on both lockfiles. Because the CPU-specific Torch version is not indexed on PyPI, Torch 2.8.0 was additionally audited explicitly. Audit commands return findings; they are not represented as a zero-finding pass.

## Changes from the audit

Updated `anyhow` to 1.0.103 and `rand` to 0.8.6 for their reported soundness fixes. Updated setuptools to 83.0.0 in both runtime profiles. The runtime worker now consumes only bounded primitive architecture fields, rejects executable config extensions and forces local eager attention. Unknown metadata is never forwarded to a model constructor. The injection regression covers remote attention selectors, auto-map/custom code, oversized dimensions and nonfinite parameters.

## Retained Rust findings and exposure analysis

- [RUSTSEC-2026-0118](https://rustsec.org/advisories/RUSTSEC-2026-0118.html) and [RUSTSEC-2026-0119](https://rustsec.org/advisories/RUSTSEC-2026-0119.html), hickory-proto: Cargo.lock includes optional DNS dependencies, but the x86_64 Linux application's active dependency graph does not include hickory-proto. The private profile accepts explicit IP addresses and enables no DNS resolver or DNSSEC feature.
- [RUSTSEC-2026-0009](https://rustsec.org/advisories/RUSTSEC-2026-0009.html), time: the reported recursion concerns parsing untrusted RFC 2822 dates. The application's time dependency is through QUIC certificate/ASN.1 handling. Inspection of the active ASN.1, X.509, rcgen and yasna paths found no RFC 2822 parser call. X.509 exposes RFC 2822 formatting, which is a different operation. No user API accepts a date-format/parser request.
- [RUSTSEC-2026-0002](https://rustsec.org/advisories/RUSTSEC-2026-0002.html) and [RUSTSEC-2026-0253](https://rustsec.org/advisories/RUSTSEC-2026-0253.html), lru: active use is libp2p-swarm's `PeerAddresses`, with immutable iteration and PeerId/Multiaddr keys. It does not invoke the affected mutable iterator or accept custom panic-producing key destructors. These are code-path observations, not a general claim that the lru version is sound.
- [RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436.html), paste: retained transitive compile-time macro dependency through netlink crates is unmaintained. No runtime vulnerability is asserted by that advisory. Replacement remains a maintenance task before broader deployment.

These findings remain visible in the audit. Reassess them whenever dependency features or network formats change; enabling DNS, new parsers or custom cache types invalidates this exposure analysis.

## Retained Python findings and exposure analysis

Transformers 4.56.2 retains nine indexed advisories. Five concern X-CLIP, SEW, SEW-D, HuBERT or GLM checkpoint conversion; this adapter has no checkpoint-conversion entry point. LightGlue nested model loading is not exposed. Trainer checkpoint loading is not invoked. Tokenizer/processor `save_pretrained` is not used; tokenization uses the separate tokenizers library on a verified local JSON file. The attention-config issue is addressed at this adapter boundary by rejecting executable extensions and constructing GPT2Config from an allowlist before forcing eager attention. See the [maintained Python advisory records](https://github.com/pypa/advisory-database/tree/main/vulns/transformers) and the exact IDs in the audit record.

Torch 2.8.0 has eight indexed findings covering specific tensor operators, scripted/RNN paths and checkpoint deserialization. The fixed GPT-2 adapter invokes none of the listed nan_to_num/rot90/randn_like/lu/unpack_sequence/jit.script/lstm_cell interfaces. It never uses torch.load or pt2 loading; weights enter only through safetensors and bounded declared shapes. This narrows the exposed API but does not patch the general Torch package. CUDA remains unverified and should not be described as production-ready. See the [Python Torch advisory records](https://github.com/pypa/advisory-database/tree/main/vulns/torch) and recorded GHSA IDs.

Do not use the packaged environment for arbitrary models, trainers, converters, notebooks or user-supplied Python. Such use is outside the contract's POC and invalidates these conclusions. Updating the broader ML stack and independently auditing additional model families are beta prerequisites.

## Application controls and evidence

### Trained CPU candidate extension — 2026-09-13

The fixed SmolLM2 adapter adds only LlamaForCausalLM eager CPU execution. All three
runtime inputs are additionally bound to exact publisher SHA-256 hashes before
ML imports; the constructor receives selected primitive fields, not the raw
config or remote attention selectors. No AutoModel, downloaded Python, pickle,
checkpoint conversion, Trainer, JIT, processor save or template execution is
used in the worker. The pinned tokenizer's single-user chat format is encoded
directly. GPU execution for this adapter is rejected. The broader dependency
advisories above remain open; this is an exposed-path review, not an independent
audit or a vulnerability-free package claim.

The user downloader has bounded files, HTTPS, fixed revision/hashes, exclusive
private state and resume checks. A separate Polkit action authorizes local
installation. Its root helper accepts no path, URL, executable or manifest from
the caller, derives the source from the original desktop UID, snapshots only
fixed-size regular user-owned files, verifies their copied hashes, grants the node
group read-only access to the root-owned snapshot, then generates
the import specification itself. Configuration uses the existing digest-checked
atomic writer. Community/registry profiles cannot use this local activation path.
The worker still verifies its own pinned input independently after materialization.
Installer/GUI and actual-runtime gates must verify this boundary before release.

Authenticated private transports, canonical signatures/replay bounds, verified content storage, independent admission, strict local API auth/limits, no model remote code, isolated workers, local resource limits, signed provisional accounting and bounded repair are covered by the required tests. Storage witnesses remain configured trust authorities. Domain labels do not prove physical independence. Conflicting ledgers freeze spending and preserve evidence. See THREAT_MODEL.md and final acceptance logs for the demonstrated boundaries. The tracked-source credential scan is heuristic and prints only suspect paths; it does not upload data or replace key management.
