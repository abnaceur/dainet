# Community execution — controlled POC

A provider opts in with `sharing=true`, `[network].serve_compute=true`, an enabled resource policy, and a controlled registry policy. The configuration rejects inconsistent combinations. Peer announcements advertise compute service availability; requesters solicit offers directly from connected authenticated peers. There is no scheduler endpoint or project API. The private DHT protocol moves to `/dainet/kad/6` and signed capability keys to `/dainet/cap/v6/`; mixed milestone private networks must upgrade together.

After funding evidence is reconciled and every provider synchronizes the independent admission decisions, a requester can run:

```
sudo dainet job submit ROOT 'hello world' --mode community --max-tokens 4 --budget 4
sudo dainet job history
sudo dainet job status JOB_ID
sudo dainet job cancel JOB_ID
sudo dainet credits receipts
```

The CLI prints its job ID, execution policy and maximum provisional units before submission. `--providers PEER[,PEER]` optionally restricts candidates. Community execution currently uses the fixed CPU whole-model adapter. An explicitly requested unsupported device or mode fails. Local mode remains free of network work charges. Auto mode uses the local runtime when enabled and present; the local resource checks still apply. The fixed pipeline and hybrid adapter is documented in PIPELINE.md.

A requester needs the model manifest and admission decisions, which `model sync` retrieves. It does not need the weight chunks or an installed local ML runtime. Providers independently check admission and complete local artifacts before offering work. A signed offer binds the request commitment, memory requirement, ten-second reservation window and price. Price policy version 2 uses one provisional unit per completed generated token. The request's token count, budget, absolute deadline, execution strategy and verification tier are immutable. Whole-model mode supports `whole` with tier 1 signed-completion verification. Offers are selected by price, observed completion reputation, measured peer latency and deterministic peer-ID tie-break. At most eight peers are solicited and three candidates attempted within the original deadline.

Prompts are sent only to the selected provider over the authenticated encrypted peer connection. They are not included in the durable job journal or ordinary logs. The provider sees the prompt and output; this is not confidential inference. The provider's existing isolated runtime, resource limits, deadline and owner pause policy apply. Memory/capacity is rechecked at reservation. Multiple offers do not reserve overlapping execution slots. A requester's abandoned reservation is cancelled after missed polls; explicit cancellation is signed. Temporary failures suppress that provider for 30 seconds locally.

Tokens are polled in bounded batches while the provider runs and forwarded to the requester stream. If a provider fails before any output is emitted, another offer may be attempted. Once output has been emitted, failure terminates the stream explicitly. Outputs from restarted attempts are never silently concatenated. Incomplete work produces no acknowledged billable receipt. This milestone does not implement partial-work billing.

A provider signs a completed-work receipt committing to the model, request, exact streamed events, selected offer, work type, units and pricing version. The requester verifies those bindings and signs an acknowledgment. Both parties retain their signed objects; a lost final acknowledgment can leave the provider's view pending until signed evidence is reconciled. The journal permits one receipt per job and preserves job transitions. Receipt signatures establish agreement and accountability, not trustless proof of GPU computation. Credits are still provisional work units; CREDITS_REPUTATION.md defines balance projection and reconciliation. They are not currency or globally final settlement.

The OpenAI-compatible gateway accepts optional `mode` and `max_budget` extensions. Its default is local execution. A community request must name a locally admitted root and is bounded by the supplied budget (default 32 units for the extension). Unsupported fields continue to reject. A failed community stream returns an explicit error event. Job history and receipts provide the durable audit view; prompts and generated output are not persisted there.

Job journals are bounded to 4096 jobs. Active control/output structures are bounded separately. A restart preserves completed receipts awaiting acknowledgment and marks unfinished execution entries failed and releases runtime resources through the established supervisor/connection lifecycle; immutable completed receipts remain available. Expired model leases are removed before new lease allocation. No permanent coordinator is elected during failure recovery.
