//! Broker-owned trust; node state and supplied registry names are never authority.
use anyhow::{ensure, Context, Result};
use dainet_finality_verifier::{
    decode_light_block_json,
    journal::DurableVerifier,
    reference::{CurrentReferenceProofs, CurrentReferenceQuery, CurrentReferenceSnapshot},
    Checkpoint, TrustPolicy,
};
use dainet_protocol::runtime::{RegistryUpdate, MAX_REGISTRY_UPDATE};
use prost::Message;
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    time::Duration,
};
use tendermint::{Hash, Time};

pub const STATE_DIRECTORY: &str = "/var/lib/dainet-runtime";
#[cfg(test)]
mod catalog_tests;
mod floor;
mod recovery;

pub(crate) struct RegistryPin {
    pub fingerprint: String,
    pub rules: u32,
    pub checkpoint: Checkpoint,
    pub genesis: [u8; 32],
    pub policy: [u8; 32],
    pub network: String,
    pub trust_seconds: u64,
    pub maximum_age: u64,
}
impl RegistryPin {
    pub fn from_config(config: &dainet_api::Config) -> Result<Self> {
        let profile = config
            .network_profile
            .as_ref()
            .context("registry profile missing")?;
        let fingerprint = config
            .trusted_profile_fingerprint
            .as_ref()
            .context("registry profile pin missing")?;
        profile.verify_pin(fingerprint)?;
        ensure!(
            config.mode != "private" && matches!(profile.reference_rules()?, 5..=8),
            "governed broker registry requires explicit rules 5 through 8"
        );
        let key = |value: &str| -> Result<[u8; 32]> {
            hex::decode(value)?
                .try_into()
                .map_err(|_| anyhow::anyhow!("registry pin key length"))
        };
        Ok(Self {
            fingerprint: fingerprint.clone(),
            rules: profile.reference_rules()?,
            checkpoint: Checkpoint {
                chain_id: profile.chain_id.parse()?,
                height: profile.checkpoint_height,
                block_hash: Hash::Sha256(key(&profile.trusted_checkpoint)?),
            },
            genesis: key(&profile.genesis_hash)?,
            policy: key(&profile.work_policy)?,
            network: profile.network_id.clone(),
            trust_seconds: profile.trust_period_seconds,
            maximum_age: profile.maximum_header_age_seconds,
        })
    }
}

