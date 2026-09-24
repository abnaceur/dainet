# Public production implementation status

Updated: 2026-09-24. Objective: public production network plus Linux desktop app. **Not production-ready.** The accepted private M0–M10 POC is preserved.

## Current public-V1 candidate work

### Controlled Internet peer and immutable-checkpoint correction — 2026-09-24

The public9 package was checksum/signature verified and installed on the
founder-controlled Ubuntu 24.04 server at `2.24.122.43`. Its preserved node is
`ed25519:f5bcebe075239271531c85c84b732ef9f99a3ef65713bab09fb3f19afb46d9fd`
with peer ID `12D3KooWSMd8wp81WbQai8jejT1vug7NvcwV1T9R93czuQaMECSY`. The isolated CPU
runtime is active and the opt-in policy is bounded to two cores, 4 GiB RAM and
one concurrent job. Direct authenticated sessions to the co-located validators
were observed over the public Internet. This server remains founder-operated;
it is not independent P07/P14 evidence.

The attempted post-genesis endpoint/checkpoint replacement exposed an existing
fail-closed boundary rather than completing finality. All five existing local
verifier journals retain the immutable height-343 pin and end at height 4,438
after their 4,096-header budget; the one-day trust period is expired. Freshly
signed height-31,228 and height-31,316 profiles were therefore rejected with
`trust pin or policy mismatch; no automatic reset`. No trust database was
deleted or reset. The affected generated profiles are retained as failed
operational evidence and must not be published as valid rotations.

Source now prevents the founder apply helper from changing an established
profile fingerprint. The create-new provisioner accepts up to four explicit
public bootstrap/relay addresses, bounded finite additional genesis allocations,
a distinct network ID and a network-specific installed-node data subdirectory.
The next controlled deployment uses a new genesis that includes the known
Internet peer from its first immutable signed profile. Authenticated descendant
checkpoint migration/compaction remains unimplemented and required before any
long-lived or accepted public network. External gates remain pending.

The first create-new `dainet-public-poc1` seed is also retained only as failed
evidence. Its height-22 checkpoint preceded the first available activated-policy
proof at state height 23, so the Internet peer failed closed with `application
encoding size`. The provisioner now refuses to sign until the policy, assignment
and every allocated account return non-empty committed proofs at the exact
checkpoint. No POC1 verifier state is reused by the replacement seed.

### Bounded longer Web AI responses — 2026-09-24

The one-line response report was reproduced as configured truncation: Web AI
defaulted to 16 generated tokens and each validated runtime/network job is capped
at 32. The page now defaults to a 64-token response and permits a reviewed maximum
of 128 without weakening that job boundary. A `length` finish automatically
starts the next 32-token-or-smaller continuation with the original prompt and
response-so-far as an explicit assistant prefix; natural model completion,
cancellation, failure or the total limit stops the chain. The prefix is bound by
a distinct continuation commitment and the authenticated provider acceptance,
and the isolated runtime generates only the subsequent tokens. Progress identifies
each continuation and the final status distinguishes natural completion from
reaching the configured limit.

Automatic/community review now states the number of bounded jobs, total response
limit, total maximum charge and continuation-context disclosure. Every segment's
submitted budget is at most its own token limit, so the chain cannot exceed the
reviewed total. The pure JavaScript planner passes 1, 32, 33 and 128-token boundary
checks and rejects 129; JavaScript/Python syntax, Rust formatting and diff
whitespace pass. The full `scripts/check.sh` baseline also passes, including
locked workspace tests, strict lint, controlled multi-process decisions, peer
discovery/storage/runtime checks and authenticated management integration.

An intermediate clean **0.2.0~public8** candidate proved that the browser crossed
the first 32-token boundary, but its natural-language continuation instruction
made SmolLM repeat the opening segment. It was superseded rather than presented
as the completed fix. Clean source **9e61da6** replaces that heuristic with the
bound causal prefix and produced **0.2.0~public9**, SHA-256
`03166893c8df07abc605e16e6ae479d5c3f9258666ea429b39c2c02dbc323e4d`.
The public9 review bundle is
`dist/dainet-linux-amd64-0.2.0-public9-candidate.tar.gz`, SHA-256
`d2fac630dfc517f30f8d2a025c34ae101e1ac4dc36a066d4d2087c7d1e96f996`.
The extracted-package workflow passed, and package/bundle checksum signatures
verified with the same-host founder development fingerprint
`7E600AE57A0CC30C7427BC0B27FDD5C653C7F8F0`; this is not production custody.

Both retained VM peers now run the exact public9 package with their identities,
configs and model state preserved. VM2 initially stopped configuration on missing
declared desktop dependencies; Ubuntu repositories supplied them and an explicit
`--force-confold` configuration retained its operator file. Both node/runtime
service pairs are active, and VM1 reports two connected peers, one compute peer
and sharing enabled. A real authenticated headless-browser request generated 64
tokens across two local bounded jobs. It observed continuation 2/2, extended the
answer from 158 to 334 characters without repeating the opening, and accurately
reported the 64-token total limit. CPU execution took 257 seconds because this
reference runtime reloads and recomputes context without a KV cache; progress and
cancellation remained active. This is installed local engineering evidence, not
independent/public acceptance. No external gate is changed or accepted.

### Web AI fenced-code display correction — 2026-09-24

A live community request confirmed that code deltas reached the authenticated
stream, but the browser view had only a plain-text append path. The 32-token test
ceiling also commonly stopped a response before its closing Markdown fence. The
Web AI renderer now recognizes complete and still-open fenced code blocks while
streaming, labels their declared language, keeps long lines scrollable and adds
a Copy control. It is deliberately not a general Markdown/HTML interpreter:
all model output remains assigned through DOM `textContent`, including content
that resembles script markup.

The focused JavaScript regression covers ordinary prose, complete Python,
truncated Rust and inert script-like code. JavaScript syntax, Python syntax,
Rust formatting and diff whitespace pass locally. The full `scripts/check.sh`
baseline also passes, including locked workspace tests, strict lint, the
controlled multi-process decision workflow, peer discovery/storage/runtime
checks, and the authenticated loopback Web AI gate.

Clean source **d08bb6a** produced package **0.2.0~public7**, SHA-256
`acbe01948b59844bda31236fd261d32019238f174cccf6a60f8e2561efd413a5`,
and review bundle
`dist/dainet-linux-amd64-0.2.0-public7-candidate.tar.gz`, SHA-256
`ca9bafecb3c17f67b5641c9c20e2d12efbe3bbe4455b8e6e478b69aa55a71f28`.
The extracted-package workflow passed. Both checksum records were signed and
verified with founder development fingerprint
`7E600AE57A0CC30C7427BC0B27FDD5C653C7F8F0`; this remains same-host development
custody, not P16 production custody.

Retained VM1 upgraded from public6 to the exact public7 package with its
operator conffile, identity, model cache and peer state preserved. The packaged
node and runtime services are active, with two connected peers, one compute peer
and sharing enabled. The host tunnel served `response.js` byte-for-byte from the
new daemon. A real headless-browser session then opened the authenticated Web AI
page, ran the installed SmolLM2 model locally, and observed one `python` code
block containing `def print_hello()` after a completed streamed response. This
is local installed engineering evidence; the fix does not change or accept any
external public-network gate.

### Local Web AI and installable public-testing release work — 2026-09-24

The source candidate adds a responsive browser Use AI workspace served directly
by the node's loopback-only gateway. It has no hosted service or third-party web
dependency, uses the existing authenticated OpenAI-compatible streaming path,
shows model and peer state, supports cancellation and elapsed-time feedback, and
requires a privacy/budget confirmation before community or automatic execution.
The GTK desktop launches it through a fixed management allowlist with independent
loopback URL validation. New package configurations enable `127.0.0.1:8123`;
existing conffiles remain operator-owned and are not silently replaced.

The full local `scripts/check.sh` baseline passed: locked workspace build and
tests, strict all-target Clippy, controlled decision workflow, identity,
TCP/QUIC discovery, storage, runtime-configuration and real management/daemon
integration. The management gate exercised the actual loopback page, restrictive
headers, unauthenticated rejection, authenticated status and desktop launch URL.
Python/JavaScript syntax and diff-whitespace checks passed. Desktop and mobile
headless renders were inspected locally; this is a visual engineering check, not
human accessibility or external acceptance.

Clean source **550c409** produced package **0.2.0~public6**, SHA-256
`82467702565be63251e1359fbe938c9bfc34a9909723b01fefafd8247b958ced`.
The extracted-package gate passed the included desktop Python payload, exact
static binaries/operator tools and controlled multi-process decision workflow.
The review bundle is
`dist/dainet-linux-amd64-0.2.0-public6-candidate.tar.gz`, SHA-256
`54b0c05ae51490b4a610b1f9fd9e67a02554a5a90463d98f0517ef5c588e38e3`.
Package and bundle checksum records were signed and locally verified with founder
development fingerprint `7E600AE57A0CC30C7427BC0B27FDD5C653C7F8F0`. That same-host key is not
production custody and does not close P16.

The exact package upgraded retained VM1 from `0.2.0~public5vm2`. Its node
identity, operator config and model/cache state were preserved; the missing
declared GTK/Polkit dependencies were installed from Ubuntu 24.04 repositories,
and the existing conffile was explicitly retained. Because upgrades correctly do
not replace conffiles, the loopback gateway was then added with a recoverable
pre-edit backup. Both services returned active and the node reconnected to its
two controlled peers. A host-local SSH loopback tunnel exposes only VM1's loopback
web port to the retained desktop client; it is not a public ingress path or
runtime dependency for normal installations.

The installed web gateway returned the compiled page and authenticated status
showing two connected peers, one compute peer and 32 provisional test credits.
It streamed a real two-token SmolLM2 community request (`cbb3aca665c4abbd9ce1e4aa1e57cd55`)
to completion with an acknowledged two-unit signed receipt. A reciprocal real
18-token request paid VM1 and restored its available test balance to 32. A live
1440x960 render showed the authorized online state. These are controlled local
host/VM checks, not a supported-OS clean-install matrix, independent operator,
Internet, production or external acceptance evidence. Public reachability,
independent operators, production signing custody, external security review and
observation remain pending.

### Controlled physical-host plus two-VM resource-sharing gate — 2026-09-23

A new repeatable harness uses the physical Linux host as one DAInet peer and two
separate KVM-backed Ubuntu VMs as compute peers. It installs the checksum-signed
node package and hash-locked offline Python runtime in each clean VM, creates
three distinct node identities, applies an explicit private allowlist and
two-validator registry quorum, and connects the guests through local QEMU port
forwarding without changing the installed public node or Astrill VPN.

The retained run at `.build/three-peer-host-vms/20260923-100554/evidence.json`
passed authenticated three-peer discovery. Both VM validators transferred and
independently executed the new exact SmolLM2 network-validation suite. VM1 then
requested community execution specifically from VM2; the real pinned 135M model
returned `Clear, sunny,` and produced an acknowledged signed work receipt. A
separate admitted reference pipeline was reduced to stage 1 on VM1 and stage 2
on VM2; hybrid local/remote execution returned `world world`, proving partial
model storage and execution only for a manifest with explicit stage boundaries.
SmolLM2 itself remains whole-model-only and was not represented as arbitrarily
sharded.

The successful peers remain running for local inspection as Docker-hosted QEMU
processes `dainet-three-peer-20260923-100554-vm1` and `...-vm2`, plus the
unprivileged host daemon recorded in the evidence file. VM package
`0.2.0~public5vm2` was signed by the same-host founder development key and is not
a production release signature. Its build was made from the working tree atop
`60932c0`, so it is controlled development evidence rather than a clean release
artifact. The system-installed host package remains `0.2.0~public4`; the test
host peer uses the newly built static binaries and isolated `.build` state.

The first subsequent baseline attempt exhausted the development filesystem while
creating fresh debug metadata. The isolated host test daemon stopped on SQLite's
`database is full` error; both VM peers stayed online. Four disposable failed-run
overlays created during this task were deleted, restoring about 12 GiB. The same
retained host identity/state was restarted as the user unit
`dainet-three-peer-host.service`, became healthy with zero restarts, and
reconnected to both signed compute peers. No installed service, validator
journal, successful VM disk, identity, or accepted evidence was deleted or reset.

