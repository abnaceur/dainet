# Production release and signing runbook

Status: prepared procedure, not P16/P17 acceptance. No production release key or
custodian evidence is present in this repository.

## Preconditions

Freeze one source commit, clean reproducible build, package, SBOM, dependency
review, public network profile and application genesis. Record their SHA-256 or
canonical profile fingerprints. P14/P15 findings that affect the safety boundary
must be dispositioned before this candidate can advance. An independent security
review must identify the exact candidate and its report/finding disposition.

The release authority must document, outside the repository:

- named organizational custodians and separation of duties;
- full 40-character production signing fingerprint and independently distributed
  trust-root fingerprint;
- hardware/offline key location, backup and access/audit policy;
- expiry, rotation, revocation and emergency-compromise procedure;
- which custodian verifies build hashes and which custodian authorizes signing;
- a tested recovery and incident-exercise record.

Development keys and keys stored under `.build` never qualify.

## Signing ceremony

1. On a clean verification machine, compare the source commit, package checksum,
   build metadata, SBOM, profile fingerprint and genesis with the approved release
   record. Preserve command output and tool versions.
2. Run `python3 scripts/release-check.py` and the complete required build/test and
   package/installer matrices. Preserve failures as well as the final rerun.
3. Transfer only the checksum and approved release record to the controlled
   signing environment. Verify the package SHA-256 there or through an independently
   authenticated digest channel.
4. Run `scripts/sign-release.sh PACKAGE FULL_PRODUCTION_FINGERPRINT`. The script
   refuses symlinks, stale/multi-record checksums, ambiguous fingerprints and
   existing signatures, and verifies the new signature before reporting success.
5. On a separate verification machine with the independently obtained public key,
   run `scripts/verify-release.sh PACKAGE PACKAGE.sha256.asc TRUSTED_FINGERPRINT`.
6. Sign the canonical public profile/fingerprint using the separately documented
   profile-release procedure. A package signature must not silently authorize a
   different profile or genesis.
7. Publish the package, checksum, detached signature, SBOM, build metadata, profile,
   profile fingerprint, release notes, migration/recovery instructions and security
   contact. Record immutable publication hashes and monitoring ownership.

## Rotation, revocation and rollback

A rotation release names both old and new fingerprints and is authorized through
the established old-key channel plus the documented custodian process. Compromise
uses the prepublished revocation route and incident plan; it never silently swaps a
key in a profile or installer. Rollback requires a previously verified compatible
package and explicit migration review. Do not downgrade journals across an
incompatible schema or reset client trust to bypass a finality conflict.

## Evidence required to close P16/P17

Repository scripts can validate artifact/signature mechanics only. Acceptance still
requires the independent assessment and disposition, actual custody/rotation and
incident evidence, the signed production package/profile, independently administered
bootstrap/relay/validator infrastructure, deployed monitoring and recovery, and the
fresh-user P18 workflow on that exact network.
