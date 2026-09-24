# Protocol evolution and current interfaces

The current M8 candidate uses local control version 7, private DHT/identify version 4, and the versioned canonical schemas below. Earlier sections record historical versions; mixed-version private networks must upgrade together. The 64 KiB frame bound applies to current control, runtime and signed peer frames.

Historical M1/M2 local control schema: `proto/control-v1.proto`, implemented with Prost-derived Rust messages in crates/api.

Transport: AF_UNIX stream, protected by a mode-0700 owner directory and mode-0600 socket. The daemon additionally checks kernel peer credentials: owner UID or root only. The daemon itself rejects root execution.

Each message is a big-endian u32 length followed by canonical Protobuf bytes. Limit: 4096 bytes. Read/write deadline: three seconds each. One request per session; at most sixteen concurrent sessions. Unknown fields, duplicates and alternate noncanonical encodings are rejected. There is no unauthenticated TCP endpoint.

A version-1 request with command `status` returns health, software version, maturity, disabled sharing, and uptime. Other versions return `unsupported_version`; other commands return `unsupported_command`. Malformed/oversized/timed-out sessions close without a reply. The CLI exits nonzero on unavailable or unhealthy/incompatible replies.

Signed envelopes and P2P discovery belong to M2/M3. Local Protobuf framing is not cryptographic identity or proof of work.

## M2 signed envelope v1

Schema: `proto/envelope-v1.proto`. Canonical encoding is enforced by decoding and requiring byte-for-byte equality with Prost re-encoding. The Ed25519 signature covers the fixed `dainet/signed-envelope/v1` prefix followed by a NUL byte and canonical body bytes. Receivers use strict Ed25519 verification. Payload commitments use BLAKE3.

Body fields bind protocol/version, message kind, 32-byte issuer public key, positive per-kind sequence, 32-byte random nonce, Unix-second issue/expiry times, payload commitment and payload. Maximum encoded size: 64 KiB. Maximum TTL: 24 hours. Maximum future issue-time skew: 120 seconds. Expiry is strict; at expiry the envelope is invalid. Message kinds are assigned in the schema comment, and the receiver must supply the expected kind rather than accepting any signed domain.

A valid signature authenticates an issuer and payload, not permission, storage availability, computational correctness, or credit entitlement. M2 exposes verified evidence to the local transactional replay journal; it does not send it to untrusted peers.

## M3 discovery and control v2

M3 control used version 2 and a 64 KiB frame bound; see proto/control-v2.proto. Capability payloads are defined in proto/capability-v1.proto and wrapped in the unchanged signed envelope v1. See NETWORK.md for private trust policy, TTLs, connection/query bounds, cached addresses and measured bootstrap continuity.

## M4 protocol evolution (accepted)

Control v3 adds typed bounded storage messages; see proto/control-v3.proto. Older control clients receive an explicit incompatible-version error. Private DHT and identify protocols move to `/dainet/kad/2` and `/dainet/identify/2`, with `/dainet/cap/v2/<peer_id>` records and capability-v2.proto. Upgrade all peers in a private test network together. Cryptographic identity, envelope encoding, and persisted M2/M3 journals remain unchanged. Node snapshots expose at most four model-root pointers per peer to stay inside the 64 KiB control limit; full capability records permit 128. Store request/response v1 is read-only remotely and encrypted by the peer transport.

## M5 local runtime protocol (accepted)

Local control protocol version 4 adds optional field 4, `runtime.Request`, and command `infer`. The response to this command is a sequence of length-prefixed canonical `runtime.Event` messages, ending with kind 2 (completed) or 3 (failed). Other commands retain their control response envelope. The schema is `proto/runtime-v1.proto`; frames are bounded to 64 KiB. Input is limited to 4 KiB, generated tokens to 32, and execution to the owner's configured deadline. The daemon generates a random job identifier when omitted. A disconnected requester cancels execution. Completion is emitted only after the worker exits successfully and cleanup completes.

The privileged runtime broker uses the same runtime frames on its service-owned Unix socket. Only root and the node service UID may connect. It independently validates local authorization and resource policy. This interface cannot select an executable, filesystem path, shell command, or model-supplied Python code. Local authorization in M5 is an owner-maintained root allowlist; it is not decentralized model admission.

Runtime request field 17 is an optional UTF-8 assistant prefix for bounded
whole-model continuation. Prompt plus prefix remains within the 4 KiB input and
model-context bounds; pipeline stages reject it. The worker rebuilds the fixed
chat prefix, appends the separately encoded assistant prefix and emits only newly
generated deltas. Nonempty prefixes use
`derive_key("dainet/work-continuation-commitment/v1", canonical_prompt_prefix)`;
acceptance field 5 carries the same value, so a provider cannot substitute the
visible prior response. Empty-prefix input commitments retain their existing
bytes and domain for compatibility. Older peers that do not support the additive
field fail continuation binding rather than executing different input.

## M6 registry additions (accepted)