The full local `scripts/check.sh` baseline passed after the controlled VM run:
locked workspace build and tests, strict all-target Clippy, controlled
multi-process decision workflow, version commands, and the identity, discovery,
store, runtime, trained-model rejection and management integration gates. Python
compilation and diff whitespace checks also passed. These same-host VMs are not
independent operators or public Internet peers and do not close P07 or P14–P18,
security review, observation, production custody, public reachability, or the
existing finality-journal longevity blocker.

A follow-up desktop usability correction auto-connects the node manager at
launch and gives inference its own selectable status line and active spinner.
Pre-submit failures such as an empty prompt, an unavailable model, another
operation in progress, or a community credit ceiling below the requested token
ceiling are now reported on that page instead of only in the window footer.
The retained live three-peer node passed an actual GTK auto-connect and visible
budget-validation check without creating a job, and the focused inference
accessibility/resource suite passed against an actual daemon. The exact desktop
transport then completed a three-token SmolLM2 community request in 17.9 seconds
with output `I'm ready` and an acknowledged three-unit receipt. A subsequent
live GTK community request visibly advanced through the active spinner and
elapsed-time states, completed with output `I'm`, and produced an acknowledged
two-unit receipt. The broader
`tests/desktop-smoke.py` source check was not run on this host because `Xvfb` is
not installed; its new focused assertion remains pending that environment. This
local desktop convenience and same-host test transport are engineering setup,
not public-network or independent-operator evidence.

The retained lab later exposed two stored roots in hash order, causing the Use
AI page to default to the split untrained pipeline fixture rather than SmolLM2.
Whole-model community job `32e606112f99cb94b8152d4a281cef1c` therefore failed
when the selected provider correctly found only its stage-2 artifact; it charged
zero credits and left all three peers healthy. The desktop now accepts a
validated preferred stored-model root, and the local lab launcher pins the
admitted SmolLM2 root without removing the pipeline fixture or changing network
identity. A live GTK check confirmed the preferred selection, and the exact
desktop transport then completed a 17-token SmolLM2 community request in about
50 seconds with an acknowledged 17-unit receipt. A reciprocal real workload
restored the desktop requester to 32 available test credits. Python compilation,
the inference accessibility/resource suite, the real peer/job operations suite,
and diff whitespace checks passed. This remains controlled local evidence.

### Automatic direct-path and relay fallback source increment — 2026-09-22

Public-mode nodes now attempt automatic UPnP port mappings, retain AutoNAT
reachability classification, use DCUtR hole punching, and keep bounded circuit
relay reservations as the fallback when direct ingress is unavailable. Failed
static relay listeners are retried on a bounded maintenance interval. Signed
short-lived capability records prefer confirmed external addresses and active
relay addresses rather than publishing wildcard listeners; management control
schema 10 reports reachability, external and relay addresses, UPnP state, relay
state, and whether each peer path is direct, relayed, mixed, or disconnected.
Private-mode behavior remains unchanged.

The full local `scripts/check.sh` gate passed with incremental compilation and
debug symbols disabled to fit the development host: locked workspace build and
tests, strict all-target Clippy, controlled multi-process decisions, version
commands, and identity/discovery TCP+QUIC/store/runtime/management smoke gates.
The focused P2P suite has eight passing tests, including address selection and
connection-path state. These are local source-development checks only. No
unrelated Internet host has yet demonstrated UPnP mapping, NAT traversal, relay
reservation, VPN-to-non-VPN continuity, or fresh-node bootstrap against this
increment. P07, P14, P17, independent operators, production custody, security
review, and the observation period remain pending. At least one profile-pinned
bootstrap or relay must be reachable for a completely fresh node to enter the
DHT; those peers are participant roles, not a centralized authority.

Clean source commit `35dfc6fc323823565fc7f7ec66d5ed85f03d200b`
produced static Rust 1.85.1 MUSL binaries and candidate package
`dist/dainet_0.2.0~public5_amd64.deb`, SHA-256
`a23426c4f32001dd3b93206e58b16761ec19a7bbb55ec666f07c0ce681ccccf6`.
Its build metadata reports `dirty: false`; the extracted desktop/operator
package passed permission checks, Python byte-compilation, exact binary checks,
and the controlled multi-process accept/reject/adjudication workflow. The
checksum has a verified signature from same-host founder key
`7E600AE57A0CC30C7427BC0B27FDD5C653C7F8F0`, not P16 production custody.

The four founder containers were rebuilt from those exact binaries and safely
recreated without changing the active Astrill tunnel. All four became healthy,
reconnected over authenticated direct paths with fresh signed records, and
converged at CometBFT height 13036 with `catching_up=false`. In this same-host
environment every peer reported AutoNAT `unknown`, UPnP `unavailable`, no active
relay address and relay state `connecting`; therefore this is negative local
environment evidence, not successful NAT traversal or public reachability. The
host package remains `0.2.0~public4`, active with zero service restarts, because
the local Polkit administrator prompt for the verified public5 offline upgrade
was not completed; no partial host installation occurred and its configuration
hash remained unchanged.

The same post-restart audit also found an independent pre-existing longevity
blocker: every founder validator's durable light-client journal has retained its
maximum 4,096 adjacent headers and stops at proof-header height 4,438 with
`trust journal capacity; preserve history`. Consensus and authenticated peer
transport continue, but the last finalized application snapshot is stale and
funding/settlement correctly fail closed. No journal was deleted, truncated or
reset. A reviewed bounded compaction/checkpoint-continuation design and migration
is required before this network can support unattended operation; merely raising
the limit would defer rather than fix the problem. This blocks production
readiness even though it is separate from the VPN/NAT connectivity increment.

### Founder-operated peer seed deployed locally — 2026-09-22

A one-host founder seed is running in four Docker containers beside the
installed host node. It has no required HTTP or hosted coordinator: the
installed node is connected directly to all four peers over authenticated
libp2p, finality queries use `/dainet/finality/1`, and CometBFT RPC remains on
numeric loopback addresses. All four validators were observed at height 879,
with `catching_up=false`; the four containers were healthy and the installed
service had zero restarts. This is live local operational evidence, not hosted CI
or independent/public reachability evidence.

The active immutable schema-2 profile fingerprint is
`5ad719a3c73793766ea3e2a07bd267068e7a45c8d646821a394f53a9beb84761`.
Its detached Ed25519 OpenPGP signature verifies under founder key
`7E600AE57A0CC30C7427BC0B27FDD5C653C7F8F0`. The key remains in same-host
founder custody and is not a P16 production signing authority. The profile pins
chain `dainet-5b68c33d2b51607e910b5b5bd92006c37baca6a7`, application genesis
`5b68c33d2b51607e910b5b5bd92006c37baca6a79c57db241b8bd4d73f5ed75f`,
checkpoint height 343 and checkpoint
`c75bfdd7d6867d3f97a984166b00b636e0a80c283b2ce75539fcdb983f675d42`.
The activated work-policy commitment is
`92065100643e1289cb35df994e04a8e63f1c9c87e9536111d1c6d1aa4b11d769`
and the three-of-four registry policy is
`blake3:6c9255a85cccee0f4f07bda7b132737144c569a865405db3f51ae094414eb8cb`.
The local account's profile-bound finalized snapshot reported 1,000,000
available units, an enabled policy, and a fresh age of zero seconds. The display
snapshot remains deliberately non-spend-authoritative; the funding boundary
must obtain its own fresh proof.

The signed profile contains four bootstrap/finality peer identities and two
relay addresses at the declared public IPv4 address, plus LAN bootstrap variants.
All four identities are distinct but share one machine and operator. The public
address is only an ingress commitment: reachability from an unrelated Internet
host, firewall/NAT/VPN forwarding, independent operators, security review,
production key custody, the observation window and P14–P18 acceptance are still
pending. The same-host deployment must therefore be described as a founder seed
or production-mode candidate, never an accepted production network.

An Astrill ingress check on 2026-09-22 kept the owner's required always-on VPN
connected. WireGuard egress and both split-default routes were active, and an
independent DNS reflector reported the profile-pinned IPv4 `5.42.206.34`.
Astrill manual port forwarding was enabled and assigned shared-IP port `51173`;
after the required reconnect, a temporary TCP listener was bound on that port.
A full external TCP scan of all 65,535 ports nevertheless reported no open or
filtered ports. The temporary listener was then removed. The four DAInet peer
listeners on `30401`–`30404` therefore remain externally unverified/unreachable
through this tunnel. Astrill's published forwarding procedure requires its
OpenVPN mode, while the installed Linux client exposes OpenWeb, StealthVPN and
WireGuard; changing away from the active tunnel would disconnect the owner's
required connection and was not authorized. No profile address, fingerprint,
trust state or firewall rule was changed. Closing public ingress still requires
a forwarding-capable dedicated/private address, a separately reachable public
relay/bootstrap, or an explicitly authorized maintenance window to validate a
different Astrill protocol. This is local operational evidence, not P07/P14
acceptance.

Provisioning is reproducible through `scripts/provision-founder-network.py` and
`deploy/founder-network/`; private keys and mutable state stay in an ignored
mode-0700 directory. `scripts/apply-founder-profile.py` verifies the detached
signature and the profile pin, rewrites configs atomically, and never resets the
durable verifier. Historical application states are reconstructed from the
append-only journal so a new client can advance from the immutable checkpoint
after validator restart.

The post-public1 source increment implements P045/P046's peer-only production
finality path. Profile schema 2 rejects every HTTP(S) finality source, pins two to
eight distinct Ed25519 query identities, and requires a bootstrap multiaddress for
each. `/dainet/finality/1` is a separate Noise-authenticated libp2p
request/response protocol with bounded canonical Protobuf frames, deadlines,
queues, workers and shared peer rate limits. Pinned validator peers build bounded
bundles from numeric-loopback CometBFT RPC; clients retain two-witness agreement,
durable light-client verification and application-proof validation. The focused
profile tests and a real two-node authenticated request/response test pass
locally. `scripts/check.sh` also passes in full: locked workspace build/tests,
strict all-target Clippy, controlled multi-process decisions, version commands
and the identity/discovery TCP+QUIC/store/runtime/management smoke gates. These
are local development checks, not hosted CI or external evidence. Package and
installed-upgrade evidence for this increment is recorded below. The
frozen public1 candidate predates P046 and is superseded for peer-only production.
At the time of the public2 check no public profile/genesis or deployed peer had
been created; the founder seed above is the later, explicitly bounded deployment.

Clean source commit `5e5c3009fae8becaa1b5163b8eaa32c90d2aa023` produced the
unsigned local candidate `dist/dainet_0.2.0~public2_amd64.deb`, SHA-256
`be466b8da9fa332b8900c5072a0e832a12a35dbe712510af9e6916f1dd714d4a`.
Its build metadata reports `dirty: false`, Rust 1.85.1 and the musl target. The
exact extracted package passed `test-packaged-public-candidate.py`, including the
controlled multi-process decision workflow. It was then verified with a newly
generated one-day disposable local test key and upgraded on the development
Ubuntu host from `0.2.0~desktop19` through the offline hardened installer.
Debian retained the modified private conffile; its hash and the protected node
identity hash were unchanged. The service stopped cleanly, restarted with zero
restart attempts and reported healthy through the service account. The installed
GTK launcher remained live for an eight-second display smoke and was then
terminated; the daemon was left active. The node database changed only across
the expected stop/start audit boundary. This is one local in-place candidate
upgrade, not a clean-host matrix, production signature, public-network test or
external acceptance evidence.

The installed host was subsequently upgraded to locally signed development
package `0.2.0~public3`, SHA-256
`508c43f6dcbb999f15b6019d4b9d72bf9ba782cc01fb8803d844019b72896d5a`,
before joining the founder seed. Its signature uses the same founder key noted
above, not separated production release custody. The package build records a
dirty source tree and is operational development evidence only; it is not the
clean release candidate.

