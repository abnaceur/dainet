//! Typed content-service authorization against the preserved daemon light client.
use super::*;
use crate::runtime_client::Engine;
use dainet_finality_verifier::{
    journal::{TransferAdmissionEvidence, TransferDecisionRequest},
    reference_runtime::{FundedRuntimeProofs, FundedRuntimeScope},
};
use dainet_settlement::{
    reference_funding::{scoped_work_id, DecisionCertificate},
    service_work::{transfer_runtime, transfer_suite, TransferEvidence},
};

pub(crate) async fn decision(
    engine: &Engine,
    intent: [u8; 32],
    evidence: &TransferEvidence,
    role: u32,
    start_nonce: [u8; 32],
) -> Result<DecisionCertificate> {
    ensure!(
        engine.config.sharing && engine.config.resources.enabled && !*engine.paused.borrow(),
        "transfer verification disabled or paused"
    );
    crate::public_transfer::resource_limits(engine, 0).await?;
    evidence.validate()?;
    let job = evidence.job.as_ref().context("transfer evidence job")?;
    let config = &engine.config;
    let profile = config
        .network_profile
        .as_ref()
        .context("transfer profile")?;
    let rules = profile.reference_rules()?;
    ensure!(matches!(rules, 7 | 8), "transfer funding rules");
    let local = engine.identity.public_key();
    let _finality_lock = SYNCHRONIZE_LOCK.lock().await;
    let bundles =
        synchronize_admitting_locked(config, engine.network.as_ref(), local, None).await?;
    let view = bundles[0]
        .views
        .iter()
        .find(|v| v.payer == hex::encode(&job.payer) && v.intent == hex::encode(intent))
        .context("transfer finalized view unavailable")?;
    ensure!(
        rules == 8 || view.policy == profile.work_policy,
        "transfer view policy"
    );
    let query = ReferenceQuery {
        application_genesis: hex32(&profile.genesis_hash, "application genesis")?,
        payer: job.payer.as_slice().try_into()?,
        intent,
        policy: hex32(&view.policy, "work policy")?,
        maximum_header_age_seconds: profile.maximum_header_age_seconds,
    };
    let proofs = reference_proofs(view)?;
    let registry_proof = hex::decode(&view.registry_proof)?;
    let reference = || ReferenceProofs {
        account: &proofs.account,
        reservation: &proofs.reservation,
        assignment: &proofs.assignment,
        policy: &proofs.policy,
    };
    let funded = || FundedRuntimeProofs {
        reference: reference(),
        registry: &registry_proof,
    };
    let (at, _) = now()?;
    let mut verifier = open_verifier(
        config,
        &config.data_dir.join("public-finality.sqlite3"),
        &checkpoint(profile)?,
        &serde_json::to_vec(&bundles[0].checkpoint_light_block)?,
        TrustPolicy {
            trusting_period: Duration::from_secs(profile.trust_period_seconds),
            clock_drift: Duration::from_secs(2),
        },
        at,
    )?;
    let scope = FundedRuntimeScope {
        executor: local,
        work_id: scoped_work_id(&intent, role, &local)?
            .as_slice()
            .try_into()?,
        start_nonce,
        role,
        job: job.commitment()?,
        model: job.model.as_slice().try_into()?,
        runtime: transfer_runtime(),
        suite: transfer_suite(),
    };
    let authority = verifier.reference_funded_runtime_for_rules(
        rules,
        &query,
        &profile.network_id,
        &scope,
        funded(),
        at,
    )?;
    evidence.verify(
        authority.snapshot().assignment(),
        authority.snapshot().reservation(),
    )?;
    let manifest = engine
        .store
        .lock()
        .map_err(|_| anyhow::anyhow!("store lock"))?
        .manifest(&format!("blake3:{}", hex::encode(&job.model)))?;
    let model = dainet_store::manifest::verify(&manifest)?;
    dainet_store::funded_transfer::validate_manifest(job, &model)?;
    let certificate = crate::funded_registry::recover(engine, &model, authority.registry()).await?;
    // Recovery is only a courier. Recheck wall/monotonic freshness and owner
    // pause before admission; an expired proof must be synchronized again.
    ensure!(!*engine.paused.borrow(), "transfer verification paused");
    let mut registry = engine
        .registry
        .as_ref()
        .context("registry unavailable")?
        .lock()
        .map_err(|_| anyhow::anyhow!("registry lock"))?;
    verifier.sign_governed_transfer_decision(
        TransferDecisionRequest {
            evidence,
            role,
            start_nonce,
            signer: &engine.identity,
            query: &query,
            network: &profile.network_id,
            admission: TransferAdmissionEvidence {
                rules,
                proofs: funded(),
                manifest: &manifest,
                certificate: &certificate,
            },
        },
        &mut registry,
        now()?.0,
    )
}

