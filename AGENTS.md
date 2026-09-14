# Agent execution rules

Read `docs/PROJECT_CONTRACT.md` and `docs/IMPLEMENTATION_STATUS.md` at the start of every session. The owner's contract governs scope and sequence. Select the earliest incomplete unblocked milestone; do not begin a later milestone before the preceding gate passes.

Inspect Git state and preserve user changes. Record material decisions in `docs/DECISIONS.md`. Maintain `docs/THREAT_MODEL.md` before enabling any peer execution. Do not weaken the contract, substitute mocks for demonstrations, or label local checks as CI evidence.

The capabilities required of implementing agents are in contract §2.1. Native tools may supply these capabilities; do not invent unavailable installed skills. Record missing tools or capability blockers in the status ledger.

Use `scripts/check.sh` for M0 build, format, lint, and version-command verification. Add only the required tests in contract §26 as their milestones become active. Update status with exact evidence and remaining work. Follow contract §29 for material decisions and approval boundaries.

Public/desktop extension authorized 2026-09-13: read docs/PUBLIC_PRODUCTION_CONTRACT.md and docs/PUBLIC_IMPLEMENTATION_STATUS.md in addition to the retained POC contract. The new contract governs post-M10 scope and dependencies. Never label candidate desktop/public work as accepted production.
