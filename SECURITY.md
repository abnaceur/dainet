# Security and disclosure

This release is a controlled private-network POC. Use explicit allowlists and an independently configured validator set. It does not provide public Sybil resistance, trustless inference, confidential processing, globally final credits or independent physical-replica proofs. See [the threat model](docs/THREAT_MODEL.md) for implemented controls and limitations.

Do not put private keys, API tokens, prompts, confidential output or unredacted diagnostics in public issues. No staffed security inbox or response SLA has been established. Contact the operator responsible for your private deployment through an existing private channel to coordinate a reproducible report and containment. If no private channel exists, publish only a non-sensitive issue requesting one before disclosing exploit details.

Pause affected nodes and preserve signed evidence before investigation. Never widen public exposure as a workaround. Release test keys are disposable local-build keys, not an established public signing authority. Third-party notices, pinned dependencies, checksum signatures and SBOMs accompany package candidates; independent production review remains future work.