pub(super) struct ContextProofs {
    pub(super) rules: u32,
    pub(super) query: ReferenceQuery,
    reference: DecodedReferenceProofs,
    pub(super) registry: Vec<u8>,
    pub(super) local_account: Vec<u8>,
    initial: Vec<u8>,
}
impl ContextProofs {
    pub(super) async fn prepare_recent(
        engine: &Engine,
        payer: &[u8],
        intent: &[u8],
    ) -> Result<(Self, DurableVerifier)> {
        if let Some(bundle) = recent::get(&engine.config, engine.identity.public_key()) {
            if let Ok(context) = Self::from_bundle(&engine.config, payer, intent, &bundle) {
                if let Ok(mut verifier) = context.open(&engine.config) {
                    // Transport reuse never bypasses current durable-head, clock
                    // or conflict checks. Keep this verified handle for the batch.
                    if verifier
                        .reference_snapshot_for_rules(
                            context.rules,
                            &context.query,
                            context.reference(),
                            now()?.0,
                        )
                        .is_ok()
                    {
                        return Ok((context, verifier));
                    }
                }
            }
        }
        let context = Self::prepare(engine, payer, intent).await?;
        let verifier = context.open(&engine.config)?;
        Ok((context, verifier))
    }
    pub(super) async fn prepare(engine: &Engine, payer: &[u8], intent: &[u8]) -> Result<Self> {
        let profile = engine
            .config
            .network_profile
            .as_ref()
            .context("service profile")?;
        let rules = profile.reference_rules()?;
        ensure!(matches!(rules, 7 | 8), "service rules");
        let bundles = synchronize_admitting_locked(
            &engine.config,
            engine.network.as_ref(),
            engine.identity.public_key(),
            None,
        )
        .await?;
        Self::from_bundle(&engine.config, payer, intent, &bundles[0])
    }
    fn from_bundle(config: &Config, payer: &[u8], intent: &[u8], bundle: &Bundle) -> Result<Self> {
        let profile = config.network_profile.as_ref().context("service profile")?;
        let rules = profile.reference_rules()?;
        let view = bundle
            .views
            .iter()
            .find(|v| v.payer == hex::encode(payer) && v.intent == hex::encode(intent))
            .context("service finalized view unavailable")?;
        ensure!(
            rules == 8 || view.policy == profile.work_policy,
            "service view policy"
        );
        Ok(Self {
            rules,
            query: ReferenceQuery {
                application_genesis: hex32(&profile.genesis_hash, "genesis")?,
                payer: payer.try_into()?,
                intent: intent.try_into()?,
                policy: hex32(&view.policy, "policy")?,
                maximum_header_age_seconds: profile.maximum_header_age_seconds,
            },
            reference: reference_proofs(view)?,
            registry: hex::decode(&view.registry_proof)?,
            local_account: hex::decode(&bundle.account_proof)?,
            initial: serde_json::to_vec(&bundle.checkpoint_light_block)?,
        })
    }
    pub(super) fn reference(&self) -> ReferenceProofs<'_> {
        ReferenceProofs {
            account: &self.reference.account,
            reservation: &self.reference.reservation,
            assignment: &self.reference.assignment,
            policy: &self.reference.policy,
        }
    }
    pub(super) fn funded(&self) -> FundedRuntimeProofs<'_> {
        FundedRuntimeProofs {
            reference: self.reference(),
            registry: &self.registry,
        }
    }
    pub(super) fn open(&self, config: &Config) -> Result<DurableVerifier> {
        let profile = config.network_profile.as_ref().context("service profile")?;
        open_verifier(
            config,
            &config.data_dir.join("public-finality.sqlite3"),
            &checkpoint(profile)?,
            &self.initial,
            TrustPolicy {
                trusting_period: Duration::from_secs(profile.trust_period_seconds),
                clock_drift: Duration::from_secs(2),
            },
            now()?.0,
        )
    }
}