The founder-seed implementation was frozen at clean source commit
`3e30f397df2abbee392b2ce9923cdbefd6c871c1`. The full local `scripts/check.sh`
gate passed immediately before the commit. Static workspace binaries were then
rebuilt from that exact clean revision with Rust 1.85.1 for
`x86_64-unknown-linux-musl`. Package `0.2.0~public4`, SHA-256
`93dd74203dadbeb2d0556b24d05ee0febf45b1c1eaf9812dedd543e5751d0cc2`,
reports `dirty: false`; its extracted operator tools passed the controlled
multi-process accept/reject/adjudication gate. The package checksum has a
verified signature from the same local founder key. This remains candidate
signing, not P16 production custody.

The hardened offline installer upgraded the host from public3 to public4 while
preserving byte-identical production configuration and node-identity hashes.
After upgrading and rebuilding/restarting the four-node image, all containers
were healthy, all validators were converged at height 1284 with
`catching_up=false`, the host service was active with zero restarts, and the host
again had four connected peers with fresh signed records. A fresh finalized
snapshot reported the expected profile, enabled policy and 1,000,000 available
units. These exact-host checks do not close clean-host installation, independent
operator, Internet ingress, observation, external review or production-custody
gates.

Main was repaired at source commit `4a9442f`: the duplicate
`dainet-public-application` dependency was removed, the existing bounded
loopback consensus client was exported, and strict lint-only findings were fixed
without suppressions. In the pinned Rust 1.85.1 container,
`cargo fmt --all -- --check`, workspace build/test, strict all-target Clippy and
`scripts/check.sh` pass. This is local source evidence, not hosted CI evidence.

The earlier increment added a dormant `production` profile/configuration/P2P mode.
It requires an explicit `production_enabled` switch, cannot masquerade as either
testnet mode, and bound two to eight distinct HTTPS finality/query sources into
the pinned profile fingerprint. Private behavior is unchanged and no balance is
migrated. Focused API/P2P tests, workspace tests and strict Clippy pass locally.
Daemon-operated finality retrieval now uses the pinned checkpoint, bounded
no-redirect source requests, two-source header agreement, the durable verifier,
application-proof checks and atomic owner-only snapshots. Management exposes
finalized/stale/unavailable/conflict without treating the snapshot as spendable.
At source commit `0b169b5`, the full locked workspace tests, build, strict
all-target Clippy and `scripts/check.sh` pass in the pinned Rust 1.85.1 container.
This is historical local development evidence only; P046 supersedes its
production transport while retaining schema 1 for non-production compatibility.
The validator-side `dainet-finality-source` now keeps CometBFT/ABCI loopback-only,
serves bounded light blocks and retained application proofs, and is packaged as
an optional operator tool. Profiles additionally pin reservation genesis and work
policy. The daemon's local `public_fund` boundary re-fetches finality, verifies
the account/assignment/active policy, validates existing settlement rules and
balance, then atomically reserves the payer sequence before signing. It now
submits only through configured numeric loopback CometBFT RPC, verifies the
returned transaction hash, and durably distinguishes submitted, pending, included
and proof-finalized state. Focused tests and strict Clippy pass. Normal desktop
funding construction, governed provider completion/evidence publication and the
full local multi-process review/adjudication E2E remain active source gates;
production activation and P07–P18
external acceptance remain incomplete.
The existing libp2p request-response channel now accepts seven bounded public
settlement artifact operations. Signed canonical envelopes bind network, profile,
intent and authenticated peer, then enter a durable bounded replay-protected inbox
atomically. Transport admission itself is not a review or settlement decision.
Quorum aggregation and submission are now daemon-operated for independently
received review and adjudication fragments. The shared settlement-library path
requires fresh finalized reservation state, exact funded starts, authorized
distinct committee members, matching verdicts and valid signatures before it can
construct the existing review/adjudication operation.
Finalized closed reservations are now pruned from the 64-entry watch set, while
missing/unproven reservations are retained. Structured management status includes
the durable settlement-inbox count.
Settlement artifacts and finality watches now bind payer and intent, allowing
non-payer role nodes to retrieve the correct finalized reservation while proving
their own account separately. The query source cannot assert payer authority; the
reservation proof verifier remains authoritative.
The daemon now uses the existing durable finality signer to create and submit
funded reviewer/adjudicator starts for the local assigned identity. Starts require
fresh witnessed state and enabled, unpaused contribution, and independent work is
not launched until the start is observed in finalized reservation state.
The owner-only `public send` path now provides bounded outbound delivery without
exposing the node key: the daemon requires fresh finalized reservation state,
the correct local artifact role and a funded participant destination, then checks
the peer's durable-inbox acknowledgment. Exact retries reuse one durably cached
five-minute envelope, sequence, nonce and inbox entry; distinct payloads remain
visible as possible equivocation. Focused scheduler and daemon role/recipient
checks pass locally.
Evidence-reference version 2 now carries a bounded canonical prompt/transcript
bundle authenticated by the provider transport identity. The daemon reconstructs
the exact funded job and provider result, invokes the existing pinned isolated
reference adapter only after the local funded start is finalized, and signs either
agreement or a commitment-bound completed mismatch. Runtime/setup failure signs
nothing; a durable pre-handoff tombstone prevents automatic failure/crash reruns.
Each local vote is durable before delivery and bound to its exact role
start, so restart cannot silently recompute or replace it. The new packaged
`dainet-reference-evidence` tool creates the provider artifact; distribution is
still an explicit provider operation. Focused protocol, reference-execution,
scheduler and daemon tests plus strict affected-target Clippy pass locally. Raw
prompts are visible to committee operators and their local inbox storage; evidence
egress is restricted to the active review/adjudication phase. Fragment selection
now validates and deduplicates each voter within an exact-decision group, so an
extra malformed/conflicting minority fragment cannot poison an otherwise valid
quorum; simultaneous distinct valid quorums fail closed. Management exposes
attempt/completion counts without treating them as settlement evidence. This
does not accept P02/P12 or any public deployment gate.
The complete local `scripts/check.sh` baseline then passed the locked workspace
build/tests, formatting, strict all-target Clippy, version commands, identity,
TCP/QUIC discovery, storage, runtime-configuration and management gates with the
inline-evidence/vote path present. The subsequent one-shot pre-runtime tombstone
hardening passed its focused scheduler/daemon tests and strict affected-target
Clippy. Phase-scoped evidence egress, per-fragment validation, provider-start
nonce binding and Byzantine-noise-resistant quorum selection then passed focused
settlement/daemon tests, strict affected-target Clippy and the management smoke
gate. These are local engineering checks, not hosted CI or public acceptance.
On 2026-09-21, a complete local `scripts/check.sh` run passed locked workspace
build/tests, formatting, strict all-target Clippy, version commands, identity,
TCP/QUIC discovery, storage, runtime-configuration and management gates. Final
CLI no-follow/bounded-read and restart-durable outbox hardening then passed the
focused scheduler/daemon tests plus strict affected-target Clippy. The first
baseline attempt completed its workspace tests but ran out of host disk during Clippy; only
regenerable Cargo target directories were cleaned before the successful unchanged
rerun. This is local source evidence, not hosted CI, Internet-operation or external
acceptance evidence.
The governed provider path now owns start preparation/signing, exact-start
finality wait, one-use installed runtime execution, canonical event capture,
fresh-proof result signing and result submission. The matching evidence artifact
is staged durably before submission and is distributed automatically only after
the same unique result is witnessed in finalized state. Exact acknowledged
deliveries survive restart; missing recipients remain retryable, reviewer and
adjudicator disclosure stays phase-scoped, and pause does not strand evidence for
already completed work. The manual `public complete` command remains a checked
recovery path. Focused scheduler, protocol, settlement, reference-execution and
daemon tests plus strict affected-target Clippy pass locally.

The desktop Credits page now supports bounded unsigned public-funding import,
fresh read-only preview, explicit confirmation and submission through the fixed
helper/management allowlist. The preview validates v2 assignment/role/deadline
and charge terms against finalized sequence/balance and the profile-pinned
reservation genesis, then shows exact reservation, maximum debit, verification
and committee prompt-disclosure terms. Balance admission uses the exact role-cap
sum the atomic ledger reserves; a higher signed maximum-debit ceiling is displayed
but is not falsely treated as an additional reservation. Confirmation
binds intent/debit and is revalidated before the existing proof-bound daemon
signer; cached display state grants no authority. Python syntax and focused helper
boundary checks pass locally. The installed Ubuntu 22.04, Ubuntu 24.04 and Debian
12 GTK exercises now start the shipped daemon with a generated and pinned
invited-testnet profile and deliberately unavailable loopback finality witnesses.
They verify the exact public-candidate label, unavailable balance and disabled funding action with marker
`DESKTOP_INSTALLED_PUBLIC_PROFILE_FAIL_CLOSED_FUNDING_GATE_PASS`. This is a
fail-closed installed boundary, not a successful funding transaction or P04/P12
acceptance.
The existing real-daemon GTK smoke harness now also passes
`DESKTOP_PUBLIC_FUNDING_HELPER_BOUNDARY_GATE_PASS` and
`DESKTOP_PUBLIC_FUNDING_FINALITY_DISPLAY_GATE_PASS`: malformed/unconfirmed helper
requests reject, and the funding button enables only for a finalized public-account
view. The display check injects a local UI fixture after connecting to the real
private daemon; it does not sign funding. The installed public-profile check above
separately verifies the unavailable-finality boundary.
The operator aggregation commands now call the daemon's authoritative funded
fragment validator with an explicit state height and bounded canonical no-follow
inputs. A new controlled workflow runs fresh reviewer/adjudicator signer processes
through the shipped aggregators and transaction builders. It passes accepted and
rejected review, challenged rejection adjudication, journal reopen, provider
equivocation/refund and malformed/minority/mixed-verdict rejection. Command:
`./scripts/test-controlled-decisions.sh`; marker:
`CONTROLLED_MULTIPROCESS_ACCEPT_REJECT_ADJUDICATION_RESTART_EQUIVOCATION_PASS`.
This is local cryptographic/application evidence and performs no ML inference,
consensus-finality proof or independent-operator work. The separate installed
runtime and daemon checks remain complementary; no P02/P12 or external gate is
accepted by this run.
The complete local `scripts/check.sh` baseline then passed locked workspace build
and tests, formatting, strict all-target Clippy, the controlled decision workflow,
version commands, identity, TCP/QUIC discovery, storage, runtime-configuration and
management gates. `scripts/release-check.py`, Python compilation, shell syntax and
diff hygiene also pass. Release signing/verification mechanics passed with a fresh
disposable primary key plus signing subkey and exact primary-fingerprint pinning;
that key was deleted and is not production custody or P16 evidence.
A pre-freeze `0.2.0~public1` desktop/operator package was built with the pinned
Rust 1.85.1 musl container after regenerating lock-bound third-party notices. Its
checksum, build metadata, normalized permissions, desktop Python and exact
packaged/release binary hashes passed. The controlled decision workflow also
passed using the operator binaries extracted from that exact package, with marker
`PACKAGED_PUBLIC_OPERATOR_CONTROLLED_WORKFLOW_PASS`. That package was deliberately
recorded as dirty and unsigned and was superseded by the clean freeze below.
The provisioned `dainet-vm-test:bookworm` runner supplies the required QEMU and
cloud-image tools. The exact rebuilt package passed clean KVM lifecycles on Ubuntu
22.04, Ubuntu 24.04 and Debian 12: corrupt-package rejection, fresh unprivileged
systemd installation, installed GTK/accessibility, the pinned public-profile
fail-closed funding display, private TCP/QUIC, state and identity-preserving
upgrade, abrupt restart, uninstall preservation and confirmed purge. Retained logs
are `.build/P05-public1-jammy-installer.log`,
`.build/P05-public1-noble-rebuilt-installer.log` and
`.build/P05-public1-bookworm-installer.log`. A separate deep Ubuntu 24.04 run on
the same rebuilt bytes passed installed runtime setup/retry/repair, trained-model
activation/inference/cancellation, real controlled CometBFT finality/partition/
restart scenarios and signed ordered funded reference execution. Its log is
`.build/P02-public1-noble-deep-installed.log`; exported bounded evidence is
`.build/reference-execution-vm-evidence-1790013821033446328`. These are controlled
local KVM checks. They do not establish independent operators, a deployed public
profile, production signing custody or any P07–P18 acceptance.