Control version 5 adds registry operations to the existing bounded request envelope: operation 4 reads up to eight signed history records starting at `offset`; operation 21 ingests one signed record locally after manifest/policy verification; operation 22 returns the local admission view. Only operation 4 is exposed remotely, alongside the existing read-only artifact operations. No peer can remotely mutate another node's registry. Pages carry total and next offsets and are capped at 64 records per root; receivers verify every signed object before ingest. Runtime request fields 10 (`purpose`: 0 ordinary, 1 owner-enabled validation) and 11 (admission certificate) are broker inputs. The broker validates and strips them before invoking the fixed Python worker. See `proto/registry-v1.proto` and MODEL_ADMISSION.md.

## M7 work protocol (accepted)

Local control version 6 introduces job history/status/cancel and receipt inspection. Runtime fields 12–14 carry execution mode, optional provider restrictions and maximum budget; the broker strips them before Python execution. Completed remote events carry the jointly signed settlement in field 10. EOF on a local inference control stream cancels the request. Private DHT/identify version 3 advertises compute capability. Peer operations 30–34 are signed offer solicitation, reservation, bounded token polling, cancellation and receipt acknowledgment. Work object schemas are in `proto/work-v1.proto`. Envelope kinds 3,4,5,6,7,8 identify request, offer, reservation, receipt, acknowledgment and cancellation respectively. Only the authenticated requester may poll/cancel/acknowledge its session. Polls repeat the signed request as their binding and use an exact event offset. Job IDs are lowercase 16-byte hex values.

## M8 fixed pipeline candidate

Control version 7 accepts pipeline/hybrid runtime modes. Runtime field 15 contains canonical `StageInput` bytes: stage 1 or 2, activation bytes, packed little-endian generated uint32 token IDs, and original prompt-token count. Activations are finite little-endian float32, exactly `(prompt_tokens + generated_count) * 32 * 4` bytes, at most 8192 bytes. Stage 1 inputs contain no activation or supplied prompt count. Prior generated IDs are at most 12 bytes; the fixed vocabulary is 16 tokens. Event field 11 carries stage 1 activations; stage 2 emits ordinary token deltas. Each stage emits one unit and a completion event.

Signed work strategies `stage1` and `stage2` require one unit. Acceptance field 4 binds stage input; the signed input commitment covers canonical prompt/stage bytes. Receipt work type identifies the stage. Requesters validate output shape, finiteness and token bounds before acknowledging. Parent jobs do not create duplicate aggregate receipts. See PIPELINE.md for route constraints and audit linkage. The private DHT/identify names move to version 4 and capability record keys to `/dainet/cap/v4/`. Existing content IDs and signed historical receipts are not rewritten.

## M9 accounting candidate

Control version 8 adds local reputation queries and bounded credit RPC 40 (balance/set digest), 41 (two-object page) and 42 (verified object ingest). These accounting operations are available to authenticated allowed peers independently of compute sharing. The CLI reconciles by bounded pull/push rounds. Runtime field 16 is an internal parent-budget reference and is stripped by the broker. Work Spec field 9 and Receipt field 12 bind the network policy; pricing version 2 is required for spendable receipt evidence. The canonical credit object schema is `proto/credits-v1.proto`. Signed historical validation certificates authorize the fixed validation reward. Private DHT/identify version 5 separates this accounting generation from prior private networks.

Credit objects and their nonce/sequence claims are inserted atomically. Work sequences are per issuer/kind; registry sequences are per issuer/model; nonce reuse is checked within each signing domain. Conflicting claims preserve all objects and freeze spending. Replication of unsigned balance totals is never accepted. See CREDITS_REPUTATION.md for the provisional boundaries and conservative dispute behavior.

## M10 custody extension

Local control version 9; private Kademlia/identify version 6 and capability keys `/dainet/cap/v6/`. Upgrade the private network together. Existing manifest roots, identity keys and signed M9 objects are preserved. Credits Object adds optional custody field 3, exclusive with work/grant.

Local control version 10 adds public-connectivity observations to the network
snapshot: AutoNAT reachability, confirmed external addresses, active relay
listeners, UPnP state, relay reservation state, and each peer's direct/relay
path. See `proto/control-v10.proto`. Signed capability schema and peer protocol
versions remain unchanged; capability publication now prefers confirmed direct
addresses plus active Circuit Relay addresses over interface-local listeners.
Public nodes attempt bounded UPnP mappings, AutoNAT confirmation, relay
reservation recovery, and DCUtR direct upgrades automatically. Private mode
does not activate UPnP or public relays.

Store RPC 50 returns a signed eligibility/complete-custody lease for a configured admitted root. RPC 51 accepts a signed independent-validator challenge and returns a signed range answer. RPC 52 ingests a verified custody evidence object. Their path/peer/offset fields must be empty/zero, aside from the outgoing local routing peer. Existing transport size, authentication, rate, concurrency and deadline bounds apply. Custody messages are defined in `proto/credits-v1.proto`; envelope kinds 9–12 are lease, challenge, answer and witness acknowledgment. Lease lifetime is at most 3600 seconds, sample at most 256 bytes, and one root/node/hour identifies the reward. Acknowledgment uses the work Ack structure with custody ID and signed-answer commitment.