pub(crate) async fn start(
    engine: &Engine,
    intent: &[u8],
    job: &dainet_settlement::service_work::TransferJob,
) -> Result<Vec<u8>> {
    let _finality_lock = SYNCHRONIZE_LOCK.lock().await;
    let context = ContextProofs::prepare(engine, &job.payer, intent).await?;
    let bytes = context
        .open(&engine.config)?
        .sign_governed_transfer_start_for_rules(
            context.rules,
            job,
            &engine.identity,
            &context.query,
            GovernedRoleStartProofs {
                reference: context.reference(),
                role_account: &context.local_account,
            },
            now()?.0,
        )?
        .bytes()
        .to_vec();
    drop(_finality_lock);
    // A timed-out reply cannot prove that consensus rejected this start. Keep
    // the exact durable bytes and observe inclusion before deciding execution.
    let _ = submit_transaction(&engine.config, engine.network.as_ref(), intent, &bytes).await;
    Ok(bytes)
}

pub(crate) async fn retry_start(engine: &Engine, intent: &[u8], transaction: &[u8]) -> Result<()> {
    submit_transaction(&engine.config, engine.network.as_ref(), intent, transaction).await?;
    Ok(())
}

pub(crate) async fn admit(
    engine: &Engine,
    intent: &[u8],
    job: &dainet_settlement::service_work::TransferJob,
    nonce: [u8; 32],
) -> Result<dainet_finality_verifier::journal::AdmittedTransfer> {
    let _finality_lock = SYNCHRONIZE_LOCK.lock().await;
    let context = ContextProofs::prepare(engine, &job.payer, intent).await?;
    let mut verifier = context.open(&engine.config)?;
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("transfer profile")?;
    let scope = FundedRuntimeScope {
        executor: engine.identity.public_key(),
        work_id: scoped_work_id(intent, 1, &job.provider)?
            .as_slice()
            .try_into()?,
        start_nonce: nonce,
        role: 1,
        job: job.commitment()?,
        model: job.model.as_slice().try_into()?,
        runtime: transfer_runtime(),
        suite: transfer_suite(),
    };
    let authority = verifier.reference_funded_runtime_for_rules(
        context.rules,
        &context.query,
        &profile.network_id,
        &scope,
        context.funded(),
        now()?.0,
    )?;
    job.validate_funding(
        authority.snapshot().assignment(),
        authority.snapshot().reservation(),
    )?;
    let manifest = engine
        .store
        .lock()
        .map_err(|_| anyhow::anyhow!("store lock"))?
        .manifest(&format!("blake3:{}", hex::encode(&job.model)))?;
    let model = dainet_store::manifest::verify(&manifest)?;
    dainet_store::funded_transfer::validate_manifest(job, &model)?;
    let certificate = crate::funded_registry::recover(engine, &model, authority.registry()).await?;
    crate::public_transfer::provider_policy(engine)?;
    let mut registry = engine
        .registry
        .as_ref()
        .context("registry unavailable")?
        .lock()
        .map_err(|_| anyhow::anyhow!("registry lock"))?;
    verifier.admit_governed_transfer(
        job.clone(),
        nonce,
        &context.query,
        &profile.network_id,
        TransferAdmissionEvidence {
            rules: context.rules,
            proofs: context.funded(),
            manifest: &manifest,
            certificate: &certificate,
        },
        &mut registry,
        now()?.0,
    )
}

