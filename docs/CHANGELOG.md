# Changelog

## 0.1.0~m10 — accepted controlled POC

Adds autonomous opted-in model custody repair, capped demand targets and storage rewards, short leases, signed sample challenges, persistence reputation and replica health metrics. Includes M9 funded provisional accounting and conflict retention. Local control moves to version 9; private discovery moves to version 6. Upgrade participating private nodes together. Existing identity keys, model roots and M9 signed receipts are preserved. No destructive data migration or public-network exposure is enabled. Final acceptance evidence is tracked in IMPLEMENTATION_STATUS.md.


## 0.1.0~m8 — accepted controlled POC milestone

- Fixed two-stage GPT-2 weight distribution and isolated stage execution.
- Signed activation calls, requester sequencing, hybrid mode and per-stage receipts.
- Bounded deadline/failure semantics; cold startup requires an explicit owner time budget.

## 0.1.0~m7 — accepted controlled POC milestone

- Direct peer offers, reservations, streamed whole-model inference and signed receipts.
- Provider loss, cancellation, resource exclusion and no-double-charge VM evidence.
- Builds on accepted identity, TCP/QUIC discovery, verified storage, isolated local runtime and independent admission.
- Linux lifecycle gates pass on Ubuntu 22.04/24.04 and Debian 12.

Older entries below describe their historical scope.

## 0.1.0~m1 — development, not an accepted release yet

- Unprivileged private-mode daemon and CLI with Unix-socket health.
- Strict configuration validation and create-only user initialization.
- Static x86_64 Debian package, hardened systemd service, verified installation helper.
- Configuration/data-preserving upgrade/removal and explicitly confirmed default-path purge.
- Checksums, development signing workflow, build metadata, dependency SBOM and notices.

No P2P, model execution, identities, persistent ledger, or model replication yet. No data migrations in this version.
