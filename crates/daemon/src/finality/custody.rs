//! Typed custody calls against the preserved original daemon finality journal.
//! Prepare network evidence before locking a live provider/reviewer session.
use super::*;
use crate::runtime_client::Engine;
use dainet_finality_verifier::journal::{
    AdmittedCustodyProvider, AdmittedCustodyReview, CustodyAdjudicationRequest,
    CustodyAdmissionEvidence,
};
use dainet_settlement::{
    custody_work::{
        CustodyJob, CustodyOffer, OfferEvidence, ReviewEvidence, SignedAnswer, SignedChallenge,
    },
    reference_funding::DecisionCertificate,
};
use transfer::ContextProofs;

pub(crate) struct Prepared {
    _lock: tokio::sync::MutexGuard<'static, ()>,
    context: ContextProofs,
    verifier: std::cell::RefCell<DurableVerifier>,
    manifest: Vec<u8>,
    certificate: Vec<u8>,
}
impl Prepared {
    // Retry proof transport only before one-use admission. No execution grant
    // exists yet; cancellation drops the refresh lock and cannot resurrect work.
    pub(crate) async fn wait(engine: &Engine, intent: &[u8], job: &CustodyJob) -> Result<Self> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            match tokio::time::timeout_at(deadline, Self::new(engine, intent, job)).await {
                Ok(Ok(prepared)) => return Ok(prepared),
                Ok(Err(_)) if tokio::time::Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                Ok(Err(error)) => return Err(error),
                Err(_) => anyhow::bail!("custody proof preparation deadline"),
            }
        }
    }
    pub(crate) async fn new(engine: &Engine, intent: &[u8], job: &CustodyJob) -> Result<Self> {
        crate::public_transfer::resource_limits(engine, 0).await?;
        let lock = SYNCHRONIZE_LOCK.lock().await;
        let (context, mut verifier) =
            ContextProofs::prepare_recent(engine, &job.payer, intent).await?;
        let snapshot = verifier.reference_snapshot_for_rules(
            context.rules,
            &context.query,
            context.reference(),
            now()?.0,
        )?;
        job.validate_funding(snapshot.assignment(), snapshot.reservation())?;
        let original = dainet_public_application::reference::proof::verify_registry_for_rules(
            &context.registry,
            &context.query.application_genesis,
            snapshot.finalized().state_height,
            &snapshot.finalized().root,
            &snapshot.assignment().registry_policy,
            context.rules,
        )?;
        let manifest = engine
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?
            .manifest(&format!("blake3:{}", hex::encode(&job.model)))?;
        let model = dainet_store::manifest::verify(&manifest)?;
        dainet_store::funded_transfer::validate_manifest(&job.content(), &model)?;
        let certificate = crate::funded_registry::recover(engine, &model, &original).await?;
        Ok(Self {
            _lock: lock,
            context,
            verifier: std::cell::RefCell::new(verifier),
            manifest,
            certificate,
        })
    }
    fn evidence(&self) -> CustodyAdmissionEvidence<'_> {
        CustodyAdmissionEvidence {
            rules: self.context.rules,
            proofs: self.context.funded(),
            manifest: &self.manifest,
            certificate: &self.certificate,
        }
    }
    fn network<'a>(&self, engine: &'a Engine) -> Result<&'a str> {
        Ok(&engine
            .config
            .network_profile
            .as_ref()
            .context("custody profile")?
            .network_id)
    }
    pub(crate) fn start(&self, engine: &Engine, job: &CustodyJob) -> Result<Vec<u8>> {
        crate::public_custody::owner_policy(engine, job, true)?;
        Ok(self
            .verifier
            .borrow_mut()
            .sign_governed_custody_start_for_rules(
                self.context.rules,
                job,
                &engine.identity,
                &self.context.query,
                GovernedRoleStartProofs {
                    reference: self.context.reference(),
                    role_account: &self.context.local_account,
                },
                now()?.0,
            )?
            .bytes()
            .to_vec())
    }
    pub(crate) fn admit_provider(
        &self,
        engine: &Engine,
        job: &CustodyJob,
        nonce: [u8; 32],
    ) -> Result<AdmittedCustodyProvider> {
        ensure!(
            job.provider == engine.identity.public_key(),
            "custody provider identity"
        );
        crate::public_custody::owner_policy(engine, job, true)?;
        let mut registry = engine
            .registry
            .as_ref()
            .context("custody registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?;
        self.verifier.borrow_mut().admit_governed_custody_provider(
            job.clone(),
            nonce,
            &self.context.query,
            self.network(engine)?,
            self.evidence(),
            &mut registry,
            now()?.0,
        )
    }
    pub(crate) fn renew_provider(
        &self,
        engine: &Engine,
        grant: &mut AdmittedCustodyProvider,
    ) -> Result<()> {
        crate::public_custody::owner_policy(engine, grant.job(), true)?;
        let mut registry = engine
            .registry
            .as_ref()
            .context("custody registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?;
        self.verifier.borrow_mut().renew_governed_custody_provider(
            grant,
            &self.context.query,
            self.network(engine)?,
            self.evidence(),
            &mut registry,
            now()?.0,
        )
    }
    pub(crate) fn offer(
        &self,
        engine: &Engine,
        grant: &AdmittedCustodyProvider,
    ) -> Result<ProviderCompletion> {
        let job = grant.job();
        crate::public_custody::owner_policy(engine, job, true)?;
        let mut verifier = self.verifier.borrow_mut();
        let snapshot = verifier.reference_snapshot_for_rules(
            self.context.rules,
            &self.context.query,
            self.context.reference(),
            now()?.0,
        )?;
        let offer =
            CustodyOffer::for_started_job(job, snapshot.assignment(), snapshot.reservation())?;
        let registry = engine
            .registry
            .as_ref()
            .context("custody registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?;
        let transaction = verifier
            .sign_governed_custody_offer(
                grant,
                &engine.identity,
                &self.context.query,
                GovernedResultProofs {
                    reference: self.context.reference(),
                    provider_account: &self.context.local_account,
                },
                &registry,
                now()?.0,
            )?
            .bytes()
            .to_vec();
        let artifact = Artifact {
            version: 1,
            kind: 2,
            network_id: self.network(engine)?.into(),
            profile_fingerprint: engine
                .config
                .trusted_profile_fingerprint
                .clone()
                .context("custody profile pin")?,
            intent: self.context.query.intent.to_vec(),
            payer: job.payer.clone(),
            payload: OfferEvidence {
                version: 4,
                job: Some(job.clone()),
                offer: Some(offer),
            }
            .encode_to_vec(),
        };
        Ok(ProviderCompletion {
            result_transaction: transaction,
            evidence_artifact: artifact.encode_to_vec(),
        })
    }
    pub(crate) fn sample(
        &self,
        engine: &Engine,
        grant: &mut AdmittedCustodyProvider,
        challenge: &SignedChallenge,
    ) -> Result<SignedAnswer> {
        crate::public_custody::owner_policy(engine, grant.job(), true)?;
        let mut registry = engine
            .registry
            .as_ref()
            .context("custody registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?;
        self.verifier.borrow_mut().begin_governed_custody_sample(
            grant,
            challenge,
            &engine.identity,
            &self.context.query,
            self.network(engine)?,
            self.evidence(),
            &mut registry,
            now()?.0,
        )
    }
    pub(crate) fn admit_review(
        &self,
        engine: &Engine,
        job: &CustodyJob,
        nonce: [u8; 32],
    ) -> Result<AdmittedCustodyReview> {
        crate::public_custody::owner_policy(engine, job, false)?;
        let mut registry = engine
            .registry
            .as_ref()
            .context("custody registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?;
        self.verifier.borrow_mut().admit_governed_custody_review(
            job.clone(),
            engine.identity.public_key(),
            nonce,
            &self.context.query,
            self.network(engine)?,
            self.evidence(),
            &mut registry,
            now()?.0,
        )
    }
    pub(crate) fn renew_review(
        &self,
        engine: &Engine,
        grant: &mut AdmittedCustodyReview,
    ) -> Result<()> {
        crate::public_custody::owner_policy(engine, grant.job(), false)?;
        let mut registry = engine
            .registry
            .as_ref()
            .context("custody registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?;
        self.verifier.borrow_mut().renew_governed_custody_review(
            grant,
            &self.context.query,
            self.network(engine)?,
            self.evidence(),
            &mut registry,
            now()?.0,
        )
    }
    pub(crate) fn finish_review(
        &self,
        engine: &Engine,
        grant: AdmittedCustodyReview,
    ) -> Result<DecisionCertificate> {
        let job = grant.job().clone();
        crate::public_custody::owner_policy(engine, &job, false)?;
        let mut registry = engine
            .registry
            .as_ref()
            .context("custody registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?;
        let (observation, certificate) =
            self.verifier.borrow_mut().finish_governed_custody_review(
                grant,
                &engine.identity,
                &self.context.query,
                self.network(engine)?,
                self.evidence(),
                &mut registry,
                now()?.0,
            )?;
        drop(registry);
        let evidence = ReviewEvidence {
            version: 1,
            job: Some(job),
            observation: Some(observation),
            certificate: Some(certificate.clone()),
        };
        engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .save_custody_review(&self.context.query.intent, &evidence.encode_to_vec())?;
        Ok(certificate)
    }
    pub(crate) fn adjudicate(
        &self,
        engine: &Engine,
        job: &CustodyJob,
        nonce: [u8; 32],
        reviews: &[ReviewEvidence],
    ) -> Result<DecisionCertificate> {
        crate::public_custody::owner_policy(engine, job, false)?;
        let mut registry = engine
            .registry
            .as_ref()
            .context("custody registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?;
        self.verifier
            .borrow_mut()
            .sign_governed_custody_adjudication(
                CustodyAdjudicationRequest {
                    job,
                    reviews,
                    signer: &engine.identity,
                    start_nonce: nonce,
                    query: &self.context.query,
                    network: self.network(engine)?,
                    admission: self.evidence(),
                },
                &mut registry,
                now()?.0,
            )
    }
}