The locally reviewed source was then frozen at commit
`d988f46b7dcb0d2055d62834edfc38747f18b0af` and pushed without changing remote
`main` as branch `release/public-v1-candidate-d988f46`. The exact-commit build
metadata reports `dirty: false`. Package `0.2.0~public1` has SHA-256
`8a3cef2fd830381ad15d2db094c1ed4a246feb8daeb2c880bd722c9f0fcf4d06`; its
upgrade fixture has SHA-256
`f41a308744e51d8a94b7d844449f110b00cc0c4b9af26523362cfa3b524385ae`.
The extracted-package controlled workflow passed again. Exact-package clean KVM
lifecycles passed on Ubuntu 22.04, Ubuntu 24.04 and Debian 12; retained logs are
`.build/P05-public1-clean-jammy-installer.log`,
`.build/P05-public1-clean-noble-installer.log` and
`.build/P05-public1-clean-bookworm-installer.log`. The deep Ubuntu 24.04 run also
passed again; its log is `.build/P02-public1-clean-noble-deep-installed.log` and
its bounded exported evidence is
`.build/reference-execution-vm-evidence-1790016530108498293`. That evidence
explicitly records `public_network_evidence: false` and
`independent_operator_evidence: false`. `dist/public1-release-candidate.json`
binds the source archive, package, checksum, SBOM and build-metadata hashes;
`dist/public1-deployment-inputs.required.json` records the externally controlled
profile/genesis, infrastructure, custody and operator inputs still absent. A
one-day VM-only signing secret was deleted after these installer runs. No
production signature, deployable profile, application genesis, public
infrastructure or independent acceptance is claimed.
Earlier, at source commit `ca7fbe0`, locked workspace build/tests, strict all-target
Clippy and `scripts/check.sh` pass locally with Rust 1.85.1. The first clean build
attempt was interrupted by a full host filesystem and one crates.io timeout;
regenerable local build artifacts were cleared, the locked dependency fetch was
retried unchanged, and every check then passed. This is local source evidence,
not CI, Internet-testnet or external acceptance evidence.

`dainet-profile-generate` now validates through the same `NetworkProfile` code as
daemon startup and atomically emits deterministic `network-profile.json` plus its
BLAKE3 fingerprint file. The packaged operator-tools option includes it. The
checked-in example intentionally uses `.invalid` endpoints and placeholder peer
IDs; it is not a deployable or trusted profile.

The profile now also pins the chain ID derived from application genesis,
checkpoint height, trust period and maximum header age. This closes the
configuration ambiguity that otherwise forced a daemon finality client to learn
trust parameters from a query source. Daemon retrieval, proof orchestration and
the funded lifecycle are now source-integrated; deployment against independently
operated sources remains an external gate.

- [x] P01 — Contract and repository/environment inspection.
- [ ] P02 — Owner selected open contribution with community-approved validators on 2026-09-13; this membership choice is resolved. [Trust/settlement interfaces and assumptions](public/TRUST_AND_SETTLEMENT_DESIGN.md), [draft executable governance rules](public/GOVERNANCE_APPLICATION.md) and [useful-service credit policy](public/CREDIT_POLICY.md) are documented. Governance, finality, funded provider/review/adjudication and dispute lifecycle are source-integrated and pass controlled checks; launch/sponsor parameters, independent operation and acceptance evidence remain incomplete.
- [ ] P03 — Stable local management API.
- [ ] P04 — Native Linux desktop application.
- [ ] P05 — Unified tested Linux installer.
- [ ] P06 — Useful trained-model catalog and hardware verification.
- [ ] P07 — Public Internet/NAT/relay networking.
- [ ] P08 — Public ingress and execution hardening.
- [ ] P09 — Permissionless participation and Sybil resistance.
- [ ] P10 — Public model admission/catalog/revocation.
- [ ] P11 — Public persistence and churn repair.
- [ ] P12 — Verified rewards, final settlement and disputes.
- [ ] P13 — Reputation and governance.
- [ ] P14 — Independently operated invited Internet testnet.
- [ ] P15 — Permissionless testnet and sustained observation.
- [ ] P16 — Independent security review and production release controls.
- [ ] P17 — Actual public deployment.
- [ ] P18 — End-user public-network acceptance.

The requested repository-controlled workflow is source-complete: daemon-owned
provider execution and finality-gated evidence publication, automatic funded
review/adjudication orchestration, authoritative multi-process accept/reject/
challenge aggregation and proof-bound desktop funding confirmation are implemented.
The exact candidate tools, installed fail-closed public desktop boundary and the
separate installed trained/funded reference path have controlled local evidence.
The next release step is a clean reviewed commit and frozen invited-testnet package,
profile and genesis for P14. A successful installed transaction through the new
daemon-owned public path must use that controlled profile/finality environment and
must not be inferred from the fail-closed UI test or the earlier installed reference
fixture. Independent Internet operators, public infrastructure, security review,
observation, production signing custody, deployment and fresh-user acceptance
remain external P07–P18 work and cannot be manufactured from this checkout.
The reviewed GPU
resource/runtime profile remains a separate P06 source track; public launch may
continue to use the supported CPU reference workload. Production launch parameters,
sponsor/newcomer policy activation and external multi-operator validation remain
unfinished.
Controlled tests do not accept public gates.

Owner clarification on 2026-09-22 requires a peer-operated production topology
with no mandatory project server or central service. P045 records the boundary:
bootstrap, relay, validator and finality-query functions are independent peer
roles, while monitoring is operator-local. A public network still needs actual
reachable peer identities/addresses and a live independent validator quorum;
none were invented from the development checkout.

External dependencies: a real independently operated peer set and verified profile,
including at least three bootstrap peers, two relay peers, independent
validators/contributors across residential networks, independent reviewers, and
the P15 30-day/20-host/three-region observation. These peers need not use a
project server or cloud provider. Actual local NVIDIA GTX 1650 Ti hardware (4 GiB,
driver 595.84) is now detected, so isolated GPU validation is locally actionable;
the broader supported hardware matrix remains external. No deployed public peer
endpoints or operator-independence evidence exists in this checkout. Parallel
agents hit a service usage limit after leaving their source changes; root
integration continues.

Desktop15 is bundled with its development signature, notices and evidence at
`dist/dainet-linux-amd64-0.2.0-desktop15-candidate.tar.gz`, SHA-256
`6909bb3deac73f00d65ea9faa5cb4826e753617ddd9726511b7344b7bd27479d`.
Package source is e3c2f9eea2d9d99abf7cabe110273d08e80fc83a; bundled documentation
is from abd9dff. Desktop14 was rehashed unchanged. This checkpoint remains a
private candidate and does not enable public credit settlement or joining.

## Focused production work: offline installation and atomic funding

The authorized host install upgraded the private node to Desktop19 and opened the
GUI. Configuration/data were preserved and the service runs as `dainet`. This
operator-requested installation is distinct from development experiments.

The newly corrected installer passes fresh install, **offline upgrade**, GTK,
state preservation and uninstall/purge in all three baseline Linux VMs using the
unchanged Desktop19 packages. Evidence: [P05 offline upgrade regression](public/evidence/P05-offline-upgrade-regression.log).
Old bundles remain unchanged; the fix is in installer source for the next release.

[Atomic reference funding](public/REFERENCE_FUNDING_IMPLEMENTATION.md) now has a
canonical signed authorization and an isolated finite reservation implementation.
Eight focused tests plus eighteen existing settlement tests and Clippy pass.
This is not integrated public finality, paid verification or a production balance;
P02/P12 remain open. Next dependencies are governed assignment authentication,
durable application integration, role lifecycle and adjudicated earned payments.


## Ordered reference role controls integrated

Reservation rules v2 and governed reference application v3 now order signed provider
starts, result commitments, reviewer starts and payer cancellation. Result publication
requires the matching provider start nonce; reviewers wait for a committed result.
A conflicting provider result is retained separately and blocks new reviewer starts.
Cancellation stops new starts, preserving a started provider's original result deadline.
No control mints credits or pays a claim; unsettled funds still refund at final expiry.

Ordinary policy retirement blocks new funding, while existing funded controls drain
under their original deadlines. A mixed retirement-block test checks routing/results,
replay, cancellation and restart persistence. Old application versions retain their
rules, and old proof clients reject v3's explicit rules-2 commitment.

Affected settlement, application, finality and adapter tests pass. Initial Clippy
reported a range-pattern style issue; the correction passes affected Clippy.
[Evidence](public/evidence/P02-reference-controls-check.log). These are controlled tests;
new-rules live-header client support, runtime grants, paid verified decisions and
disputes remain next. No installed application state or public gate changed.

## Live-header durable reference verification passed

The reference-v2 four-engine scenario now verifies same-height account/reservation/
policy/assignment proofs through the durable client using actual signed headers
from two local node sources. State 34 is authenticated by header 35; stale-time use
rejects and restart reproduces the snapshot. Quorum recovery, replay/overspend
rejection and full deadline refund also pass. [Evidence](public/evidence/P02-reference-live-client.log).

This closes the controlled live-header integration check. It does not establish
independent witnesses, runtime execution authorization, earned payments/disputes
or public readiness. Next: explicit ordered role starts and actual runtime grants,
then funded verified decisions/payment/dispute transitions. External gates remain
unchanged; installed node state was not modified.

## Durable reference client integration verified with synthetic headers

The client now authenticates payer/reservation/assignment/policy proofs against
its verified header, checks freshness and exact object relationships, and preserves
a transactional clock floor. Stale readers, old proofs, foreign context and clock
rollback reject. Seventeen finality tests and Clippy pass.
[Evidence](public/evidence/P02-reference-durable-client-check.log).

This is a read-only observation, not an execution/spending grant. The new test uses
signed synthetic headers plus actual application/SQLite state. Live reference-v2
client verification, ordered role starts, verified earned payments/disputes and
public integration remain incomplete; no acceptance gate is marked complete.

## Reference inclusion-proof boundary implemented

Reference application v2 now commits a bounded account/reservation/policy/assignment
proof index; v1 retains its prior roots. The adapter exposes current committed
proofs through separate reference query paths. Typed verifiers reject wrong scope,
legacy formats, corrupted paths and oversized objects. Existing application,
settlement and adapter checks pass with the added proof scenarios, as does Clippy.

[Proof implementation and evidence](public/GOVERNED_REFERENCE_APPLICATION.md).
Expected roots in these checks are controlled application roots. Durable light-client
integration and actual reference-v2 header verification remain next; no work grant,
earned payment or public acceptance is claimed. Installed operation is unchanged.

## Live governed-reference consensus scenario verified

Four actual pinned CometBFT validators and their separate application processes
pass policy approval, two-validator quorum loss/recovery, finite reservation
replication, replay/overspend rejection, application/validator restart and ordered
refund. Recorded payer balance is 20 → 2 available with 18 reserved → 20 refunded.
[Result and source hashes](public/evidence/P02-reference-live-engine-result.json).

This is a direct controlled developer-container run, added to the workflow for
future runs. No independent operators, Internet partition, model execution, earned
payments or reference client-finality proofs are demonstrated. Disposable keys and
journals were removed. Next: authenticated reference commitments/proofs and durable
client admission, then role execution and verified claim/dispute settlement.

## Reference consensus adapter boundary implemented

The explicit `--reference` ABCI backend now checks its own genesis mode, evaluates
governed reservations and persists only committed state. A new integration check
verifies policy activation, restart replay and rejection of legacy proof queries.
All five adapter tests and Clippy pass. Evidence: [reference ABCI checks](public/evidence/P02-reference-abci-check.log).

This is direct adapter/SQLite evidence, not a live-engine or public-network run.
Reference-specific client proofs, live consensus validation, runtime starts and
verified earned payments remain unfinished. Installed host operation is unchanged.

## Governed policy admission integrated experimentally

Governance v2 now approves/retires exact work-policy commitments through quorum
and delayed activation. A separate reference application admits reservations only
under the active approved assignment, rejects retirement-block funding and preserves
prior refund terms. Its combined state survives journal replay. Legacy combined
versions explicitly reject governance v2; installed private operation is unchanged.

[Implementation and remaining boundaries](public/GOVERNED_REFERENCE_APPLICATION.md).
Fourteen governance tests, eight legacy application tests and four reservation/
journal tests pass, together with lint and affected builds. These are local
application checks, not public consensus or earned-payment evidence. No P02–P18
acceptance checkbox changes.

