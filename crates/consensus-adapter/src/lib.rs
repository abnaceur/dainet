//! Experimental governance ABCI 0.38 adapter. Not a public settlement service.
//! CometBFT supplies consensus; this local trusted interface never verifies it.
mod backend;
pub mod finality_source;
pub mod transport;
use anyhow::{ensure, Context, Result};
use backend::{Backend, Evaluation};
use dainet_governance::{
    journal::Journal, wire::Genesis, Governance, APPLICATION_VERSION, MAX_TRANSACTIONS_PER_BLOCK,
};
use prost::Message;
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};
use tendermint_proto::v0_38::{
    abci::*,
    crypto::{public_key, PublicKey},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AppGenesis {
    governance_genesis: Option<String>,
    application_genesis: Option<String>,
    reference_genesis: Option<String>,
}

pub struct Adapter {
    journal: Backend,
    genesis: Vec<u8>,
    chain_id: String,
    pending: Option<Pending>,
    reference_history: BTreeMap<u64, dainet_public_application::reference::Application>,
}
struct Pending {
    block: Vec<u8>,
    hash: Vec<u8>,
    response: ResponseFinalizeBlock,
}
impl Adapter {
    pub fn open(path: &Path, genesis: &[u8], budget: u64) -> Result<Self> {
        let journal = Journal::open(path, genesis, budget)?;
        let parsed = Genesis::decode(genesis)?;
        let chain_id = format!("dainet-{}", hex::encode(&parsed.network[..20]));
        Ok(Self {
            journal: Backend::Governance(journal),
            genesis: genesis.to_vec(),
            chain_id,
            pending: None,
            reference_history: BTreeMap::new(),
        })
    }
    pub fn open_combined(path: &Path, genesis: &[u8], budget: u64) -> Result<Self> {
        let journal = dainet_public_application::journal::Journal::open(path, genesis, budget)?;
        let chain_id = format!(
            "dainet-{}",
            hex::encode(&journal.state().genesis_id()[..20])
        );
        Ok(Self {
            journal: Backend::Combined(journal),
            genesis: genesis.to_vec(),
            chain_id,
            pending: None,
            reference_history: BTreeMap::new(),
        })
    }
    /// Explicitly opt in to reservation-only governed reference rules. The
    /// legacy application proof endpoints remain unavailable for this backend.
    pub fn open_reference(path: &Path, genesis: &[u8], budget: u64) -> Result<Self> {
        Self::open_reference_retained(path, genesis, budget, 100_000)
    }
    /// Local storage policy only; the state machine and chain identity are unchanged.
    pub fn open_reference_retained(
        path: &Path,
        genesis: &[u8],
        budget: u64,
        max_blocks: u64,
    ) -> Result<Self> {
        let journal = dainet_public_application::journal::GovernedReferenceJournal::open_retained(
            path, genesis, budget, max_blocks,
        )?;
        let chain_id = format!(
            "dainet-{}",
            hex::encode(&journal.state().genesis_id()[..20])
        );
        let reference_history = journal
            .recent_states()
            .map(|(height, state)| (*height, state.clone()))
            .collect();
        Ok(Self {
            journal: Backend::Reference(journal),
            genesis: genesis.to_vec(),
            chain_id,
            pending: None,
            reference_history,
        })
    }
    pub fn root(&self) -> Vec<u8> {
        self.journal.root()
    }
    pub fn application(&self) -> Option<&dainet_public_application::Application> {
        self.journal.application()
    }
    pub fn chain_id(&self) -> &str {
        &self.chain_id
    }
    pub fn state(&self) -> &Governance {
        self.journal.governance()
    }
    fn evaluate(&self, height: i64, txs: &[Vec<u8>]) -> Result<Evaluation> {
        self.journal.evaluate(height, txs)
    }
    fn all_valid(&self, height: i64, txs: &[Vec<u8>]) -> bool {
        self.evaluate(height, txs)
            .is_ok_and(|e| e.accepted.iter().all(|ok| *ok))
    }
    pub fn handle(&mut self, request: Request) -> Result<Response> {
        use request::Value as Q;
        use response::Value as R;
        let value = match request.value.context("missing ABCI request")? {
            Q::Echo(q) => R::Echo(ResponseEcho { message: q.message }),
            Q::Flush(_) => R::Flush(ResponseFlush {}),
            Q::Info(q) => {
                ensure!(
                    q.abci_version == "2.0.0" && q.block_version == 11,
                    "unsupported ABCI engine version"
                );
                R::Info(ResponseInfo {
                    data: "dainet draft application; no public credit authority".into(),
                    version: "0.1.0-draft".into(),
                    app_version: APPLICATION_VERSION as u64,
                    last_block_height: self.state().height() as i64,
                    last_block_app_hash: self.root().into(),
                })
            }
            Q::InitChain(q) => {
                ensure!(
                    self.state().height() == 0 && self.pending.is_none(),
                    "already initialized history"
                );
                ensure!(
                    q.chain_id == self.chain_id && q.initial_height == 1,
                    "wrong chain or initial height"
                );
                ensure!(q.app_state_bytes.len() <= 600_000, "genesis bounds");
                let app: AppGenesis = serde_json::from_slice(&q.app_state_bytes)?;
                let encoded = match (
                    &self.journal,
                    app.governance_genesis,
                    app.application_genesis,
                    app.reference_genesis,
                ) {
                    (Backend::Governance(_), Some(g), None, None) => g,
                    (Backend::Combined(_), None, Some(a), None) => a,
                    (Backend::Reference(_), None, None, Some(r)) => r,
                    _ => anyhow::bail!("wrong application genesis mode"),
                };
                ensure!(
                    hex::decode(encoded)? == self.genesis,
                    "app genesis mismatch"
                );
                let mut actual = BTreeMap::new();
                for validator in &q.validators {
                    let key = match &validator
                        .pub_key
                        .as_ref()
                        .context("missing validator key")?
                        .sum
                    {
                        Some(public_key::Sum::Ed25519(key)) => key.to_vec(),
                        _ => anyhow::bail!("unsupported validator key"),
                    };
                    ensure!(
                        validator.power == 1 && actual.insert(key, 1).is_none(),
                        "unequal or duplicate validator"
                    );
                }
                let expected: BTreeMap<_, _> = self
                    .state()
                    .members()
                    .iter()
                    .map(|m| (m.key.clone(), 1))
                    .collect();
                ensure!(
                    actual == expected,
                    "consensus committee differs from governance genesis"
                );
                let params = q.consensus_params.context("missing consensus limits")?;
                let block = params.block.context("missing block limits")?;
                ensure!(
                    block.max_bytes > 0 && block.max_bytes <= 524_288,
                    "consensus block limit too large"
                );
                ensure!(
                    params
                        .abci
                        .is_none_or(|a| a.vote_extensions_enable_height == 0),
                    "vote extensions unsupported"
                );
                R::InitChain(ResponseInitChain {
                    consensus_params: None,
                    validators: q.validators,
                    app_hash: self.root().into(),
                })
            }
            Q::CheckTx(q) => {
                let code =
                    u32::from(!self.all_valid(self.state().height() as i64 + 1, &[q.tx.to_vec()]));
                R::CheckTx(ResponseCheckTx {
                    code,
                    codespace: "dainet-draft-governance".into(),
                    ..Default::default()
                })
            }
            Q::PrepareProposal(q) => {
                let mut selected: Vec<Vec<u8>> = Vec::new();
                let mut used = 0_i64;
                for tx in q.txs.into_iter().take(256) {
                    if selected.len() == MAX_TRANSACTIONS_PER_BLOCK {
                        break;
                    }
                    let size = tx.len() as i64;
                    if size == 0
                        || size > self.journal.transaction_limit() as i64
                        || used + size > q.max_tx_bytes
                    {
                        continue;
                    }
                    selected.push(tx.to_vec());
                    if self.all_valid(q.height, &selected) {
                        used += size;
                    } else {
                        selected.pop();
                    }
                }
                R::PrepareProposal(ResponsePrepareProposal {
                    txs: selected.into_iter().map(Into::into).collect(),
                })
            }
            Q::ProcessProposal(q) => {
                let txs: Vec<_> = q.txs.into_iter().map(|t| t.to_vec()).collect();
                let status = if self.all_valid(q.height, &txs) { 1 } else { 2 };
                R::ProcessProposal(ResponseProcessProposal { status })
            }
            Q::FinalizeBlock(q) => {
                ensure!(q.hash.len() == 32, "missing decided block hash");
                let txs: Vec<_> = q.txs.into_iter().map(|t| t.to_vec()).collect();
                let Evaluation {
                    governance: next,
                    accepted,
                    bytes,
                    root,
                } = self.evaluate(q.height, &txs)?;
                if let Some(pending) = &self.pending {
                    ensure!(
                        pending.hash == q.hash && pending.block == bytes,
                        "conflicting uncommitted finalization"
                    );
                    return Ok(Response {
                        value: Some(R::FinalizeBlock(pending.response.clone())),
                    });
                }
                let mut updates = Vec::new();
                for old in self.state().members() {
                    if !next.members().iter().any(|m| m.key == old.key) {
                        updates.push(update(&old.key, 0));
                    }
                }
                for new in next.members() {
                    if !self.state().members().iter().any(|m| m.key == new.key) {
                        updates.push(update(&new.key, 1));
                    }
                }
                // Activation events precede exactly one outcome for every transaction.
                let tx_results = accepted
                    .iter()
                    .map(|accepted| ExecTxResult {
                        code: u32::from(!accepted),
                        codespace: "dainet-draft-governance".into(),
                        ..Default::default()
                    })
                    .collect();
                let response = ResponseFinalizeBlock {
                    tx_results,
                    validator_updates: updates,
                    app_hash: root.into(),
                    ..Default::default()
                };
                self.pending = Some(Pending {
                    block: bytes,
                    hash: q.hash.to_vec(),
                    response: response.clone(),
                });
                R::FinalizeBlock(response)
            }
            Q::Commit(_) => {
                if let Some(pending) = &self.pending {
                    self.journal.append(&pending.block)?;
                    ensure!(
                        self.root() == pending.response.app_hash,
                        "commit root mismatch"
                    );
                    if let Some(app) = self.journal.reference_application() {
                        self.reference_history.insert(app.height(), app.clone());
                        while self.reference_history.len() > 64 {
                            let oldest = *self
                                .reference_history
                                .first_key_value()
                                .context("reference history")?
                                .0;
                            self.reference_history.remove(&oldest);
                        }
                    }
                    self.pending = None;
                }
                R::Commit(ResponseCommit { retain_height: 0 })
            }
            Q::Query(q) => {
                let response_height = if q.height > 0 {
                    q.height
                } else {
                    self.state().height() as i64
                };
                let result = (|| -> Result<Vec<u8>> {
                    if q.path.starts_with("/dainet/reference/") {
                        let current = self
                            .journal
                            .reference_application()
                            .context("reference application required")?;
                        let requested = if q.height == 0 {
                            current.height()
                        } else {
                            u64::try_from(q.height).context("invalid proof height")?
                        };
                        let app = match self.reference_history.get(&requested) {
                            Some(app) => app.clone(),
                            None => {
                                let app = self.journal.reference_state_at(requested)?;
                                self.reference_history.insert(requested, app.clone());
                                while self.reference_history.len() > 64 {
                                    let oldest = *self
                                        .reference_history
                                        .first_key_value()
                                        .context("reference history")?
                                        .0;
                                    self.reference_history.remove(&oldest);
                                }
                                app
                            }
                        };
                        ensure!(
                            q.prove && q.data.len() == 32,
                            "only retained committed reference proofs supported"
                        );
                        let kind = match q.path.as_str() {
                            "/dainet/reference/account-state/v1" => {
                                return app.state_proof(1, &q.data)
                            }
                            "/dainet/reference/reservation-state/v1" => {
                                return app.state_proof(2, &q.data)
                            }
                            "/dainet/reference/funded-assignment/v1" => {
                                return app.funded_assignment_proof(&q.data)
                            }
                            "/dainet/reference/funded-registry/v1" => {
                                return app.funded_registry_proof(&q.data)
                            }
                            "/dainet/reference/current-registry/v1" => {
                                let assignment =
                                    app.reservations().current_assignment_for(&q.data)?;
                                return app.inclusion_proof(6, &assignment.registry_policy);
                            }
                            "/dainet/reference/account/v1" => 1,
                            "/dainet/reference/reservation/v1" => 2,
                            "/dainet/reference/policy/v1" => 3,
                            "/dainet/reference/assignment/v1" => 4,
                            "/dainet/reference/registry/v1" => 6,
                            "/dainet/reference/catalog/v1" => 7,
                            _ => anyhow::bail!("unsupported reference proof query"),
                        };
                        return app.inclusion_proof(kind, &q.data);
                    }
                    let app = self
                        .application()
                        .context("combined application required")?;
                    ensure!(
                        q.prove
                            && q.data.len() == 32
                            && (q.height == 0 || q.height == app.height() as i64),
                        "only current committed proof queries supported"
                    );
                    let kind = match q.path.as_str() {
                        "/dainet/account/v1" => 1,
                        "/dainet/hold/v1" => 2,
                        _ => anyhow::bail!("unsupported proof query"),
                    };
                    app.inclusion_proof(kind, &q.data)
                })();
                R::Query(match result {
                    Ok(value) => ResponseQuery {
                        code: 0,
                        key: q.data,
                        value: value.into(),
                        height: response_height,
                        codespace: "dainet-inclusion-v1".into(),
                        ..Default::default()
                    },
                    Err(_) => ResponseQuery {
                        code: 1,
                        log: "Unsupported, unavailable or invalid committed proof query".into(),
                        ..Default::default()
                    },
                })
            }
            Q::ListSnapshots(_) => R::ListSnapshots(ResponseListSnapshots::default()),
            Q::OfferSnapshot(_) => R::OfferSnapshot(ResponseOfferSnapshot { result: 3 }),
            Q::LoadSnapshotChunk(_) => R::LoadSnapshotChunk(ResponseLoadSnapshotChunk::default()),
            Q::ApplySnapshotChunk(_) => R::ApplySnapshotChunk(ResponseApplySnapshotChunk {
                result: 2,
                ..Default::default()
            }),
            Q::ExtendVote(_) | Q::VerifyVoteExtension(_) => {
                anyhow::bail!("vote extensions disabled")
            }
        };
        Ok(Response { value: Some(value) })
    }
}
fn update(key: &[u8], power: i64) -> ValidatorUpdate {
    ValidatorUpdate {
        pub_key: Some(PublicKey {
            sum: Some(public_key::Sum::Ed25519(key.to_vec())),
        }),
        power,
    }
}
