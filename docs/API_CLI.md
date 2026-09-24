# CLI and local API reference

Every command accepts `--config PATH` before its group. Default config is `/etc/dainet/config.toml`. Root invocations of identity-dependent commands delegate to the node's key owner; the daemon itself refuses root. Status/list output supports `--json` where shown; balances, receipts, reputation, resource policy and model health already emit JSON. Invalid/unsupported inputs exit nonzero.

| Group | Supported commands |
|---|---|
| Setup | `init --user`, `identity show [--json]`, `config validate`, `--version` |
| Service | `daemon start\|stop\|status` prints systemd guidance; `node status [--json]`, `node pause\|resume`, `node diagnostics NEW_ARCHIVE` |
| Peers | `peer list [--json]`, `peer inspect PEER`, `peer ban\|unban PEER`, `network status [--json]` |
| Resources | `resource show`, `resource hardware`, `resource set FIELD JSON_VALUE` |
| Model storage | `model import SPEC DIRECTORY`, `model fetch ROOT PEERS [--stage 1\|2]`, `model list [--json]`, `model inspect ROOT`, `model pin\|unpin ROOT`, `model gc` |
| Admission | `model propose\|validate\|revoke\|admission ROOT`, `model sync ROOT PEERS` |
| Health | `model health ROOT [PEER]`, `model health ROOT --network` for opted-in replica health |
| Jobs | `job submit ROOT PROMPT [--mode local\|community\|auto\|pipeline\|hybrid] [--budget N] [--max-tokens N] [--device cpu\|cuda:N] [--providers PEERS]`, `job status\|cancel ID`, `job history [--json]` |
| Accounting | `credits balance [--json]`, `credits balance NODE --json`, `credits receipts [--json]`, `credits reconcile PEERS`, `credits export NEW_FILE`, `credits import FILE` |
| Public settlement (candidate) | `public fund UNSIGNED.pb RECEIPT.json`, `public execute PAYER INTENT PROMPT.txt MAX_TOKENS RECEIPT.json`, `public complete RESULT_TX.pb EVIDENCE.pb RECEIPT.json`, `public send PEER OP ARTIFACT.pb` |
| Reputation | `reputation show [NODE] [--json]` |

`PEERS` is a comma-separated list of at most eight peer IDs. Public node IDs (`ed25519:...`) and transport peer IDs are distinct representations of the same key; do not interchange their CLI positions. Import/export does not transmit keys. Model roots are exact `blake3:` identifiers, not mutable aliases.

## OpenAI-compatible subset

Enable `[gateway]` with a loopback listen address. New system installations use
`127.0.0.1:8123` by default. All data endpoints require `Authorization: Bearer
TOKEN`; the node generates `/var/lib/dainet/api.token` mode 0600. The HTTP body
limit is 16 KiB and the connection limit is 64. Never publish this listener or
put it behind an unauthenticated proxy.

- `GET /`: dependency-free local Use AI web application. Its static assets are
  intentionally readable on loopback; they contain no node data or credentials.
- `GET /v1/status`: authenticated local node, peer, sharing and available-credit
  summary used by the web application.
- `GET /v1/models`: locally selectable model roots and display metadata.
- `POST /v1/completions`: `model`, string `prompt`, optional `stream`, `max_tokens`, `temperature`, `top_p`.
- `POST /v1/chat/completions`: `model`, `messages` (1–8 entries with `role` and string `content`), the same optional generation fields. Roles are system/user/assistant. The narrow adapter formats ordinary entries as `role: content` joined by newlines; it is not a production chat template. A final nonempty assistant entry is instead an explicit continuation prefix: it is bound into the job input and the runtime emits only subsequent text.
- `GET /metrics`: authenticated Prometheus-style counters and gauges.

The desktop's **Open Web AI** action obtains the configured loopback URL through
the fixed privileged-management allowlist. The token is carried in the URL
fragment, is not sent in the HTTP request, and is removed from the address bar
before API access. It is kept only in page memory and is never put in local
storage. Closing the tab ends that browser session. Treat the selected local
browser profile and its extensions as part of the local trust boundary.