## Durable reference reservations verified

The separate reservation journal now reuses bounded transactional replay with its
own database identity. Three actual SQLite tests cover restart and single refund,
stale writers, foreign/corrupt state, failed writes and symlinks. Eight existing
application tests and affected consensus/finality/reference builds pass, as does
Clippy. Evidence: [reservation journal checks](public/evidence/P02-reference-reservation-journal.log).

This completes a persistence dependency only. Governed assignments, authenticated
finality proofs, role starts, earned payment/dispute integration and bounded
long-running snapshot/recovery remain open. Installed Desktop19 and private
balances are unchanged. No new public acceptance gate is marked complete.

## Maximum-context GPU resource checks verified

The [480-input/32-step envelope](public/evidence/P06-actual-gpu-max-context-envelope.log)
and [actual 2 GiB host-memory cap](public/evidence/P06-actual-gpu-max-context-2g.log)
both pass. The latter records zero swap, four CPUs and 128 processes; generation
was 3.859 seconds, peak Torch allocated/reserved memory 782,732,800/1,308,622,848
bytes and process RSS 1,779,707,904 bytes. The resource experiment deliberately
continues through EOS and is not a normal API-output or second correctness claim.
Probe containers exit and are removed. No installed node state was changed.

[GPU runtime integration](public/GPU_RUNTIME_INTEGRATION.md) is the next boundary.
Existing broker full-device VRAM rules must remain: allocator fractions alone are
not hard native GPU quotas. Actual installed systemd/device/pause/cleanup evidence
requires a disposable supported GPU host; the current container tests do not replace
it. Source implementation and test preparation remain actionable. P06 stays open.

## Actual isolated GPU comparison verified

[The actual GTX 1650 Ti probe](public/evidence/P06-actual-reference-gpu-probe.log)
passes with hash-verified pinned artifacts and the unchanged CUDA dependency lock.
Both GPU runs match the CPU's eight reference tokens. Maximum absolute logit
difference is `6.103515625e-05`, below the predeclared `0.001` tolerance. Generation
was 1.084 seconds on CPU and 0.803/0.548 seconds on GPU; setup, artifact verification
and transfer are reported separately. Peak PyTorch allocation was 596,947,456 bytes
and reservation 618,659,840 bytes. These omit native/driver allocations and are not
production VRAM isolation evidence or a general speed guarantee.

[Cached preparation and offline installation](public/evidence/P06-gpu-probe-prepare.log)
pass after the preserved initial network timeout. Source at execution: 840031e;
individual source/lock hashes and image ID are in the result. The [image build](public/evidence/P06-gpu-probe-image.log)
and four download logs are retained. The probe ran unprivileged with no network,
read-only mounts, four CPUs, 4 GiB RAM and a 180-second deadline; it mounted no node
identity/configuration/credits. No public work rewards or installed GPU runtime
support were enabled. P06 remains open pending supported runtime/resource integration,
worst-case bounds, supported hardware coverage and public catalog/admission evidence.

## Next funded-verification policy proposal

[The proposed next experimental policy](public/REFERENCE_VERIFICATION_POLICY_VNEXT.md)
defines finite parent budgets, independently assigned review/adjudication roles,
accept/reject fee boundaries, deadlines, cancellation and committee snapshots.
It distinguishes a verified useful decision from proof of fresh physical cycles.
Emergency epoch compromise still needs a concrete transition and independent
review. This is a design proposal, not a new genesis, implemented payment path or
accepted public economics gate.

## Latest verified private bundle

`dist/dainet-linux-amd64-0.2.0-desktop19-candidate.tar.gz` is bundled with the
verified development signature, package metadata, notices and evidence. SHA-256:
`824f82570f9077563ed0666e695fed60ff881cd9588729616dffbb3580b38f5f`.
Package source: `086e721c609dc937d6657547c19332b4177f7dd1` (clean); documentation
snapshot: `cf51b3c`. Desktop15 and Desktop14 archives rehash unchanged. This package
remains a private candidate, with no enabled public profile, GPU adapter or final
public credit service. P02–P18 remain open.

## Desktop19 installed runtime verified; GPU probe preparation

Desktop19's [complete installed reference workflow](public/evidence/P02-desktop19-signed-installed-act.log)
passes with the new inference UI. It records actual model activation at 9.178
seconds in this VM, signed provider start, CPU execution/rerun, bounded refund and
restart. [Guest evidence](public/evidence/P02-desktop19-signed-installed/guest-result.json)
confirms private state preservation and no work rewards. The [three baseline installer/GTK suites](public/evidence/P05-desktop19-installer-vms-act.log)
also pass, including installed inference accessible naming and focus traversal.

An [isolated actual GPU comparison probe](public/GPU_REFERENCE_PROBE.md) is prepared.
Its source compiles and credential scanning passes. The initial pip 24 attempt failed during the PyTorch download; the
[failure log](public/evidence/P06-gpu-probe-initial-download-timeout.log) is retained.
`scripts/prepare-gpu-probe.py` now prepares four independent hash-preserving wheel
groups with pinned pip 25.2, bounded resume attempts and persistent cache, then
installs the original complete CUDA lock offline. Preparation and actual comparison now pass; logs
`.build/gpu-probe-prepare.log` and `.build/gpu-probe-download-{0,1,2,3}.log`. Image build log: `.build/gpu-probe-image.log`.
The subsequent actual GPU comparison passes, as recorded above. The installed adapter
remains CPU-only; no installed GPU compatibility or production isolation gate is accepted.

## Desktop18 actual installed provider signing verified

The [complete installed workflow](public/evidence/P02-desktop18-signed-installed-act.log)
passes in a disposable Ubuntu 24.04 VM: PrivateTmp import, actual trained-model
activation (5.824 seconds), GUI inference/cancellation, provider signing from
witnessed account state, one-use nonce grant, actual CPU execution plus separate
rerun, ordered refunds and restart verification. [Exported evidence](public/evidence/P02-signed-start-installed/guest-result.json)
confirms installed identity/config/private-credit preservation. No earned work
rewards were issued; validators and rerun share a controlled VM, so operator
independence and public verification are not established. Package source: 1ec440f. The [three baseline installer/GTK suites](public/evidence/P05-desktop18-installer-vms-act.log) also pass.
Desktop19, source 086e721, adds inference accessibility and must pass its own
installed gates. Older packages and failed Desktop17 evidence remain unchanged.

## Inference accessibility source check

The inference page now gives model/mode/budget/token/prompt/response controls
accessible names, associates input labels with widgets and supplies distinct
keyboard mnemonics. Tab leaves the multiline prompt instead of inserting a tab.
The [actual GTK/daemon source check](public/evidence/P04-inference-accessibility-source.log)
passes field naming, focus traversal without job submission, and existing resource
review/restart checks. This is a source change after Desktop18's package build;
Desktop18 does not contain it. Installed verification and human screen-reader
assessment remain pending. Resource test flag: `--inference-accessibility`.

The [GPU container preflight](public/evidence/P06-gpu-container-preflight.log)
observed the GTX 1650 Ti with networking disabled, read-only root filesystem,
capabilities dropped and no-new-privileges. This demonstrates device visibility,
not actual GPU inference, resource isolation or a supported hardware profile.

## Desktop17 installed import regression and correction

Desktop17 passes the [three installer/GTK suites](public/evidence/P05-desktop17-installer-vms-act.log),
but [installed runtime execution fails](public/evidence/P04-desktop17-private-tmp-import-failure.log)
before model inference: passing a CLI `/tmp` source path cannot cross the daemon's
systemd PrivateTmp namespace. It is not a verified runtime candidate.
The CLI now stages one chunk (at most 64 MiB) in private shared node state, removes
it on success/error and leaves daemon isolation intact. Abrupt process termination
can leave a bounded staging file; it is never inventory or a credit receipt.
The [full source/transfer checks](public/evidence/P04-namespace-import-source-act.log) pass.
The corrected candidate must pass the actual installed test, now explicitly checking
PrivateTmp and staging cleanup, plus source/transfer and baseline installer gates.

## Bounded local model import implemented

Owner-only store operation 18 now imports one declared chunk per local request,
streams within existing memory/quota limits and synchronizes/verifies before
publication. Network range limits and per-range durability remain unchanged.
The CLI uses this path; model activation errors identify the failed phase.
[Focused security/storage tests](public/evidence/P04-local-chunk-import-focused.log)
and [full source/transfer checks](public/evidence/P04-local-chunk-import-source-act.log)
pass. The [initial FIFO test hang](public/evidence/P04-local-chunk-import-initial-fifo-hang.log)
was stopped and corrected before the passing run. Existing content IDs and private
credits are preserved. Desktop17 must still pass clean installation and actual
trained-model/client-signing execution; no timeout was increased.

## Desktop16 accessibility dependency verified

Desktop16 built from clean source da08b4b and passes the
[three baseline installer/GTK lifecycle suites](public/evidence/P05-desktop16-installer-vms-act.log),
including an actual unprivileged accessibility-bus address check. The package now
requires at-spi2-core, which minimal installations previously omitted. This is
infrastructure evidence; human accessibility and public onboarding remain open.
Earlier archives remain unchanged. A later candidate will incorporate the local
model-import fix and must pass installed trained-model/signing checks.

## Actual partition after provider signing

The [new controlled start-partition scenario](public/evidence/P02-start-partition-engine.log)
passes with all engines alive. After locally signing, two voting minorities cannot
commit the start or refund its hold; the [cached pre-start proof rejects](public/evidence/P02-start-partition-engine/uncommitted-start-rejection.log)
for the absent committed nonce. Connectivity restoration commits the same signed
request, followed by one-use authorization, bounded refund and restart. The
workflow now includes this seventh scenario. This is controlled loopback evidence,
not residential NAT, independent witnesses or public operation.

## Prepared start signing and durable sequence reservation

The local signer now verifies the pinned combined genesis, provider identity and
current account/hold proofs before signing only its exact prepared start. A funded
offer already creates the zero-balance provider account. Schema v5 preserves the
previous trust and work records and adds immutable signed transaction reservations;
retransmission returns identical bytes and competing local jobs cannot sign the
same provider sequence. No public key-path or signing endpoint is exposed.

[Focused security/migration tests](public/evidence/P02-start-signing-focused.log),
[build/lint](public/evidence/P02-start-signing-build.log) and the
[actual-engine signing scenario](public/evidence/P02-start-signing-engine.log)
pass. [Captured public fixtures](public/evidence/P02-start-signing-engine/result.json)
record client-side signing, exact committed nonce, one-use grant, bounded refund
and restart. [Full source checks](public/evidence/P02-start-signing-source-act.log) pass; [all six actual-engine scenarios](public/evidence/P02-start-signing-finality-act.log)
pass. The installed signing workflow failed before reaching signing: its
[model activation timed out](public/evidence/P02-signed-installed-initial-activation-timeout.log).
Do not count that run as installed signing evidence. A bounded local chunk import
and phase-specific activation errors are being implemented before rerunning. Funded verification, public transport and recovery remain
required; reservations are not indefinitely scalable and keys/journals must not
be cloned. This does not complete P02/P12.

## Durable local nonce and ordered execution grant

The provider now durably prepares an OS-random nonce against an authenticated
unused v4 hold. Confirmation requires the exact committed start, a witnessed
successor and the same journal, then records the execution tombstone before
consuming its in-memory ticket. Failed proof checks remain retryable; successful
execution authorization cannot be replayed or automatically recovered after a
crash. Additive client schema v4 retains existing history and introduces bounded,
immutable preparation records without prompts or keys.

[Focused security/migration tests](public/evidence/P02-local-start-focused.log),
[full source checks](public/evidence/P02-local-start-source-act.log) and the
[retained v3 execution fixture](public/evidence/P02-local-start-legacy-fixture.log)
pass locally. The first test's outdated schema-version expectation is retained
[in the failure log](public/evidence/P02-local-start-initial-version-fixture-failure.log).
The [expanded five-scenario actual-engine workflow](public/evidence/P02-local-start-finality-act.log)
and [two-phase client evidence](public/evidence/P02-local-start-engine/result.json)
pass. The [installed Ubuntu 24.04 ordered execution workflow](public/evidence/P02-ordered-execution-installed-act.log)
also passes: the actual pinned model executes after exact nonce confirmation and
is rerun separately, then cancellation/refund and consensus restart converge.
[Guest evidence](public/evidence/P02-ordered-execution-installed/guest-result.json)
records preservation of identity/configuration/private credits. This used the
unchanged desktop15 package with source/test authorization tools from 1314127.
The existing accessibility-bus warning is retained; full accessibility acceptance
remains open.
These do not accept P02/P12 or prove independent operators, honest verification,
public signing/transport or earned credit. No installed host state is changed.

