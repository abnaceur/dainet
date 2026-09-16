#!/usr/bin/env python3
from pathlib import Path


def replace(path: str, old: str, new: str) -> None:
    p = Path(path)
    text = p.read_text()
    count = text.count(old)
    if count != 1:
        raise SystemExit(f"{path}: expected exactly one match, found {count}: {old[:80]!r}")
    p.write_text(text.replace(old, new, 1))

# Expose the bounded loopback consensus client and bind its endpoint into config.
replace(
    "crates/api/src/lib.rs",
    "pub mod management;\npub mod public_profile;\n",
    "pub mod consensus;\npub mod management;\npub mod public_profile;\n",
)
replace(
    "crates/api/src/lib.rs",
    '    #[serde(default, skip_serializing_if = "Option::is_none")]\n    pub trusted_profile_fingerprint: Option<String>,\n    pub mode: String,\n',
    '    #[serde(default, skip_serializing_if = "Option::is_none")]\n    pub trusted_profile_fingerprint: Option<String>,\n    /// Optional local CometBFT RPC used only for transaction submission. It is\n    /// never a trust source and must be a numeric loopback endpoint.\n    #[serde(default, skip_serializing_if = "Option::is_none")]\n    pub consensus_rpc: Option<String>,\n    pub mode: String,\n',
)
replace(
    "crates/api/src/lib.rs",
    "            trusted_profile_fingerprint: None,\n            mode: \"private\".into(),\n",
    "            trusted_profile_fingerprint: None,\n            consensus_rpc: None,\n            mode: \"private\".into(),\n",
)
replace(
    "crates/api/src/lib.rs",
    "        if self.schema_version != 1 {\n            bail!(\"unsupported configuration schema\");\n        }\n        match self.mode.as_str() {\n",
    "        if self.schema_version != 1 {\n            bail!(\"unsupported configuration schema\");\n        }\n        if let Some(address) = &self.consensus_rpc {\n            consensus::validate_loopback(address)?;\n        }\n        match self.mode.as_str() {\n",
)
replace(
    "crates/api/src/lib.rs",
    "                if self.network_profile.is_some() || self.trusted_profile_fingerprint.is_some() {\n                    bail!(\"private configuration cannot install a public network trust profile\");\n                }\n",
    "                if self.network_profile.is_some() || self.trusted_profile_fingerprint.is_some() {\n                    bail!(\"private configuration cannot install a public network trust profile\");\n                }\n                if self.consensus_rpc.is_some() {\n                    bail!(\"private configuration cannot enable public consensus submission\");\n                }\n",
)

# Expose the finality-aware reviewer/adjudicator start signer.
replace(
    "crates/finality-verifier/src/lib.rs",
    "pub mod reference;\npub mod reference_start;\n",
    "pub mod reference;\npub mod reference_role;\npub mod reference_start;\n",
)

# Add the daemon-side same-user local transaction submission control. The
# authoritative ABCI state machine still validates the transaction; this merely
# hands bytes to the configured loopback CometBFT RPC and reports no finality.
replace(
    "crates/daemon/src/main.rs",
    "                        if let Some(operation)=request.store {\n                            if !operation.peer.is_empty() {\n",
    "                        if let Some(operation)=request.store {\n                            if operation.operation==dainet_api::consensus::PUBLIC_SUBMIT_OPERATION {\n                                if !operation.peer.is_empty() || !operation.id.is_empty() || operation.offset!=0 {error=\"invalid_public_submit_request\".into();}\n                                else if let Some(rpc)=engine.config.consensus_rpc.as_deref() {\n                                    match dainet_api::consensus::submit_loopback(rpc,&operation.data,16_400).await {\n                                        Ok(receipt)=>match serde_json::to_vec(&receipt) {Ok(data)=>store_reply=Some(dainet_store::rpc::Response{data,..Default::default()}),Err(e)=>error=e.to_string()},\n                                        Err(e)=>error=e.to_string(),\n                                    }\n                                } else {error=\"public_consensus_submission_disabled\".into();}\n                            }\n                            else if !operation.peer.is_empty() {\n",
)

# Current readiness text predates merged relay/permissionless/reviewer work.
p = Path("docs/public/PUBLIC_NETWORK_READINESS_TRACKER.md")
text = p.read_text()
text = text.replace(
    "The source supports a candidate **invited public Internet testnet** using explicit public IPv4/IPv6 TCP or QUIC endpoints, authenticated peer identities and an invited allowlist. PR #3 additionally requires the application mode to match the network mode and requires an operator-pinned network profile before Internet startup.\n\nThis is not yet a permissionless public network. It is not a production settlement network. It must not be marketed as production-ready until the contract's P07-P18 gates are accepted with actual evidence.\n",
    "The source supports candidate **invited and permissionless public Internet testnet** modes under an operator-pinned network profile. Public transport includes authenticated TCP/QUIC, DNS bootstrap, Circuit Relay v2 and DCUtR; permissionless contributors are gated by signed capabilities before storage/compute service. The pinned profile also binds the exact configured model-registry policy.\n\nFunded reference rules now include finalized provider starts/results, independently recomputed review decisions, quorum review certificates, signed challenges, independently recomputed adjudication decisions and canonical review/adjudication transactions. A bounded loopback-only CometBFT submission path reports local commit inclusion but deliberately does not claim cryptographic finality. This is still not a production public network: P07-P18 require the remaining finality/orchestration work and actual independent-network evidence.\n",
)
if "## Phase 6 source boundary" not in text:
    text += """

## Phase 6 source boundary

Phase 6 closes the remaining local decision-construction gaps for governed reference work: reviewers can accept or reject only after actual pinned-runtime recomputation; active disputes can be challenged and independently adjudicated; reviewer/adjudicator role starts are signed from fresh finalized rules-v3 state with durable sequence reservation; and quorum certificates can be converted to the exact governed application transactions. A numeric-loopback-only CometBFT JSON-RPC submitter is shared by operator tooling and the daemon and returns receipts with `finality=false` by construction.

This source work does **not** close the external contract. P07/P08 still need real Internet/NAT/relay and hostile-ingress evidence. P09-P13 still need sustained public adversarial/economic/governance evidence and independently verified finalized state at runtime. P14/P15 require independent operators and the defined sustained observation window. P16-P18 require independent security review, production deployment and fresh-user acceptance.
"""
p.write_text(text)