DAInet extensions are `device`, `mode` and `max_budget`. API defaults are CPU, local, 32-unit budget and 16 generated tokens. Only greedy generation is supported (`temperature=0`, `top_p=1`); unsupported values/fields reject explicitly. Every whole-model job is limited to 32 new tokens; Web AI can compose a separately reviewed 1–128 token response from up to four such jobs. The pipeline fixture has a four-token limit and 64-token context and does not accept assistant-prefix continuation. See PIPELINE.md for stage constraints.

For streaming, set `stream=true`. Responses use SSE deltas, a finish reason and `[DONE]`; failures emit an explicit error and never concatenate incompatible retries. Nonstreaming responses collect the same verified execution stream. HTTP validation/admission/resource failures return an error object with a DAInet code. Processing peers see prompt/activation data; transport encryption does not provide confidentiality against them.

The Unix control protocol is version 10 with owner-only socket access. It is the privileged local management surface; wire fields, size limits and private peer protocols are documented in PROTOCOL.md. CLI commands are the supported operator interface for managing it. `dainet network status --json` reports AutoNAT reachability, confirmed external and relay addresses, UPnP/relay state, and whether each peer connection is direct, relayed, or mixed.

The authenticated management snapshot reports `settlement_inbox`,
`settlement_vote_attempts`, and `settlement_votes`. An attempt without a completed
vote indicates a one-shot committee execution that did not reach durable vote
publication; it is operational state, not proof of peer fault or payment.

`public send` is a candidate operator path for operations 60–66. The daemon, not
the CLI, creates the transport envelope with the node key. It requires a fresh
finalized reservation snapshot, verifies the canonical artifact and embedded
authority signature, checks that the local identity may emit that artifact kind,
and restricts the destination to the funded payer, provider, reviewer or
adjudicator set. A successful response proves durable peer-inbox admission only;
it is not consensus inclusion, finality, a valid quorum or payment.

Public operator packages also include
`dainet-reference-evidence POLICY.pb PROMPT.txt MAX_TOKENS PROVIDER_EVENTS.pbld NETWORK_ID PROFILE_FINGERPRINT PAYER_HEX INTENT_HEX NEW_ARTIFACT.pb`.
It verifies the canonical policy and completed provider transcript, then creates
the bounded version-2 artifact consumed by `public send PEER 61 ARTIFACT.pb`.
The artifact contains the prompt in cleartext. Send it only to the funded review
committee and, if challenged, the funded adjudication committee; authenticated
transport is not confidentiality from those operators or their machines. The
daemon enforces those finalized phase restrictions for evidence destinations.

The packaged decision tools validate against the same settlement-library rules as
the daemon. `dainet-reference-aggregate ASSIGNMENT.pb RESERVATION.pb STATE_HEIGHT
NEW_CERTIFICATE.pb FRAGMENT.pb...` accepts either active decision phase and derives
the phase from the first fragment. `dainet-reference-adjudicate-aggregate` has the
same arguments but requires phase 2. Both require canonical regular files, the
authenticated current state height, exact funded starts, valid distinct signatures,
one byte-identical verdict and quorum before creating a mode-0600 output. The
corresponding `*-transaction CERTIFICATE.pb NEW_TRANSACTION.pb` tool constructs a
canonical application transaction; it does not submit it or establish finality.

`public execute` is the normal governed provider path. It waits for the exact
prepared provider start to become final, runs the installed pinned CPU reference
runtime once, captures its canonical events, signs the matching result and stages
automatic participant-scoped evidence publication. The command can take as long
as the bounded runtime and finality waits. `public complete` is the recovery path
for an already signed governed result transaction plus its exact evidence artifact;
the daemon rechecks both against fresh funded state before submission. Neither a
submission receipt nor evidence delivery is settlement finality.

The desktop Credits page exposes `public-funding-preview` and
`public-funding-submit` through the fixed helper allowlist. It reads at most 16 KiB
from the user-selected unsigned funding file, sends only bytes to the privileged
side, displays exact charges/verification/privacy, and binds confirmation to the
intent and maximum debit. The daemon repeats validation before signing.