## Versioned ordered-start proofs verified locally

Experimental combined genesis v4 now commits an explicit ordered-start rules
marker and settlement v2 state. V1–v3 retain their previous encoding and reject
settlement v2. A proof verifies the exact provider nonce, line and deadline and
rejects tampering, used/expired work and rule confusion. Legacy runtime admission
rejects the v4 marker. This is proof inspection, not a v4 runtime grant.

[Twenty-two focused tests, lint and tool builds](public/evidence/P02-start-proof-integration-build.log),
the [full source workflow](public/evidence/P02-start-proof-source-act.log) and
[all four real-engine scenarios](public/evidence/P02-start-proof-finality-act.log)
pass locally. The added engine run commits a provider start, commits cancellation,
verifies the retained nonce against actual witnessed headers, preserves the claim
window, refunds after the bounded deadline and checks recovery. Its
[recorded funded proof](public/evidence/P02-start-proof-engine/funded-work.json)
is controlled test evidence. An [older captured v3 fixture](public/evidence/P02-start-proof-prior-fixture-compatibility.log)
still verifies. No model was executed or rewarded by this v4 engine test; the
separate desktop15 installed execution evidence above/below remains v3.

Next: generate and durably record the provider's nonce before transaction submission,
then consume a verified matching start into the existing isolated runtime. Governed
suite/assignment/funding and public profile/claim/dispute services remain unfinished.

## Installed reference execution and standalone ordered starts verified locally

The [reference bridge](public/REFERENCE_EXECUTION.md) now passes a
[clean Ubuntu 24.04 installed run](public/evidence/P02-reference-execution-desktop15-vm-act.log).
An actual consensus-funded hold bound to the installed provider and model authorizes
one isolated CPU job; a second actual model run matches its exact tokens and text.
Ordered cancellation/refund and engine restart then pass. The
[exported guest result](public/evidence/P02-reference-execution-installed/guest-result.json)
confirms identity/configuration/private-credit preservation. No work reward or
independent operator evidence is claimed. The experiment remains outside installed
public ingress. Client journal v3 retains policy, start tombstones and a durable
clock floor; the consumed grant retains execution context and bounded expiry.

The first installed run correctly rejected desktop14's group-writable packaged
code directories. Desktop15 normalizes staged directories to 0755 and passes
[all three installer baselines](public/evidence/P05-desktop15-installer-vms-act.log),
including new code-permission assertions, lifecycle/GTK and preservation checks.
The [archive checks](public/evidence/P05-desktop15-archive-check.log) pass for base
and upgrade packages. Package source is e3c2f9eea2d9d99abf7cabe110273d08e80fc83a.
Existing archives and the installed host remain unchanged. A second desktop14 run
was explicitly interrupted after identifying the common permission defect; its
log is retained. The container Git ownership build failure is also retained and
was resolved using an invocation-scoped safe-directory setting.

The next [ordered-start boundary](public/ORDERED_WORK_START.md) is implemented only
in standalone settlement genesis v2. It requires the payee's exact signed line,
nonce and deadline, preserves a bounded claim window when start precedes cancel,
and rejects start when cancel wins. Existing combined versions 1–3 explicitly
reject these new rules. No old history is migrated. The
[39 focused tests and lint](public/evidence/P02-ordered-start-focused.log),
[full source workflow](public/evidence/P02-ordered-start-source-act.log),
[three legacy real-engine scenarios](public/evidence/P02-ordered-start-finality-act.log)
and [previously recorded funded fixture](public/evidence/P02-ordered-start-prior-fixture-compatibility.log)
pass. An initial unit fixture incorrectly expected a refund in the cancellation
block; it now checks the existing pre-transaction advancement on the next block.
The initial failed log is retained. These are local workflows, not hosted CI or
public-network acceptance.

Next: a separately versioned combined application with authenticated start-nonce
proofs and durable client/runtime binding; governed suite/validator assignment,
funded verification, claim/dispute services and production observation remain open.
Only P01 is accepted. No installed public service or final earnings are enabled.

## Fresh paid-work admission verified locally

The [experimental admission boundary](public/PAID_WORK_AUTHORIZATION.md) now combines
fresh witnessed consensus history, authenticated hold inclusion, exact job/quote
checks and a durable business-work start tombstone. It rejects cancelled, expired,
settled, pending, previously rejected, wrongly scoped or unfunded jobs. A fresh
successor timestamped after the local check is required (bounded recency, not
causal ordering across skewed clocks); a cached root alone cannot
authorize a start. Prompt/model/runtime/suite commitments and rational maximum
prices are checked. Starts cannot replay across concurrent clients or restart.
Client trust schema v2 adds tables transactionally and preserves v1 trust history;
no installed node, private balance, model identity or existing package is migrated.

Thirteen [focused verifier tests](public/evidence/P02-work-authorization-units.log)
pass, including authenticated application transitions, altered prompts/proofs,
foreign-network/stale inputs, deadline/used-budget checks and additive migration.
The [expanded engine workflow](public/evidence/P02-work-authorization-finality-act.log)
passes all three scenarios. Both combined-credit runs now capture a live funded
hold, verify actual primary/witness engine headers, admit the exact job and reject
restart replay. Recorded [funded-hold evidence](public/evidence/P02-work-authorization-funded-hold.json)
and [partition-scenario evidence](public/evidence/P02-work-authorization-partition-funded-hold.json)
contain explicit test policies and captured times. They execute no inference or
payment: the subsequent ordered cancellation refunds the hold.

The [full source workflow](public/evidence/P02-work-authorization-source-act.log)
passes build, required tests, lint, private TCP/QUIC discovery, store recovery,
management, credential-pattern and license checks. These workflow definitions ran
locally with act; no independent hosted CI or public-network evidence is claimed.
Two initial source failures are preserved: [partial-file snapshot race](public/evidence/P02-work-authorization-initial-source-act.log)
and [fetch before verified reconnection](public/evidence/P02-work-authorization-reconnect-source-act.log).
The storage fixture now freezes the actual daemon before recording an incomplete
chunk, and requires both named authenticated providers before initial/resumed
fetch. The [focused corrected store run](public/evidence/P02-work-authorization-store-final.log)
and complete source rerun retain byte-exact resume, two-provider contribution and
corrupt-provider rejection. No product deadline or required assertion was weakened.

Remaining: public profile/suite trust, resource/broker handoff, independently
executed reference verification, claim/dispute transport and cancellation fairness.
A local start does not guarantee payment if cancellation commits before its claim.
One-line reference jobs only; capacity, policy rotation, retry and trust-retention
limitations are explicit. P02/P12 and all public release gates remain incomplete.

## Desktop14 installed candidate verification complete

Package `0.2.0~desktop14`, clean package source **5d1ea66**, now passes the complete
required installed verification: Debian 12 in the initial matrix, corrected
Ubuntu 22.04/24.04 lifecycle reruns, and the
[Ubuntu 24.04 trained-runtime rerun](public/evidence/P05-resources-runtime-rerun-act.log).
Checks cover unprivileged service/identity/config preservation, installed resource
controls, authorization, upgrades, uninstall/purge, runtime setup, actual streamed
trained-model inference, cancellation with zero charge and failure/restart recovery.
The initial matrix failures are retained; no product timeout or assertion was
weakened. The guest's missing AT-SPI accessibility bus remains a limitation of
this automated fixture; human assistive-technology/panel/password-dialog acceptance
is still required. P04/P05 public-production gates remain open.

Candidate archive: `dist/dainet-linux-amd64-0.2.0-desktop14-candidate.tar.gz`.
Archive SHA-256: `46859e7e630567f286e525aaa61f7b92ce3547e608a9b0bd8fc7d4d2b68db2d8`.
The previous desktop12 archive was rechecked unchanged.
The installed package provides the private-node desktop/resource increment.
Experimental public consensus, verification and proof code is available in the
repository and is not enabled or shipped as public service authority by this
package. The original host installation, keys, data and prior release bundles
remain unchanged. The package uses a disposable development signature, not a
production release key. Bundled third-party notices match the signed package's
notice bytes (SHA-256 `a168eb9fcfef83dc3493d34fd8210c42aff98cc6acb222f970b91bd92f2cf880`).

## Account and hold proof integration verified locally

Combined genesis version 3 adds a committed typed Merkle index while retaining
version 1/2 roots. Focused inclusion tests pass for account/hold separation,
tampering and scope. Committed-only ABCI queries and real engine proof consumption
passed the [source workflow](public/evidence/P02-inclusion-source-act.log) and
[expanded real-engine workflow](public/evidence/P02-inclusion-finality-act.log).
Both combined-credit scenarios retrieved real account/hold proofs through ABCI,
checked them against signed H+1 roots and retained durable client trust across
restart. [Focused test/lint evidence](public/evidence/P02-inclusion-units.log),
[initial manifest wiring error](public/evidence/P02-inclusion-initial-manifest-error.log)
and [signed headers with queried proofs](public/evidence/P02-inclusion-signed-headers.json)
are retained. See [proof format and limits](public/APPLICATION_PROOFS.md).
No RPC response supplies its own trusted root, and proof presence alone does not
authorize a paid worker. The increment is verified locally; public paid-work integration remains incomplete.

## Actual controlled communication partition verified

The [expanded consensus workflow](public/evidence/P02-partition-finality-act.log)
passed its retained governance-only and combined-credit scenarios plus actual
2/2 P2P communication isolation. All five engines remained running; two validators
on each side could not authorize opposite-side competing holds. After healing,
exactly one hold committed, replay remained rejected, ordered refund converged,
and governed rotation, signed roots and durable two-source client restart passed.
[Local scenario](public/evidence/P02-partition-local.log) and
[signed headers](public/evidence/P02-partition-signed-headers.json) are retained.
These are controlled loopback processes, not independently operated Internet
peers. P07, P14, P15 and P17 require real external-network evidence.

## Durable client verification checkpoint verified locally

A separate owner-only journal now persists the externally pinned checkpoint and
verified adjacent headers, checks freshness across restart, rejects stale writers,
and durably halts on two valid conflicting histories. Ten focused verifier tests
pass, including real-signature conflict and restart cases. The real-engine harness
now fetches witness headers from a second controlled process. The [real-engine workflow](public/evidence/P02-durable-finality-act.log) and
[full source workflow](public/evidence/P02-durable-source-act.log) passed. Both
retained governance-only and combined-credit runs verified headers from two
controlled processes and reopened the durable verifier from the original pin.
[Focused evidence](public/evidence/P02-durable-units.log) and
[signed primary/witness headers](public/evidence/P02-durable-signed-headers.json)
are retained. [Boundary and remaining work](public/DURABLE_CLIENT_TRUST.md):
network witness independence, scalable retention/recovery, account/hold inclusion
proofs and paid-worker binding remain incomplete. No public gate is accepted.

## Verifier rotation checkpoint verified locally

Combined genesis version 2 follows committed governance membership/epoch for
work claims and disputes, retains version 1 static behavior, rejects conflicted
payer/payee signatures and preserves rejected-work tombstones across rotation.
Fourteen settlement, five combined-application and three ABCI focused tests pass.
The first replacement test incorrectly included the removed member's vote; the
existing governance rule rejected it. The corrected test requires the remaining
three members' quorum; no governance exclusion was weakened. The [full source workflow](public/evidence/P02-authority-source-act.log) and
[real engine workflow](public/evidence/P02-authority-finality-act.log) passed via
local execution of their exact definitions. Actual five-process version 2
committee activation changed work authority, verified combined roots and recovered
after engine/application restart. [Focused units](public/evidence/P02-authority-units.log)
and the [initial test-fixture error](public/evidence/P02-authority-test-initial-failure.log)
are retained, alongside [real signed headers](public/evidence/P02-authority-signed-headers.json).
No actual verifier service or public paid-worker authorization is enabled.

