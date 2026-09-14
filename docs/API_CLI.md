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
| Reputation | `reputation show [NODE] [--json]` |

`PEERS` is a comma-separated list of at most eight peer IDs. Public node IDs (`ed25519:...`) and transport peer IDs are distinct representations of the same key; do not interchange their CLI positions. Import/export does not transmit keys. Model roots are exact `blake3:` identifiers, not mutable aliases.

## OpenAI-compatible subset

Enable `[gateway]` with a loopback listen address. All endpoints require `Authorization: Bearer TOKEN`; the node generates `/var/lib/dainet/api.token` mode 0600. The HTTP body limit is 16 KiB and the connection limit is 64. Never expose the loopback API through an unauthenticated proxy.

- `GET /v1/models`: locally selectable model roots.
- `POST /v1/completions`: `model`, string `prompt`, optional `stream`, `max_tokens`, `temperature`, `top_p`.
- `POST /v1/chat/completions`: `model`, `messages` (1–8 entries with `role` and string `content`), the same optional generation fields. Roles are system/user/assistant. The narrow adapter formats each as `role: content` joined by newlines; it is not a production chat template.
- `GET /metrics`: authenticated Prometheus-style counters and gauges.

DAInet extensions are `device`, `mode` and `max_budget`. Defaults are CPU, local, 32-unit budget and 16 generated tokens. Only greedy generation is supported (`temperature=0`, `top_p=1`); unsupported values/fields reject explicitly. Whole-model execution is limited to 32 tokens; the pipeline fixture has a four-token limit and 64-token context. See PIPELINE.md for stage constraints.

For streaming, set `stream=true`. Responses use SSE deltas, a finish reason and `[DONE]`; failures emit an explicit error and never concatenate incompatible retries. Nonstreaming responses collect the same verified execution stream. HTTP validation/admission/resource failures return an error object with a DAInet code. Processing peers see prompt/activation data; transport encryption does not provide confidentiality against them.

The Unix control protocol is version 9 with owner-only socket access. It is the privileged local management surface; wire fields, size limits and private peer protocols are documented in PROTOCOL.md. CLI commands are the supported operator interface for managing it.