pub(crate) struct RegistryTrust {
    directory: PathBuf,
    base: PathBuf,
    pin: RegistryPin,
}
pub(crate) struct FundedRequest {
    evidence: dainet_protocol::runtime::FundedExecution,
    query: dainet_finality_verifier::reference::ReferenceQuery,
    scope: dainet_finality_verifier::reference_runtime::FundedRuntimeScope,
    validation: Option<(dainet_settlement::validation_work::ValidationJob, Vec<u8>)>,
    pipeline: Option<dainet_settlement::pipeline_work::StageJob>,
}
impl FundedRequest {
    pub fn validate_model(
        &self,
        policy: &dainet_registry::Policy,
        model: &dainet_store::manifest::Manifest,
        now: u64,
    ) -> Result<()> {
        if let Some((job, proposal)) = &self.validation {
            Self::validate_validation_model(job, proposal, policy, model, now)
        } else {
            if let Some(job) = &self.pipeline {
                Self::validate_pipeline_model(job, model)?;
            }
            dainet_registry::admitted_certificate(
                policy,
                model,
                &self.evidence.model_certificate,
                now,
            )
        }
    }
    pub(crate) fn validate_pipeline_model(
        job: &dainet_settlement::pipeline_work::StageJob,
        model: &dainet_store::manifest::Manifest,
    ) -> Result<()> {
        let parent = job.validate()?;
        model.validate()?;
        ensure!(
            parent.adapter == dainet_reference_execution::runtime_root()
                && model.id()? == format!("blake3:{}", hex::encode(&parent.model))
                && model.runtime == "gpt2-pipeline-v1"
                && model.validation_suite == "gpt2-reference-v1"
                && model.quantization == "float32"
                && model.minimum_vram == 0
                && model.minimum_ram >= 512 * 1024 * 1024,
            "funded pipeline model/adapter declaration mismatch"
        );
        dainet_store::manifest::execution_artifacts(model, job.stage)?;
        Ok(())
    }
    pub(crate) fn validate_validation_model(
        job: &dainet_settlement::validation_work::ValidationJob,
        proposal: &[u8],
        policy: &dainet_registry::Policy,
        model: &dainet_store::manifest::Manifest,
        now: u64,
    ) -> Result<()> {
        job.units()?;
        ensure!(
            job.adapter == dainet_reference_execution::runtime_root(),
            "unsupported validation adapter"
        );
        model.validate()?;
        ensure!(
            model.id()? == format!("blake3:{}", hex::encode(&job.model))
                && model.proposer == job.proposer
                && model.runtime == "smollm2-135m-instruct-v1"
                && model.validation_suite == "smollm2-pinned-greedy-v1"
                && model.minimum_ram == 2 * 1024 * 1024 * 1024,
            "funded validation model/suite mismatch"
        );
        dainet_store::manifest::execution_artifacts(model, 0)?;
        Self::validate_proposal(job, proposal, policy, now)
    }
    pub(crate) fn validate_proposal(
        job: &dainet_settlement::validation_work::ValidationJob,
        proposal: &[u8],
        policy: &dainet_registry::Policy,
        now: u64,
    ) -> Result<()> {
        let body = dainet_registry::verify(proposal, policy, now)?;
        ensure!(
            body.kind == 1
                && body.root == format!("blake3:{}", hex::encode(&job.model))
                && body.proposer == job.proposer
                && body.issuer == job.proposer
                && job.proposal == dainet_protocol::validation::proposal_commitment(proposal)?,
            "funded validation proposal scope"
        );
        Ok(())
    }
    fn validate_authority(
        &self,
        authority: &dainet_finality_verifier::reference_runtime::FundedRuntimeAuthority,
        now: Time,
    ) -> Result<()> {
        if let Some((job, proposal)) = &self.validation {
            job.validate_funding(
                authority.snapshot().assignment(),
                authority.snapshot().reservation(),
            )?;
            Self::validate_proposal(
                job,
                proposal,
                &authority.registry().policy()?,
                now.unix_timestamp().try_into()?,
            )?;
        }
        if let Some(job) = &self.pipeline {
            job.validate_funding(
                authority.snapshot().assignment(),
                authority.snapshot().reservation(),
            )?;
        }
        Ok(())
    }
    fn proofs(&self) -> dainet_finality_verifier::reference_runtime::FundedRuntimeProofs<'_> {
        dainet_finality_verifier::reference_runtime::FundedRuntimeProofs {
            reference: dainet_finality_verifier::reference::ReferenceProofs {
                account: &self.evidence.account_proof,
                reservation: &self.evidence.reservation_proof,
                assignment: &self.evidence.assignment_proof,
                policy: &self.evidence.policy_proof,
            },
            registry: &self.evidence.registry_proof,
        }
    }
}
impl RegistryTrust {
    pub fn funded_request(
        &self,
        request: &dainet_protocol::runtime::Request,
    ) -> Result<FundedRequest> {
        use dainet_finality_verifier::{
            reference::ReferenceQuery,
            reference_runtime::FundedRuntimeScope,
            work::{ReferenceJob, WorkPolicy},
        };
        use dainet_protocol::runtime::FundedExecution;
        ensure!(
            request.version == 1
                && matches!(
                    request.purpose,
                    4 | dainet_protocol::validation::BROKER_PURPOSE
                        | dainet_protocol::pipeline::BROKER_PURPOSE
                )
                && request.encoded_len() <= 65536
                && request.assistant_prefix.is_empty()
                && (request.stage_input.is_empty()
                    || request.purpose == dainet_protocol::pipeline::BROKER_PURPOSE)
                && request.providers.is_empty()
                && request.max_budget == 0
                && request.budget_parent.is_empty()
                && request.mode == "local"
                && request.device == "cpu",
            "funded runtime request shape"
        );
        let mut pipeline = None;
        let (evidence, validation) = if request.purpose == dainet_protocol::pipeline::BROKER_PURPOSE
        {
            ensure!(self.pin.rules == 8, "funded pipeline requires rules 8");
            let parsed = dainet_protocol::pipeline::BrokerRequest::parse(
                request,
                &dainet_reference_execution::runtime_root(),
            )?;
            let job = parsed.job.context("pipeline job")?;
            ensure!(
                job.validate()?.genesis == self.pin.genesis,
                "pipeline application scope"
            );
            pipeline = Some(job);
            (parsed.funding.context("pipeline funding")?, None)
        } else if request.purpose == dainet_protocol::validation::BROKER_PURPOSE {
            ensure!(self.pin.rules == 8, "funded validation requires rules 8");
            let parsed = dainet_protocol::validation::BrokerRequest::parse(
                request,
                &dainet_reference_execution::runtime_root(),
            )?;
            let job = parsed.job.context("validation job")?;
            ensure!(
                job.genesis == self.pin.genesis,
                "validation application scope"
            );
            (
                parsed.funding.context("validation funding")?,
                Some((job, parsed.proposal)),
            )
        } else {
            let evidence = FundedExecution::decode(request.certificate.as_slice())?;
            ensure!(
                evidence.encode_to_vec() == request.certificate,
                "funded runtime canonical encoding"
            );
            ensure!(
                evidence.runtime == dainet_reference_execution::runtime_root()
                    && evidence.suite == dainet_reference_execution::suite_root(),
                "unsupported funded executable"
            );
            (evidence, None)
        };
        ensure!(
            evidence.profile_fingerprint == self.pin.fingerprint,
            "funded runtime canonical/profile scope"
        );
        dainet_store::manifest::validate_hash(&request.model_root)?;
        let model = hex::decode(&request.model_root[7..])?;
        let key = |value: &[u8]| -> Result<[u8; 32]> {
            value.try_into().context("funded runtime key length")
        };
        let selected_policy = if self.pin.rules == 8 {
            ensure!(
                evidence.work_policy.iter().any(|b| *b != 0),
                "funded catalog policy missing"
            );
            key(&evidence.work_policy)?
        } else {
            ensure!(
                evidence.work_policy.is_empty(),
                "legacy funded policy selector"
            );
            self.pin.policy
        };
        let policy = WorkPolicy {
            application_genesis: self.pin.genesis.to_vec(),
            provider: evidence.executor.clone(),
            policy: selected_policy.to_vec(),
            suite: evidence.suite.clone(),
            model: model.clone(),
            runtime: evidence.runtime.clone(),
            maximum_header_age_seconds: self.pin.maximum_age,
            minimum_claim_lead_blocks: 2,
        };
        let job = if let Some(job) = &pipeline {
            job.commitment()?
        } else if let Some((job, _)) = &validation {
            job.commitment()?
        } else {
            ReferenceJob::new(&policy, request.prompt.clone(), request.max_tokens)?.commitment()
        };
        let scope = FundedRuntimeScope {
            executor: key(&evidence.executor)?,
            work_id: key(&evidence.work_id)?,
            start_nonce: key(&evidence.start_nonce)?,
            role: evidence.role,
            job,
            model: key(&model)?,
            runtime: key(&evidence.runtime)?,
            suite: key(&evidence.suite)?,
        };
        let query = ReferenceQuery {
            application_genesis: self.pin.genesis,
            payer: key(&evidence.payer)?,
            intent: key(&evidence.intent)?,
            policy: selected_policy,
            maximum_header_age_seconds: self.pin.maximum_age,
        };
        Ok(FundedRequest {
            evidence,
            query,
            scope,
            validation,
            pipeline,
        })
    }
    pub fn funded_authority(
        &self,
        request: &FundedRequest,
        now: Time,
    ) -> Result<dainet_registry::Policy> {
        let authority = self
            .verifier(&request.evidence.checkpoint, now)?
            .reference_funded_runtime_for_rules(
                self.pin.rules,
                &request.query,
                &self.pin.network,
                &request.scope,
                request.proofs(),
                now,
            )?;
        request.validate_authority(&authority, now)?;
        authority.registry().policy()
    }
    pub fn admit_funded(&self, request: &FundedRequest, now: Time) -> Result<()> {
        let history = if self.pin.rules >= 7 {
            Some(floor::History::open(&self.base, self.pin.genesis)?)
        } else {
            None
        };
        let mut verifier = self.verifier(&request.evidence.checkpoint, now)?;
        if let Some(history) = &history {
            history.cleanup(&mut verifier, now)?;
            history.check(&mut verifier, now)?;
        }
        if request.validation.is_some() || request.pipeline.is_some() {
            let authority = verifier.reference_funded_runtime_for_rules(
                self.pin.rules,
                &request.query,
                &self.pin.network,
                &request.scope,
                request.proofs(),
                now,
            )?;
            request.validate_authority(&authority, now)?;
        }
        verifier.admit_funded_runtime_for_rules(
            self.pin.rules,
            &request.query,
            &self.pin.network,
            &request.scope,
            request.proofs(),
            now,
        )?;
        // A checkpoint/profile change for the same application must not reset
        // execution history. Persist this shared marker before launching work.
        // Any failure leaves the per-profile tombstone consumed (fail closed).
        let history_root = self.base.join("execution-history");
        create_private_directory(&history_root, &self.base, None)?;
        let namespace = history_root.join(hex::encode(self.pin.genesis));
        create_private_directory(&namespace, &history_root, Some(64))?;
        ensure!(
            if let Some(history) = &history {
                history.marker_count()?
            } else {
                fs::read_dir(&namespace)?.count()
            } < 4096,
            "application runtime history capacity"
        );
        let mut key = request.query.intent.to_vec();
        key.extend_from_slice(&request.scope.work_id);
        let name = hex::encode(blake3::derive_key(
            "dainet/broker-runtime-tombstone/v1",
            &key,
        ));
        let mut marker = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(namespace.join(name))
            .context(
                "funded line already consumed under this application or journal unavailable",
            )?;
        marker.write_all(&key)?;
        marker.write_all(&request.scope.job)?;
        marker.sync_all()?;
        fs::File::open(namespace)?.sync_all()?;
        Ok(())
    }
    pub fn new(base: &Path, pin: RegistryPin) -> Result<Self> {
        private_directory(base)?;
        let name = pin
            .fingerprint
            .strip_prefix("blake3:")
            .unwrap_or(&pin.fingerprint);
        ensure!(
            name.len() == 64
                && name
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "registry fingerprint encoding"
        );
        let directory = base.join(name);
        if !directory.exists() {
            ensure!(
                fs::read_dir(base)?.count() < 64,
                "broker profile capacity reached"
            );
            fs::create_dir(&directory)?;
            fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
            fs::File::open(base)?.sync_all()?;
        }
        private_directory(&directory)?;
        Ok(Self {
            directory,
            base: base.to_path_buf(),
            pin,
        })
    }
    fn verifier(&self, initial: &[u8], now: Time) -> Result<DurableVerifier> {
        let seal = std::sync::Arc::new(dainet_identity::Identity::load_or_create(
            &self.directory.join("restart-seal.key"),
        )?);
        DurableVerifier::open_with_identity(
            &self.directory.join("finality.sqlite3"),
            &self.pin.checkpoint,
            initial,
            TrustPolicy {
                trusting_period: Duration::from_secs(self.pin.trust_seconds),
                clock_drift: Duration::from_secs(2),
            },
            now,
            seal,
        )
    }
    pub fn height(&self, initial: &[u8], now: Time) -> Result<u64> {
        Ok(self.verifier(initial, now)?.checkpoint().height)
    }
    pub fn retirement_hints(
        &self,
        initial: &[u8],
        now: Time,
    ) -> Result<Vec<crate::runtime_registry_client::RetirementHint>> {
        if self.pin.rules < 7 {
            return Ok(Vec::new());
        }
        Ok(self
            .verifier(initial, now)?
            .pending_work_retirements()?
            .into_iter()
            .take(8)
            .map(|f| crate::runtime_registry_client::RetirementHint {
                payer: hex::encode(f.payer),
                intent: hex::encode(f.intent),
            })
            .collect())
    }
    fn current(
        &self,
        verifier: &mut DurableVerifier,
        update: &RegistryUpdate,
        now: Time,
    ) -> Result<CurrentReferenceSnapshot> {
        ensure!(
            update.profile_fingerprint == self.pin.fingerprint,
            "broker registry profile mismatch"
        );
        let current = verifier.reference_current_for_rules(
            self.pin.rules,
            &CurrentReferenceQuery {
                application_genesis: self.pin.genesis,
                policy: self.pin.policy,
                maximum_header_age_seconds: self.pin.maximum_age,
            },
            CurrentReferenceProofs {
                assignment: &update.assignment,
                policy: &update.policy,
                registry: &update.registry,
            },
            now,
        )?;
        ensure!(
            current
                .registry()
                .is_none_or(|p| p.network == self.pin.network),
            "broker registry network mismatch"
        );
        Ok(current)
    }
    fn catalog_current(
        &self,
        verifier: &mut DurableVerifier,
        update: &RegistryUpdate,
        now: Time,
    ) -> Result<Vec<CurrentReferenceSnapshot>> {
        use dainet_finality_verifier::reference::CatalogQuery;
        if self.pin.rules != 8 {
            ensure!(
                update.catalog.is_empty() && update.catalog_slots.is_empty(),
                "legacy broker catalog fields"
            );
            return Ok(vec![]);
        }
        let catalog = verifier.reference_catalog_for_rules(
            8,
            &CatalogQuery {
                application_genesis: self.pin.genesis,
                maximum_header_age_seconds: self.pin.maximum_age,
            },
            &update.catalog,
            now,
        )?;
        ensure!(
            catalog.index().entries.len() == update.catalog_slots.len(),
            "incomplete broker catalog"
        );
        let mut slots = Vec::with_capacity(update.catalog_slots.len());
        for (entry, proofs) in catalog.index().entries.iter().zip(&update.catalog_slots) {
            let slot = verifier.reference_current_for_rules(
                8,
                &CurrentReferenceQuery {
                    application_genesis: self.pin.genesis,
                    policy: entry.policy.as_slice().try_into()?,
                    maximum_header_age_seconds: self.pin.maximum_age,
                },
                CurrentReferenceProofs {
                    assignment: &proofs.assignment,
                    policy: &proofs.policy,
                    registry: &proofs.registry,
                },
                now,
            )?;
            ensure!(
                slot.assignment().id()? == entry.assignment
                    && slot.finalized().root == catalog.finalized().root
                    && slot
                        .registry()
                        .is_none_or(|r| r.network == self.pin.network),
                "broker catalog assignment/root/network"
            );
            slots.push(slot);
        }
        Ok(slots)
    }
    pub fn update(&self, bytes: &[u8], now: Time) -> Result<u64> {
        ensure!(
            self.approval()?.is_none(),
            "broker recovery pending; finish or explicitly discard before forward updates"
        );
        let mut update = parse(bytes)?;
        ensure!(
            update.profile_fingerprint == self.pin.fingerprint
                && (1..=32).contains(&update.primary.len())
                && update.primary.len() == update.witness.len(),
            "registry header batch scope/count"
        );
        let mut verifier = self.verifier(&update.checkpoint, now)?;
        for (primary, witness) in update.primary.iter().zip(&update.witness) {
            let a = decode_light_block_json(primary)?;
            let b = decode_light_block_json(witness)?;
            let head = verifier.checkpoint();
            ensure!(a.height() == b.height(), "registry witness height mismatch");
            if a.height().value() == head.height + 1 {
                // Conflicting valid successors persist the verifier's safety latch.
                verifier.advance_with_witness(primary, witness, now)?;
            } else {
                ensure!(
                    a.height().value() == head.height
                        && a.signed_header.header.hash() == head.block_hash
                        && b.signed_header.header.hash() == head.block_hash,
                    "registry nonadjacent or conflicting header"
                );
            }
        }
        let height = verifier.checkpoint().height;
        self.current(&mut verifier, &update, now)?;
        self.catalog_current(&mut verifier, &update, now)?;
        ensure!(
            self.pin.rules >= 7 || update.retirements.is_empty(),
            "retirement rules mismatch"
        );
        if self.pin.rules >= 7 {
            let history = floor::History::open(&self.base, self.pin.genesis)?;
            history.check(&mut verifier, now)?;
            for item in &update.retirements {
                verifier.retire_observed_work_for_rules(
                    self.pin.rules,
                    dainet_finality_verifier::journal::WorkRetirement {
                        genesis: self.pin.genesis,
                        intent: item.intent.as_slice().try_into()?,
                        reservation_proof: &item.reservation,
                        maximum_header_age_seconds: self.pin.maximum_age,
                    },
                    now,
                )?;
            }
            history.cleanup(&mut verifier, now)?;
        }
        // Cache only proofs for this durable head. A later head makes any old
        // cache fail verification even if writing the new cache is interrupted.
        update.primary.clear();
        update.witness.clear();
        update.retirements.clear();
        self.persist(&update.encode_to_vec())?;
        Ok(height)
    }
    #[cfg(test)]
    pub fn authority(&self, now: Time) -> Result<CurrentReferenceSnapshot> {
        self.authority_for_model(None, now)
    }
    pub fn authority_for_model(
        &self,
        model: Option<&str>,
        now: Time,
    ) -> Result<CurrentReferenceSnapshot> {
        let path = self.directory.join("current.pb");
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(path)?;
        let meta = file.metadata()?;
        ensure!(
            meta.is_file()
                && meta.uid() == rustix::process::getuid().as_raw()
                && meta.mode() & 0o777 == 0o600
                && meta.len() <= MAX_REGISTRY_UPDATE as u64,
            "broker registry cache permissions/size"
        );
        let mut bytes = vec![];
        file.take(MAX_REGISTRY_UPDATE as u64 + 1)
            .read_to_end(&mut bytes)?;
        let update = parse(&bytes)?;
        ensure!(
            update.primary.is_empty() && update.witness.is_empty(),
            "broker registry cache shape"
        );
        let mut verifier = self.verifier(&update.checkpoint, now)?;
        let default = self.current(&mut verifier, &update, now)?;
        let slots = self.catalog_current(&mut verifier, &update, now)?;
        let authority = if self.pin.rules == 8 {
            let model = model.context("broker catalog model missing")?;
            dainet_store::manifest::validate_hash(model)?;
            let root = hex::decode(&model[7..])?;
            let mut candidates = slots
                .into_iter()
                .filter(|s| s.policy_enabled() && s.assignment().model == root);
            let selected = candidates
                .next()
                .context("broker current model unavailable")?;
            ensure!(
                candidates.all(
                    |s| s.assignment().registry_policy == selected.assignment().registry_policy
                ),
                "broker model registry ambiguity"
            );
            selected
        } else {
            default
        };
        ensure!(
            authority.policy_enabled() && authority.registry().is_some(),
            "broker registry retired or unavailable"
        );
        Ok(authority)
    }
    fn persist(&self, bytes: &[u8]) -> Result<()> {
        let temporary = self.directory.join(format!(
            ".current-{}",
            hex::encode(rand::random::<[u8; 16]>())
        ));
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&temporary)?;
        let result = (|| -> Result<()> {
            file.write_all(bytes)?;
            file.sync_all()?;
            fs::rename(&temporary, self.directory.join("current.pb"))?;
            fs::File::open(&self.directory)?.sync_all()?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }
}
fn private_directory(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_dir()
            && meta.uid() == rustix::process::getuid().as_raw()
            && meta.mode() & 0o777 == 0o700,
        "broker trust directory permissions"
    );
    Ok(())
}
fn create_private_directory(path: &Path, parent: &Path, maximum: Option<usize>) -> Result<()> {
    if !path.exists() {
        if let Some(maximum) = maximum {
            ensure!(
                fs::read_dir(parent)?.count() < maximum,
                "runtime namespace capacity"
            );
        }
        fs::create_dir(path)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
        fs::File::open(parent)?.sync_all()?;
    }
    private_directory(path)
}
pub fn parse(bytes: &[u8]) -> Result<RegistryUpdate> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= MAX_REGISTRY_UPDATE,
        "broker registry frame size"
    );
    let value = RegistryUpdate::decode(bytes)?;
    ensure!(
        value.encode_to_vec() == bytes,
        "noncanonical broker registry frame"
    );
    ensure!(value.retirements.len() <= 8, "retirement proof count");
    ensure!(
        value.catalog_slots.len() <= 64
            && value.catalog.len() <= dainet_public_application::reference::proof::MAX_PROOF,
        "broker catalog bounds"
    );
    for slot in &value.catalog_slots {
        ensure!(
            [&slot.assignment, &slot.policy, &slot.registry]
                .iter()
                .all(|p| p.len() <= dainet_public_application::reference::proof::MAX_PROOF),
            "broker slot proof bounds"
        );
    }
    let mut intents = std::collections::BTreeSet::new();
    for item in &value.retirements {
        ensure!(
            item.intent.len() == 32
                && intents.insert(&item.intent)
                && !item.reservation.is_empty()
                && item.reservation.len() <= 131072,
            "retirement proof shape"
        );
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (RegistryPin, RegistryUpdate, Time) {
        // Captured from the controlled four-validator engine; no Internet or
        // independent-operator claim. Tests use its actual signed headers.
        let fixture:serde_json::Value=serde_json::from_str(include_str!("../../../docs/public/evidence/completion-20261030-runtime-registry-active-bundles.json")).unwrap();
        let bundles = fixture["bundles"].as_array().unwrap();
        let initial = serde_json::to_vec(&bundles[0]["checkpoint_light_block"]).unwrap();
        let checkpoint = decode_light_block_json(&initial).unwrap();
        let encode = |index: usize| {
            bundles[index]["light_blocks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| serde_json::to_vec(b).unwrap())
                .collect::<Vec<_>>()
        };
        let primary = encode(0);
        let witness = encode(1);
        let now = (decode_light_block_json(primary.last().unwrap())
            .unwrap()
            .signed_header
            .header
            .time
            + Duration::from_secs(1))
        .unwrap();
        let pin = RegistryPin {
            rules: 5,
            fingerprint: "42".repeat(32),
            checkpoint: Checkpoint {
                chain_id: checkpoint.signed_header.header.chain_id.clone(),
                height: checkpoint.height().value(),
                block_hash: checkpoint.signed_header.header.hash(),
            },
            genesis: hex::decode(fixture["application_genesis"].as_str().unwrap())
                .unwrap()
                .try_into()
                .unwrap(),
            policy: [2; 32],
            network: "registry-engine-test".into(),
            trust_seconds: 3600,
            maximum_age: 30,
        };
        let proof = |name: &str| hex::decode(bundles[0][name].as_str().unwrap()).unwrap();
        let update = RegistryUpdate {
            profile_fingerprint: pin.fingerprint.clone(),
            checkpoint: initial,
            primary,
            witness,
            assignment: proof("assignment_proof"),
            policy: proof("policy_proof"),
            registry: proof("registry_proof"),
            retirements: Vec::new(),
            ..Default::default()
        };
        (pin, update, now)
    }
    #[test]
    fn funded_request_binds_actual_prompt_tokens_and_fixed_cpu_scope() {
        use dainet_protocol::runtime::{FundedExecution, Request};
        let (pin, update, now) = fixture();
        let directory = std::env::temp_dir().join(format!(
            "dainet-funded-binding-{}",
            hex::encode(rand::random::<[u8; 16]>())
        ));
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let evidence = FundedExecution {
            profile_fingerprint: pin.fingerprint.clone(),
            checkpoint: update.checkpoint,
            payer: dainet_identity::Identity::generate().public_key().to_vec(),
            intent: vec![7; 32],
            executor: dainet_identity::Identity::generate().public_key().to_vec(),
            work_id: vec![8; 32],
            start_nonce: vec![9; 32],
            role: 1,
            runtime: dainet_reference_execution::runtime_root().to_vec(),
            suite: dainet_reference_execution::suite_root().to_vec(),
            model_certificate: vec![1],
            ..Default::default()
        };
        let request = Request {
            version: 1,
            purpose: 4,
            job_id: "24".repeat(16),
            model_root: format!("blake3:{}", "03".repeat(32)),
            prompt: "actual funded prompt".into(),
            max_tokens: 8,
            mode: "local".into(),
            device: "cpu".into(),
            certificate: evidence.encode_to_vec(),
            ..Default::default()
        };
        let trust = RegistryTrust::new(&directory, pin).unwrap();
        let parsed = trust.funded_request(&request).unwrap();
        // No proof-free observation or admission is possible, even though the
        // request binding itself is syntactically valid.
        assert!(trust.funded_authority(&parsed, now).is_err());
        assert!(trust.admit_funded(&parsed, now).is_err());
        let mut changed = request.clone();
        changed.prompt.push('!');
        assert_ne!(
            trust.funded_request(&changed).unwrap().scope.job,
            parsed.scope.job
        );
        changed = request.clone();
        changed.max_tokens += 1;
        assert_ne!(
            trust.funded_request(&changed).unwrap().scope.job,
            parsed.scope.job
        );
        changed = request.clone();
        changed.model_root = format!("blake3:{}", "04".repeat(32));
        assert_ne!(
            trust.funded_request(&changed).unwrap().scope.job,
            parsed.scope.job
        );
        changed = request.clone();
        changed.job_id = "25".repeat(16);
        let renamed = trust.funded_request(&changed).unwrap();
        assert_eq!(renamed.scope.work_id, parsed.scope.work_id);
        assert_eq!(renamed.query.intent, parsed.query.intent);
        assert_eq!(renamed.scope.job, parsed.scope.job);
        for field in 0..10 {
            changed = request.clone();
            match field {
                0 => changed.assistant_prefix = "prefix".into(),
                1 => changed.stage_input = vec![1],
                2 => changed.providers = vec!["peer".into()],
                3 => changed.max_budget = 1,
                4 => changed.budget_parent = "parent".into(),
                5 => changed.mode = "community".into(),
                6 => changed.device = "cuda:0".into(),
                7 => changed.purpose = 0,
                8 => changed.certificate.push(0),
                _ => changed.prompt = "x".repeat(4097),
            }
            assert!(trust.funded_request(&changed).is_err());
        }
        for field in 0..4 {
            let mut bad = evidence.clone();
            match field {
                0 => bad.runtime[0] ^= 1,
                1 => bad.suite[0] ^= 1,
                2 => bad.executor.pop().map(|_| ()).unwrap(),
                _ => bad.profile_fingerprint = "43".repeat(32),
            }
            changed = request.clone();
            changed.certificate = bad.encode_to_vec();
            assert!(trust.funded_request(&changed).is_err());
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn broker_owns_trust_rejects_bad_authority_and_recovers_without_reset() {
        let (pin, update, now) = fixture();
        let directory = std::env::temp_dir().join(format!(
            "dainet-broker-registry-{}",
            hex::encode(rand::random::<[u8; 16]>())
        ));
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let trust = RegistryTrust::new(&directory, pin).unwrap();
        assert!(trust.authority(now).is_err());
        let initial_height = trust.height(&update.checkpoint, now).unwrap();
        let mut changed = update.clone();
        changed.profile_fingerprint = "43".repeat(32);
        assert!(trust.update(&changed.encode_to_vec(), now).is_err());
        assert_eq!(
            trust.height(&update.checkpoint, now).unwrap(),
            initial_height
        );
        changed = update.clone();
        changed.registry[0] ^= 1;
        assert!(trust.update(&changed.encode_to_vec(), now).is_err());
        assert_eq!(
            trust.height(&update.checkpoint, now).unwrap(),
            initial_height + 1
        );
        assert!(trust.authority(now).is_err());
        // An actual cache-install failure cannot roll back the verified head.
        fs::create_dir(trust.directory.join("current.pb")).unwrap();
        assert!(trust.update(&update.encode_to_vec(), now).is_err());
        assert!(trust.authority(now).is_err());
        fs::remove_dir(trust.directory.join("current.pb")).unwrap();
        assert_eq!(
            trust.update(&update.encode_to_vec(), now).unwrap(),
            initial_height + 1
        );
        let authority = trust.authority(now).unwrap();
        assert!(authority.policy_enabled());
        assert_eq!(authority.assignment().epoch, 2);
        assert_eq!(authority.registry().unwrap().quorum, 2);
        assert!(
            !authority
                .registry()
                .unwrap()
                .policy()
                .unwrap()
                .allow_validation
        );
        let (pin, _, _) = fixture();
        drop(trust);
        let trust = RegistryTrust::new(&directory, pin).unwrap();
        assert_eq!(
            trust.height(&update.checkpoint, now).unwrap(),
            initial_height + 1
        );
        assert!(trust.authority(now).is_ok());
        let mut cached = parse(&fs::read(trust.directory.join("current.pb")).unwrap()).unwrap();
        cached.registry[0] ^= 1;
        fs::write(trust.directory.join("current.pb"), cached.encode_to_vec()).unwrap();
        assert!(trust.authority(now).is_err());
        trust.update(&update.encode_to_vec(), now).unwrap();
        let mut mismatched = update.clone();
        mismatched.witness[0] = update.checkpoint.clone();
        assert!(trust.update(&mismatched.encode_to_vec(), now).is_err());
        assert!(trust.authority(now).is_ok());
        assert!(trust
            .authority((now + Duration::from_secs(31)).unwrap())
            .is_err());
        drop(trust);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn broker_valid_witness_conflict_is_durable_and_cannot_be_reset_by_courier() {
        use dainet_finality_verifier::ConsensusLightBlock;
        use tendermint_testgen::{Generator, Header, LightBlock, Validator};
        let (mut pin, mut update, _) = fixture();
        let validators: Vec<_> = ["a", "b", "c", "d"]
            .iter()
            .map(|name| Validator::new(name).voting_power(1))
            .collect();
        let time = Time::from_unix_timestamp(100, 0).unwrap();
        let first = Header::new(&validators)
            .chain_id(pin.checkpoint.chain_id.as_str())
            .height(10)
            .time(time)
            .app_hash(vec![1; 32].try_into().unwrap());
        let encode = |header| {
            let block = LightBlock::new_default_with_header(header)
                .generate()
                .unwrap();
            let block = ConsensusLightBlock::new(
                block.signed_header,
                block.validators,
                block.next_validators,
                block.provider,
            );
            serde_json::to_vec(&block).unwrap()
        };
        update.checkpoint = encode(first.clone());
        let initial = decode_light_block_json(&update.checkpoint).unwrap();
        pin.checkpoint = Checkpoint {
            chain_id: initial.signed_header.header.chain_id.clone(),
            height: 10,
            block_hash: initial.signed_header.header.hash(),
        };
        let later = (time + Duration::from_secs(1)).unwrap();
        update.primary = vec![encode(
            first
                .clone()
                .next()
                .time(later)
                .app_hash(vec![2; 32].try_into().unwrap()),
        )];
        update.witness = vec![encode(
            first
                .next()
                .time(later)
                .app_hash(vec![3; 32].try_into().unwrap()),
        )];
        let directory = std::env::temp_dir().join(format!(
            "dainet-broker-conflict-{}",
            hex::encode(rand::random::<[u8; 16]>())
        ));
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let trust = RegistryTrust::new(&directory, pin).unwrap();
        assert!(trust.update(&update.encode_to_vec(), later).is_err());
        let db = rusqlite::Connection::open(trust.directory.join("finality.sqlite3")).unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM conflict", [], |r| r.get::<_, u64>(0))
                .unwrap(),
            1
        );
        drop(db);
        update.witness = update.primary.clone();
        assert!(trust.update(&update.encode_to_vec(), later).is_err());
        assert!(trust.height(&update.checkpoint, later).is_err());
        assert!(trust.authority(later).is_err());
        drop(trust);
        fs::remove_dir_all(directory).unwrap();
    }
}