Desktop14 initial installer evidence is retained in
[the complete initial matrix log](public/evidence/P05-resources-initial-installer-act.log).
Debian 12 passed its installed GUI, resource, authorization, lifecycle and purge
checks. Ubuntu 22.04 passed [its full rerun](public/evidence/P05-resources-jammy-rerun-act.log); Ubuntu 24.04 also passed [its full rerun](public/evidence/P05-resources-noble-rerun-act.log). The trained-runtime job also passed [its rerun](public/evidence/P05-resources-runtime-rerun-act.log)
with the documented provisioning bounds. A Debian pass is not a full matrix pass.

## Atomic application integration in progress

`crates/public-application` adds one durable combined root and a separate journal
for governance and finite credit state. Four focused tests passed for competing
spends, genesis-wide signature scope, whole-state halt on unsupported upgrade and
replay/stale writers. The combined ABCI adapter and actual local five-engine test
also passed unavailable-quorum spending denial, one surviving competing hold,
replay rejection, ordered refund, governed admission and signed combined-root
verification. The initial replay harness failure (HTTP duplicate-cache rejection)
is retained; accepting that exact error corrected the harness without weakening
balance assertions. The [required source workflow](public/evidence/P02-combined-source-act.log) and
[real-engine workflow](public/evidence/P02-combined-finality-act.log) passed via
local execution of their exact definitions, including retained governance-only
compatibility and the combined-credit scenario. [Unit evidence](public/evidence/P02-combined-units.log),
[initial harness failure](public/evidence/P02-combined-engine-initial-failure.log)
and [real combined signed headers](public/evidence/P02-combined-signed-headers.json)
are retained. See [atomic application semantics](public/ATOMIC_APPLICATION.md).
Work certificates still authenticate committee statements; actual verifier service,
governed suite admission and paid-worker/state-proof integration remain incomplete. Version 2 verifier rotation is implemented with focused tests; source and real-engine workflow evidence now pass.

## Persistent goal integration — prior verified checkpoint

The active goal covers P01–P18, with milestone reports and candidate packages as
checkpoints. Current source adds separate draft settlement, ABCI governance and
adjacent-header verification crates. Twelve deterministic settlement tests, eight
signed-fixture verifier tests, three adapter tests and resource policy/inventory
tests passed locally. The actual five-process CometBFT 0.38.25 run passed minority
halt/recovery, governed admission, H+2 validator activation, H+1 application roots,
app/engine restart and real signed-header verification with tamper rejection.
See [the adapter boundary](public/CONSENSUS_ADAPTER.md),
[backend review](public/FINALITY_BACKEND_REVIEW.md), and
[settlement application](public/SETTLEMENT_APPLICATION.md).

The desktop adds UTC schedules, minimum free disk and output limits, preserves
untouched exact byte values, and inspects real bounded NVIDIA device inventory.
Per-device allocation remains unavailable until enforceable runtime limits and
model support are integrated. Source **b66f104** passed the
[required source workflow](public/evidence/P02-public-foundations-source-act.log)
and [real-engine workflow](public/evidence/P02-finality-act.log) via local execution
of the exact workflow files. [Focused units](public/evidence/P02-public-foundations-units.log)
and [live resource GTK](public/evidence/P04-resources-local.log) also passed.
The [engine build metadata](public/evidence/P02-engine-build.json) and
[actual signed header fixture](public/evidence/P02-real-engine-signed-headers.json)
are retained. A subsequent filename-only fix preserves the full engine version in
build metadata/license sidecar filenames. Installed package verification remains
next; no public milestone or production package is accepted from these checks.


## Tray desktop increment — installed verification passed

Source **0802d1c** provides indicator Open, Pause/Resume and Quit, reviewed close
behavior, stale-state disabling and foreground authorization through the existing
helper. The [local GTK/live-node check](public/evidence/P04-tray-local.log) passed
actual tray menu pause/resume, stale rejection, current-session watcher hide/reopen
and existing model/resource/credit/peer/close regressions. The
[source workflow](public/evidence/P04-tray-source-act.log) passed the complete
required build/test/lint and private integration checks, including the new
governance tests. Package **0.2.0~desktop12**, clean source **0802d1c**, passed the
[actual installer/runtime workflow](public/evidence/P05-tray-installer-act.log).
Ubuntu 22.04/24.04 and Debian 12 verify installed indicator loading, authenticated
tray pause/resume/stale handling, private peer/job operations, fresh install,
permissions, upgrade/crash preservation, uninstall and explicit purge. Ubuntu
24.04 additionally passed isolated runtime setup/recovery, real trained-model GUI
activation/streaming, Activity cancellation with zero charge and subsequent
inference, and runtime limits/failure/restart checks. Authorization uses the
documented scoped VM policy, not a human password-dialog review.

The new bundle is `dist/dainet-linux-amd64-0.2.0-desktop12-candidate.tar.gz`, signed
at the package level with the disposable development key. Older archives are
preserved; desktop11 and desktop6 checksums were rechecked unchanged. Human panel,
watcher-loss and authorization/accessibility coverage remain distinct desktop
requirements. No public gate is accepted and the installed host remains unchanged.

## Draft governance application — source verification passed

Source **f24fac8**, `crates/governance`, implements canonical signed membership/upgrade proposals,
candidate consent, committee-bound sequences, distinct immutable voting,
strict greater-than-two-thirds quorum, review and delayed activation, outgoing
member vote exclusion, epoch invalidation and unsupported-upgrade halt. A
separate bounded SQLite journal replays ordered inputs, rejects stale writers and
checks deterministic roots without migrating the private journal. Eleven focused
security/recovery tests and strict lint passed locally. The
[actual required source workflow](public/evidence/P02-governance-source-act.log)
also passed workspace build/tests/format/lint, identity/diagnostics, TCP and QUIC
bootstrap-loss discovery/reconciliation, storage, resource/config/management,
tracked-source credential hygiene and license checks. No installer/runtime
rerun was needed because this crate is not linked into the daemon or desktop.

This is an executable P02 design, not deployed governance or consensus. The
caller supplies order; the library does not establish finality, independently
review operators, authorize a spend or grant a public role. No new package or
public milestone is accepted. The installed daemon, existing user data and
desktop11/older bundles remain unchanged. The full boundary and command are in
[GOVERNANCE_APPLICATION.md](public/GOVERNANCE_APPLICATION.md).

## Activity and peer controls — installed verification

Source aa32e02 adds reviewed job cancellation, authenticated job-status lookup,
selectable peer ban/unban, persistent-ban display, stale-state rejection and
disabled mutation controls after refresh failure. The
[real two-daemon GTK check](public/evidence/P04-operations-local.log) passed ban
cancellation, disconnect, restart persistence, stale review, unban/reconnection
and terminal failed-job inspection. The first harness attempt collided with its
parent's application ID; the child now uses GApplication NON_UNIQUE without
changing the shipped app's single-instance behavior.

The first installed trained-model test found an actual recovery race: cancellation
completed before broker cleanup released capacity, so an immediate next inference
returned `runtime_busy`. The [failed attempt](public/evidence/P04-operations-initial-runtime-act.log)
is retained. Source dc76105 adds a three-second, single-waiter admission handoff,
retaining the exclusive worker permit throughout cleanup. No resource limit or
credit rule is relaxed.

Package **0.2.0~desktop11**, clean source **dc76105**, passed the
[actual installer/runtime workflow](public/evidence/P05-operations-installer-act.log)
with package lifecycle and installed GUI operations against real private peers
on Ubuntu 22.04/24.04 and Debian 12. The Ubuntu 24.04 runtime guest verifies real
Polkit helper authorization under the scoped VM policy, trained-model
activation/streaming, Activity cancellation with zero charge, immediate subsequent
inference, and broker-crash recovery. Human password-dialog usability and GPU
validation remain separate open gates.

The [source workflow](public/evidence/P04-operations-source-act.log) passed build,
required units, formatting/lint, identity, TCP/QUIC discovery, storage and management
checks. An earlier run passed those functional checks but its source scan rejected
the bind-mounted checkout's ownership; the corrected invocation scopes Git trust
to this checkout only. [That runner failure](public/evidence/P04-operations-source-runner-failure-act.log)
is retained. The first desktop10 VM invocation started before the upgrade fixture
signature existed; its [pre-install failures and Debian pass](public/evidence/P05-operations-initial-installer-act.log)
and [Ubuntu rerun](public/evidence/P05-operations-desktop10-installer-retry-act.log)
are retained. Desktop11 artifacts were fully built and signature-verified before
launching its passing workflow.

The [four-host desktop11 regression](public/evidence/P07-operations-private-network-act.log)
passed actual remote and split-model inference (reference pipeline: 65.11 seconds),
hybrid execution, bounded provider/stage failure without double charging, admission
and revocation, funded private contributions, receipt projection/reconciliation,
reputation, autonomous replica repair/custody and deliberate conflicting receipts
retained as disputes. These four controlled VMs are not independent Internet
operators and do not satisfy P14/P15.

The installable bundle is
`dist/dainet-linux-amd64-0.2.0-desktop11-candidate.tar.gz`, using the existing
disposable development key. Previous bundles are preserved. No additional public
milestone is accepted. The selected community-governed trust model is recorded,
but no public settlement, rewards or network exposure are enabled by this increment.

Earlier progress entries below are historical; the verification above supersedes
their pending desktop/runtime subchecks without accepting the remaining public gates.

## Trained local-model onboarding in progress

The independent desktop foundation now includes a fixed SmolLM2-135M-Instruct CPU
adapter at publisher revision 12fd25f77366fa6b3b4b768ec3050bf629380bac, a bounded
resumable verified downloader, separate catalog installation authorization and
local-only model activation through atomic configuration updates. The app exposes
download/retry and activation controls. It does not admit this model to a network,
enable GPU/sharded execution, assign credits or alter the existing GPT-2 suite.

The local upstream comparison produced exactly the same eight generated tokens,
including EOS, and the text “The capital of France is Paris.” Security/config
rejection tests and workspace Rust tests passed locally. Installed package,
GUI/onboarding and isolated trained-runtime gates are pending. No new public
milestone or production release is accepted from this implementation alone.

## Confirmed economics and verified credit inspection

The owner confirmed resource-based useful service payments, capped funded first
contributions and separate sponsored introductions. The specification explicitly
rejects watts/uptime/capacity minting and per-new-key faucets. No public issuance,
validator mechanism, migration or public exposure is enabled by that confirmation.

Implemented a bounded authenticated account report and structured desktop credit
inspection. Available/reserved/service receipts/private grants/spending are
separate, full-journal totals exclude conflicting evidence, recent metadata is
account-scoped, and missing public balances/allowances remain null. Community and
automatic requests require a concrete budget/privacy review; cancellation occurs
before submission. Targeted signed-accounting tests pass locally. The [actual source workflow](public/evidence/P03-credit-source-act.log)
passed build, unit/security tests, formatting, lint and real daemon integration.
The [actual GTK test](public/evidence/P04-credit-desktop-local.log) passed missing
account display, stale refresh and cancellation before community/auto submission.
Package source is **025a3f9**, candidate **0.2.0~desktop5**. The [installer matrix](public/evidence/P05-credit-installer-act.log)
passed all three distributions and the actual runtime job. No additional public
production milestone is accepted yet.

The [first four-host attempt](public/evidence/P12-credit-initial-network-act.log)
failed during clean GTK dependency installation: two guests exceeded the original
180-second daemon-only provisioning budget while the installer matrix ran in
parallel. It did not reach protocol execution. Test harness **3a225cc** gives
desktop dependency installation a bounded 300 seconds and documents running this
setup after the installer matrix. No inference, reservation or failover deadline
changed. The [fresh four-host rerun](public/evidence/P12-credit-network-act.log)
passed: actual useful work earned 16 provisional units, the requester spent 10,
and the new account report showed the correct remaining 6 with no private grant.
Two-peer inference, hybrid execution, bounded provider/stage loss, independent
private-profile admission, reconciliation, replica repair and custody evidence
passed. Deliberately conflicting signed receipts remained auditable and the
management report showed DISPUTED with zero available spending on every node.
These are controlled private Linux guests, not independent Internet operators.