pub(crate) async fn renew(
    engine: &Engine,
    intent: &[u8],
    job: &dainet_settlement::service_work::TransferJob,
    nonce: [u8; 32],
) -> Result<()> {
    let _finality_lock = SYNCHRONIZE_LOCK.lock().await;
    let context = ContextProofs::prepare(engine, &job.payer, intent).await?;
    let mut verifier = context.open(&engine.config)?;
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("transfer profile")?;
    let scope = FundedRuntimeScope {
        executor: engine.identity.public_key(),
        work_id: scoped_work_id(intent, 1, &job.provider)?
            .as_slice()
            .try_into()?,
        start_nonce: nonce,
        role: 1,
        job: job.commitment()?,
        model: job.model.as_slice().try_into()?,
        runtime: transfer_runtime(),
        suite: transfer_suite(),
    };
    let authority = verifier.reference_funded_runtime_for_rules(
        context.rules,
        &context.query,
        &profile.network_id,
        &scope,
        context.funded(),
        now()?.0,
    )?;
    job.validate_funding(
        authority.snapshot().assignment(),
        authority.snapshot().reservation(),
    )?;
    let manifest = engine
        .store
        .lock()
        .map_err(|_| anyhow::anyhow!("store lock"))?
        .manifest(&format!("blake3:{}", hex::encode(&job.model)))?;
    let model = dainet_store::manifest::verify(&manifest)?;
    dainet_store::funded_transfer::validate_manifest(job, &model)?;
    let certificate = crate::funded_registry::recover(engine, &model, authority.registry()).await?;
    crate::public_transfer::provider_policy(engine)?;
    let mut sessions = engine
        .transfers
        .lock()
        .map_err(|_| anyhow::anyhow!("transfer lock"))?;
    let session = sessions
        .get_mut(intent)
        .context("transfer permission lost")?;
    ensure!(
        session.grant.job() == job && session.grant.start_nonce() == &nonce,
        "transfer continuation session changed"
    );
    let mut registry = engine
        .registry
        .as_ref()
        .context("registry unavailable")?
        .lock()
        .map_err(|_| anyhow::anyhow!("registry lock"))?;
    verifier.renew_governed_transfer(
        &mut session.grant,
        &context.query,
        &profile.network_id,
        TransferAdmissionEvidence {
            rules: context.rules,
            proofs: context.funded(),
            manifest: &manifest,
            certificate: &certificate,
        },
        &mut registry,
        now()?.0,
    )
}

/// Existing durable admission is required; this drain path never executes bytes.
pub(crate) async fn complete(
    engine: &Engine,
    intent: &[u8],
    job: &dainet_settlement::service_work::TransferJob,
    receipt: &[u8],
) -> Result<dainet_api::consensus::CommitReceipt> {
    let _finality_lock = SYNCHRONIZE_LOCK.lock().await;
    let context = ContextProofs::prepare(engine, &job.payer, intent).await?;
    let transaction = context
        .open(&engine.config)?
        .sign_governed_transfer_result_for_rules(
            context.rules,
            job,
            receipt,
            &engine.identity,
            &context.query,
            GovernedResultProofs {
                reference: context.reference(),
                provider_account: &context.local_account,
            },
            now()?.0,
        )?
        .bytes()
        .to_vec();
    engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .save_transfer_receipt(intent, &job.encode_to_vec(), receipt)?;
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("transfer profile")?;
    let artifact = Artifact {
        version: 1,
        kind: 2,
        network_id: profile.network_id.clone(),
        profile_fingerprint: engine
            .config
            .trusted_profile_fingerprint
            .clone()
            .context("profile pin")?,
        intent: intent.to_vec(),
        payer: job.payer.clone(),
        payload: TransferEvidence {
            version: 3,
            job: Some(job.clone()),
            receipt: receipt.to_vec(),
        }
        .encode_to_vec(),
    };
    drop(_finality_lock);
    crate::settlement_worker::complete_provider(
        engine,
        &ProviderCompletion {
            result_transaction: transaction,
            evidence_artifact: artifact.encode_to_vec(),
        }
        .encode_to_vec(),
    )
    .await
}