Local `replication_health` returns bounded JSON for configured roots. Metrics aggregate target/live copies, repair bytes and successful challenges. See REPLICATION.md for consistency, reward and privacy limits.

## Peer finality request/response v1

Production network-profile schema 2 uses `/dainet/finality/1` over the existing
libp2p Noise-authenticated connection. The canonical Protobuf query contains one
32-byte account, a height greater than one, one 32-byte governed-policy ID and at
most 64 payer/intent watches, each exactly 32 bytes. Query frames are at most
16 KiB. Replies contain either one JSON proof bundle of at most 1 MiB or a bounded
error code; the Protobuf frame has 1 KiB of fixed overhead allowance. The swarm
permits at most eight outbound requests and four inbound bundle workers, uses an
eight-second stream/request deadline and the existing bounded per-peer rate table.

The profile pins two to eight Ed25519 finality node identities and a matching
bootstrap multiaddress for each. Transport identity selects the expected peer but
does not authenticate consensus state. The client requires two responses with the
same candidate header, then applies the pinned checkpoint, validator signatures,
adjacent-header verification, freshness rules and application-proof validation.
Malformed, unavailable, insufficient or disagreeing replies fail closed. A
serving node must itself be in the pinned finality-peer set and constructs bundles
only through its configured numeric-loopback CometBFT RPC. Production profiles
forbid URL sources; schema-1 URL retrieval is non-production compatibility only.

## Bounded owner-only local chunk import

Optional store operation 18 imports one manifest-declared chunk from an absolute
local artifact path. `id` is the declared chunk hash, `offset` is its starting byte
in the source artifact, and `path` is an absolute UTF-8 path of at most 4096 bytes.
Data and routing-peer fields must be empty at the local receiver. Existing Unix
peer-credential and 64 KiB frame limits apply; remote requests reject operation 18.
Install the matching CLI and daemon together; older daemons reject this operation.
No content root or network discovery version changes.

The source must be a regular non-symlink file with a complete bounded source range.
The node streams at most the declared chunk size with a 32 KiB buffer, reuses any
verified complete chunk and resumes an unadvertised partial. A successful reply
acknowledges only synchronized, hash-verified, atomically published data. Full
partials recovered after interruption are synchronized before promotion. Network
range transfers keep their existing size and per-range synchronization semantics.
The local import path never grants model admission or credits.

## Public settlement artifact delivery candidate

Public settlement operations 60–66 map to signed-envelope kinds 13–19 and
artifact kinds 1–7. The local `public_settlement_send` control operation accepts
one already canonical inner artifact plus a destination peer. The daemon checks
the pinned network/profile, fresh finalized parent reservation, local role and
funded participant destination before signing the outer transport envelope.
Receivers authenticate the libp2p peer against that envelope and persist only a
fully validated artifact. The sender durably caches and reuses the exact signed
envelope during its five-minute lifetime, so retries retain the same sequence,
nonce and inbox ID. After expiry both bounded caches may discard it; a changed
payload is a distinct artifact and remains separately observable as equivocation.
The peer acknowledgment is only the received envelope ID and conveys no
application-finality or work-correctness claim.

Evidence artifact kind 2 has two explicit payload versions. Version 1 is a
pointer-only `{result, transcript, content_root}` reference and is not executable
by the daemon. Version 2 additionally carries the exact nonempty UTF-8 prompt
(maximum 4,096 bytes), output-token limit (1–32) and at most 40,000 bytes / 33
canonical length-delimited runtime events. Its transcript is
`derive_key("dainet/provider-event-transcript/v1", events)`. Its `blake3:` content
root is `derive_key("dainet/provider-evidence-bundle/v2", canonical_payload)` with
the root field cleared. The provider transport signature authenticates this
bundle; reviewers additionally reconstruct the funded job and require the
collected result commitment to match finalized reservation state.

The daemon persists a completed local vote keyed by intent, phase and funded work
ID, together with its exact finalized start nonce. It will not recompute or
replace that vote after restart. A missing/invalid bundle or local runtime failure
produces no vote; authenticated work already handed to the runtime is not retried
automatically after failure or restart. An independently completed but different result produces a
signed rejection. Evidence and vote transport remains separate from certificate
quorum, application inclusion, witnessed finality and payment.


## P029 — Local import across the installed service namespace

Retain systemd PrivateTmp and ProtectHome. CLI source files can be outside the
service namespace; copy one declared chunk at a time into a mode-0600 exclusive
file under the existing private node state directory and use local operation 18
with offset zero. Memory stays bounded; extra transient disk is at most 64 MiB
per CLI import process. The daemon still enforces quota and hashes before atomic
publication. Remove staging on normal success/error. A killed CLI may leave an
unadvertised `.chunk-import-PID-TIME` file; administrators may remove such files
only after confirming no import is running. No automated broad deletion occurs.
Remote peers cannot invoke this operation or create these staging files. Preserve
the failed desktop17 installed test and verify the fix with PrivateTmp enabled.