A visual check found that first-connection rendering left Pause and resource
preview insensitive until a second refresh. Programmatic click signals in the
older GUI test did not expose that interaction failure. The desktop now refreshes
button sensitivity after rendering, while preserving locks for chained tasks.
Source GTK regression passes with explicit sensitivity assertions. The
[desktop6 installed GUI/lifecycle matrix](public/evidence/P05-credit-desktop6-installer-act.log)
also passed Ubuntu 22.04, Ubuntu 24.04 and Debian 12, including the first-connection
sensitivity assertion. Runtime, daemon and private accounting code are unchanged
by this desktop-only fix.

Candidate **0.2.0~desktop6**, package source **73d6e9e**, contains that interaction
fix. A [per-file payload comparison](public/evidence/P05-credit-desktop6-payload-comparison.json)
confirms that only `desktop/app.py` differs from desktop5: all 29 other regular
payload files, including daemon, CLI, runtime, installer and helpers, are
byte-identical. Desktop5's actual runtime and four-host evidence therefore covers
those unchanged components; the changed GUI passed its own installed matrix.
No new inference or installer implementation is substituted by this comparison.

Reviewable bundle: `dist/dainet-linux-amd64-0.2.0-desktop6-candidate.tar.gz`.
It contains the package, development signature/key/checksums, notices, build
metadata and complete contracts/status/evidence. It does not supply a verified
public network profile or implement public kickoff issuance or final credits.
No host service, user identity, private balance or model cache was changed.
P02 and P03–P18 remain incomplete for the reasons in this ledger.

## P03/P04 foundation evidence (local, not full acceptance)

Implemented a versioned authenticated management snapshot, live pause/resume, validated resource preview, digest-checked atomic application and explicit restart-pending semantics. The GTK candidate uses real node state and an allowlisted Polkit helper; GUI code never reads keys or journals. A separate `--desktop` package option adds the launcher and authorization policy without changing the accepted POC bundle.

Local checks passed: workspace build and Clippy, API resource-edit validation, MANAGEMENT_AUTHENTICATED_REVISION_PREVIEW_RESTART_GATE_PASS and DESKTOP_REAL_DAEMON_PREVIEW_PAUSE_APPLY_GATE_PASS. The GTK test runs an actual Xvfb window against an actual separate unprivileged daemon. It verifies pause/resume, cancellation without writes and confirmed edits, not mock balances or widget-only tests. The X server was extracted to .build; no host package/service was installed.

P03/P04 remain incomplete: complete model/network onboarding, tray controls and hardware allocation are still required. Public trust design and independent deployment/review dependencies remain unresolved.

The initial 0.2.0~desktop1 installer matrix failed before application startup: clean images lacked indexes for GTK/Polkit dependencies. The verified online installer now refreshes APT metadata; explicit --offline uses installed/cached dependencies without downloads. The rerun passed the package lifecycle on all three baseline distributions ([log](public/evidence/P05-desktop1-installer-act.log)); installed authorization rejection, real streamed CPU inference, worker cancellation on disconnect and preservation of a deliberately stopped service also passed. This is candidate package evidence, not full P05 acceptance: runtime/model onboarding and installed graphical authorization flows remain incomplete. Source CI at 20d73f8 passed (public/evidence/P03-foundation-act.log); local management and GTK evidence is retained in public/evidence.

Concurrent management writers were tested against an actual daemon: exactly one same-revision edit succeeds; unsafe lock permissions reject without changing configuration ([log](public/evidence/P03-concurrent-edits-local.log)). Package source 729faf0 identifies the tested desktop1 candidate. The original POC bundle remains unchanged.

Desktop2 work: model inspection/health/pin/unpin controls and per-node close preferences passed real GTK/daemon checks ([log](public/evidence/P04-models-close-local.log)). Tests use generated storage-only artifacts for pin/GC checks; they do not claim trained-model inference. The helper now enforces subprocess memory/deadline bounds. The next installer matrix adds actual installed, unprivileged GTK launch/pause/close checks on each baseline using Xvfb in disposable VMs. Full graphical system authorization, onboarding, tray/GPU controls and public deployment remain unaccepted.

## Desktop2 verified increment — 2026-09-13

Package source **0d87e02**, version **0.2.0~desktop2**. The [actual installer workflow](public/evidence/P05-desktop2-installer-act.log) passed all four jobs: Ubuntu 22.04, Ubuntu 24.04, Debian 12 lifecycle tests and the Ubuntu 24.04 runtime gate. Each baseline launched the installed GTK app as an ordinary user against a separate actual daemon, then verified pause/resume and pause-on-close. Fresh install, upgrade/state preservation, crash recovery, uninstall and explicit purge passed. The runtime job retained actual streamed CPU inference, installed helper authorization rejection, cancellation of the real worker on disconnect and preservation of a stopped service.

The candidate bundle is `dist/dainet-linux-amd64-0.2.0-desktop2-candidate.tar.gz`, assembled using `scripts/bundle-desktop-candidate.py`. It includes the package, development verification key/signature, checksums, build metadata, SBOM and complete operator/contract/evidence documentation. It does not include a public network profile or a production release trust root. The installed host service and original POC bundle were not changed.

These are accepted **candidate subchecks**, not acceptance of P03–P18. Missing GUI work includes full runtime/model onboarding, positive graphical system authorization, network joining, tray controls and GPU allocation. Useful trained models, public trust/verification/settlement, independent Internet operators, security assessment and the sustained public testnet remain incomplete. The trust interface document is a draft, not an implemented public ledger.

## Desktop3 runtime onboarding in progress

Implemented CPU setup planning, separate installation authorization, background systemd execution, real phase/failure/retry inspection, concurrent-install exclusion, immutable lock snapshots and atomic completion recovery. The Setup page exposes the pinned dependencies and upstream notices. Source GTK regression checks pass; installed setup/retry/activation and package gates are pending. Exact download sizes/byte progress, useful-model onboarding and positive graphical system authorization are still incomplete. No public protocol gate is marked accepted.

The first desktop3 runtime VM passed setup rejection/retry, duplicate-start exclusion, disconnect continuity and incomplete-marker repair, but subsequent real inference failed with an unexpected EOF. The systemd setup mask could create runtime directories unreadable by workers; root-only import verification was insufficient. The candidate now explicitly creates readable runtime files and verifies imports as `dainet-worker` before completion. A new package and full rerun are required; no runtime setup acceptance is claimed from the failed run.

Failed candidate source 0746953 is retained in [the initial installer workflow log](public/evidence/P05-desktop3-initial-installer-act.log). All three installer/GTK lifecycle jobs passed; the runtime job failed after its setup-specific subchecks. Fix source 3389157 is packaged as 0.2.0~desktop4, with its full workflow in progress. [Local GTK regression evidence](public/evidence/P04-desktop3-local.log) is also retained.

## Desktop4 verified runtime-setup increment — 2026-09-13

Package source **3389157**, version **0.2.0~desktop4**. The [final installer/runtime workflow](public/evidence/P05-desktop4-installer-act.log) passed all four jobs. Ubuntu 22.04/24.04 and Debian 12 passed installed unprivileged GTK and package lifecycle checks. The Ubuntu 24.04 runtime job passed separate authorization rejection, stale/unconfirmed/extra-field and GPU-profile rejection, actual competing-install failure/retry, duplicate exclusion, disconnect continuity, incomplete-marker repair, actual worker inference/streaming/isolation, active-broker upgrade and cancellation. Runtime imports now execute as `dainet-worker` before completion. The first failed candidate remains recorded above.

The Setup page and separate installation helper are implemented. Service integration uses actual pinned wheel bytes from an administrator-owned offline fixture index in the VM, with pip hash checking retained. This is not proof of Internet package-index availability, a positive graphical authorization-dialog test, or full P05 completion. Exact download-size/byte progress, useful-model catalog/admission, public joining and GPU/tray flows remain incomplete. P02 and P07–P18 remain unaccepted.

Reviewable artifact: `dist/dainet-linux-amd64-0.2.0-desktop4-candidate.tar.gz`, with its package, development verification files, notices, installation instructions and complete status/evidence documentation. No host service or public network was deployed during this work.


The first trained-candidate source workflow failed TCP discovery after its build,
unit and lint phases; a direct discovery rerun passed. No workflow acceptance is
claimed. ADR 0020 records the missing reconnect retry/address retention fix and
the pre-release correction from tmpfs to bounded disk-backed runtime scratch.
Candidate desktop7 is superseded before installation testing. A fresh source
workflow and desktop8 package gates are required.

The corrected source workflow passed all checks. Desktop8's trained installed
GUI test rejected model import because the CLI switches to the node account and
could not read root-private staging. Earlier installed runtime/setup/upgrade and
GUI checks passed, but trained activation is not accepted. The fix keeps staging
root-owned and grants the node group read/traverse only after every copied hash
verifies. The desktop package also requires the distribution's SVG loader for
GTK checkbox assets, which were missing in the minimal guest. Desktop9 will
rerun the required installed gates. No security boundary is bypassed to make the
test pass.


## Desktop9 installed trained-model verification — 2026-09-13

Core source **28d6537** passed the [corrected source workflow](public/evidence/P06-trained-source-final-act.log), including build, unit/security tests, lint,
TCP/QUIC discovery and bootstrap shutdown, and management integration. The first
source failure is retained in [the initial log](public/evidence/P06-trained-initial-source-act.log).

Package **0.2.0~desktop9**, source **61435df**, passed the [full installer workflow](public/evidence/P05-trained-final-installer-act.log): Ubuntu 22.04/24.04 and
Debian 12 lifecycle/installed GTK, and actual Ubuntu 24.04 runtime setup, upgrade,
worker isolation, cancellation, trained-model activation and inference. The GUI
used real pkexec/Polkit under a scoped disposable-VM policy rule; this is not a
human password-dialog usability assessment. The test rejected unconfirmed/stale
plans, extra caller fields, insufficient owner RAM and corrupt downloaded files.
It then verified local activation, the trained answer, streamed early stopping,
no network admission or credit issuance, and broker-crash scratch cleanup/restart.
The [failed desktop8 import](public/evidence/P05-trained-initial-installer-act.log)
is retained rather than presented as a passing activation.

The [local upstream comparison](public/evidence/P06-trained-reference-local.log)
matched exact token IDs and the publisher's chat formatting. An additional [real
HTTPS test](public/evidence/P06-catalog-https-resume-local.log) interrupted the
weights after 5 MiB, verified that no complete artifact/import was published,
resumed the download, checked all pinned bytes and passed offline re-verification.
The [four-host regression](public/evidence/P07-trained-private-network-act.log)
also passed: useful contribution/earn/spend, streamed community inference, the
existing two-stage pipeline and hybrid mode, bounded provider/stage loss with no
double charge, independent private-profile admission/rejection/revocation, receipt
reconciliation/reputation, replica repair and signed custody evidence, and
fail-closed handling of deliberately conflicting receipts. These are controlled
Linux guests, not independently operated Internet peers. No public-production
milestone is accepted by these candidate checks.

The earlier one-day disposable signing key expired during this work. The new
candidate uses development test key **EDDC51A72A065CB31DA09E4F9CE92CB5F46DFA3B**,
valid for seven days from creation. The previous public test key and original POC
and desktop6 bundles were retained. Neither key is a production release authority.


Reviewable trained-model bundle:
`dist/dainet-linux-amd64-0.2.0-desktop9-candidate.tar.gz`.
It carries the development-signed package, checksums, notices, SBOM/build metadata
and full current contracts/status/evidence. Core binaries remain source 28d6537;
package source 61435df adds the verified read-only handoff and SVG dependency.
Original POC and desktop6 archive checksums remain unchanged; the installed host
service, identity, existing model cache and private balances were not modified.

**Public production is not complete.** The pending question is whether validator
entry is community-approved or must also be automatic/permissionless. Final public
settlement, Sybil resistance, Internet/NAT/relay operation, public admission and
governance still require implementation after the trust design. Independent
operators, public infrastructure, supported GPU evidence, independent security
assessment, and the required 30-day/20-host/3-region testnet are not supplied by
these local/private tests. No public profile, final credit balance or fabricated
public peer deployment is included in the candidate.
