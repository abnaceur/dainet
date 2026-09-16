# P14/P15 Independent Public Testnet Runbook

This runbook prepares and records the real Internet evidence required by the public production contract. It does not by itself close P07, P08, P09, P14, P15, P16, P17 or P18. Evidence must come from independently operated hosts and cannot be substituted by local VMs, generated identities, copied logs or one operator controlling multiple machines.

## 1. Roles and independence

For P14, recruit independent operators who control their own machines and networks. At minimum include residential NAT hosts and public/VPS hosts. Bootstrap, relay, validator, reviewer/adjudicator and ordinary contributor roles must remain operationally distinct. A bootstrap or relay role grants no governance authority.

For P15, maintain at least 20 independently operated hosts across at least three network regions for 30 consecutive days. A material safety failure restarts the observation window. Each operator must retain ownership of their node identity and must not share private signing material.

Independence is established by external evidence and review, not inferred from IP address, ASN, geography, node ID, peer ID, key count or hostname.

## 2. Candidate freeze

Before P14 evidence is accepted, freeze one candidate release and public network profile. Before the P15 30-day clock starts, freeze the exact permissionless candidate and profile used for the observation window.

Record:

- release version and package SHA-256;
- full source commit;
- network-profile fingerprint;
- application genesis hash;
- registry-policy ID;
- bootstrap and relay endpoint set;
- supported operating system and architecture;
- runtime/model manifest IDs;
- observation-window start time;
- evidence campaign identifier.

A code, package, profile, genesis, registry-policy, settlement-rule or security change that affects the observed safety boundary creates a new candidate. For P15 this restarts the 30-day window unless an independent reviewer documents why the change cannot affect the measured safety properties and the production contract explicitly permits preserving the window.

Never distribute private node, validator, reviewer or release-signing keys in the repository or evidence bundle.

## 3. Operator enrollment

Each operator performs a fresh installation and records only public metadata:

- operator evidence ID assigned outside the node protocol;
- country/region at coarse granularity only;
- access class: residential NAT, CGNAT where known, or public/VPS;
- DAINet node ID and libp2p peer ID;
- software version and package hash;
- profile fingerprint and application genesis;
- whether bootstrap, relay, validator, reviewer/adjudicator or ordinary contributor roles are enabled;
- an external independence-attestation reference.

Do not infer operator independence from IP addresses, node IDs or key count. Independence is an externally reviewed property.

## 4. P14 invited Internet testnet scenarios

Run each scenario against independently operated hosts and preserve timestamps, node IDs, peer IDs, transport path and failure/recovery notes.

1. Direct authenticated TCP between public-reachable hosts.
2. Direct authenticated QUIC between public-reachable hosts.
3. Residential NAT to public host.
4. Residential NAT to residential NAT through Circuit Relay v2.
5. DCUtR upgrade attempt after relay connection, with the resulting direct or relay-fallback state recorded.
6. DNS bootstrap resolution under the pinned public profile.
7. Loss of one bootstrap operator while peers remain connected/discoverable.
8. Loss of a relay during active but non-critical work, followed by recovery through another relay or direct path.
9. Node restart with identity, profile and durable state preserved.
10. GUI onboarding by an operator who did not build DAINet.
11. Pause/resume and owner resource-limit enforcement during public connectivity.
12. Model discovery/retrieval only from records accepted by the configured registry policy.
13. Governed provider execution, independent review and finalized settlement observation using independent hosts for the relevant roles.
14. Review rejection and challenge/adjudication path using independently operated reviewers/adjudicators.
15. Partition a client from fresh finality while leaving cached display state available; spending must remain unavailable and the UI/API must report stale/unavailable state explicitly.
16. Registry rejection/revocation during a partition and after healing; nodes must converge without accepting stale revoked state as current admission.
17. Replica-holder loss followed by bounded repair without exceeding configured storage/resource limits.
18. Validator loss/rotation under the governed consensus path, including finality verification after the committee transition.

P14 is not accepted until failures found during these runs are dispositioned and the fixes are rerun on independent hosts.

## 5. P07/P08 hostile-ingress scenarios

Exercise bounded abuse without disabling existing transport/resource limits:

