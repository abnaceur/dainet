# Agent execution rules

Read `docs/PROJECT_CONTRACT.md` and `docs/IMPLEMENTATION_STATUS.md` at the start of every session. The owner's contract governs architecture, security boundaries, and feature scope. Select the earliest incomplete unblocked development milestone, but external evidence, observation periods, independent operators, CI administration, release signing, and deployment acceptance do not block later source-development work.

Inspect Git state and preserve user changes. Record material decisions in `docs/DECISIONS.md`. Maintain `docs/THREAT_MODEL.md` before enabling any peer execution. Do not weaken protocol or security requirements, substitute mocks for working implementations, or label local checks as CI, independent, Internet, production, or operational evidence.

The capabilities required of implementing agents are in contract §2.1. Native tools may supply these capabilities; do not invent unavailable installed skills. Record missing tools or capability blockers in the status ledger.

Development-only execution was authorized by the owner on 2026-09-16. Focus on implementing and integrating the complete Public V1 source, desktop, packaging, installer, configuration, and documentation. Testing gates and external acceptance campaigns are not prerequisites for continuing development or producing a clearly labeled candidate. Run focused local checks when useful for engineering confidence, but do not spend development time waiting for external operators, observation periods, hosted CI, independent review, repository administration, or production infrastructure. Do not delete the documented gates or mark them passed; report them as pending or not run.

Use `scripts/check.sh` for baseline build, format, lint, and version-command verification when practical. Add only focused tests needed to develop security, authorization, accounting, persistence, transport, installer, or integration behavior; blanket coverage remains out of scope. Update status with exact evidence, checks not run, and remaining work. Follow contract §29 for material protocol and security decisions.

Public/desktop extension authorized 2026-09-13: read docs/PUBLIC_PRODUCTION_CONTRACT.md and docs/PUBLIC_IMPLEMENTATION_STATUS.md in addition to the retained POC contract. The new contract governs post-M10 architecture and implementation scope. External P07-P18 acceptance remains tracked separately and does not block source completion. Never label candidate desktop/public work as accepted production.