- malformed protocol frames;
- slow/incomplete request bodies;
- repeated connection attempts before peer identity is known;
- authenticated connection floods;
- DHT spam and oversized/invalid records;
- oversized artifact requests;
- repeated job reservation/start attempts;
- stale/replayed capability advertisements;
- invalid registry records;
- invalid settlement transactions and sequence replay;
- bootstrap and relay churn.

Record CPU, RAM, open connection count, request rejection reason and recovery. Do not publish sensitive infrastructure details that increase attackability.

A resource-exhaustion or authorization failure that can cross configured bounds is a material safety failure until dispositioned.

## 6. P15 sustained permissionless observation

The P15 window starts only after the permissionless profile is frozen for the candidate and all participating operators are on a release accepted for observation.

Required minimums for every day of the window:

- at least 20 independently operated hosts;
- at least three network regions;
- open contributor joining without a contributor allowlist;
- daily bootstrap/relay reachability checks;
- daily peer/churn metrics;
- catalog retrieval and revocation propagation checks;
- storage/replication health and repair evidence;
- finalized settlement health, including explicit unavailable/stale states;
- incident log, including "none observed" when applicable;
- package/profile hashes unchanged unless the observation window is intentionally restarted.

A material safety failure, consensus/finality safety failure, unauthorized spend, double settlement, unbounded resource failure, or security fix that changes the candidate restarts the 30-day observation window.

The campaign validator checks numeric/date completeness only. It does not prove operator independence, geography, security or acceptance.

## 7. Evidence layout

Use one directory per observation campaign outside the repository while it is active. Only sanitized final evidence may be copied under `docs/public/evidence/`.

Recommended layout:

```text
campaign/
  campaign.json
  operators/
    <evidence-id>/
      enrollment.json
      daily/
        YYYY-MM-DD.json
  scenarios/
    <scenario-id>/
      result.json
  incidents/
    <incident-id>.json
  summary.json
```

No private keys, raw home directories, validator private state, authentication tokens, exact residential addresses or credentials may enter the evidence tree.

## 8. Campaign validator fields

`campaign.json` minimum fields used by the validator:

- `schema_version`: `1`;
- `mode`: `invited-testnet` or `permissionless-testnet`;
- `release_sha256`: lowercase 64-character hex;
- `profile_fingerprint`: lowercase 64-character hex;
- `application_genesis`: lowercase 64-character hex;
- `source_commit`: full lowercase 40-character Git commit SHA;
- `observation_start`: ISO date;
- `observation_end`: ISO date.

Each `operators/<evidence-id>/enrollment.json` must bind that operator to the same release hash, profile fingerprint and application genesis, and include `schema_version`, `evidence_id`, `independence_attested`, `independence_attestation_ref`, `access_class`, `region`, `node_id` and `peer_id`.

Each daily JSON record must include `schema_version`, `date`, the same release hash/profile fingerprint/application genesis, and `material_safety_failure`. A changed candidate hash or a material safety failure causes validation failure and requires the observation campaign/window to be restarted or explicitly superseded.

The validator rejects obvious sensitive-field names including private keys, passwords, tokens, mnemonics, seeds and exact residential addresses. This is a safety check, not a complete DLP system; evidence still requires human review before publication.

## 9. Daily record operational content

In addition to the validator's minimum fields, each operator daily record should include:

- software version;
- node/peer IDs;
- observed connected peer count;
- bootstrap and relay reachability summary;
- current transport paths where safely reportable;
- replication-health summary;
- catalog state summary;
- finalized-settlement state (`finalized`, `stale` or `unavailable`);
- resource-limit breaches, if any;
- incident references.

Metrics are evidence, not a reason to exclude failed nodes from denominators.

## 10. Acceptance boundary

A validator result of `valid: true` means only that the supplied campaign files are internally complete enough for external review. A `p15_numeric_minimums_present: true` result means only that the host/region/day counts and daily-file continuity meet the numeric minimums in the supplied evidence. Neither result proves independence, safe operation, security review or production acceptance.

P16 independent security/release review, P17 production topology/signing/profile deployment and P18 fresh-user production acceptance remain mandatory after P14/P15.
