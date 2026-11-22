//! Original funded pipeline authority; every call uses fresh verified proofs.
use super::*;
use crate::runtime_client::Engine;
use dainet_finality_verifier::reference_runtime::FundedRuntimeScope;
use dainet_protocol::pipeline::{Evidence, Work};
use dainet_settlement::reference_funding::scoped_work_id;
use transfer::ContextProofs;

pub(crate) struct Prepared {
    _lock: tokio::sync::MutexGuard<'static, ()>,
    context: ContextProofs,
    verifier: DurableVerifier,
    work: Work,
    can_execute: bool,
}
impl Prepared {
    pub(crate) async fn wait(engine: &Engine, intent: &[u8], work: &Work) -> Result<Self> {
        Self::wait_mode(engine, intent, work, true).await
    }
    pub(crate) async fn completion(engine: &Engine, intent: &[u8], work: &Work) -> Result<Self> {
        Self::wait_mode(engine, intent, work, false).await
    }
    async fn wait_mode(
        engine: &Engine,
        intent: &[u8],
        work: &Work,
        can_execute: bool,
    ) -> Result<Self> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            match tokio::time::timeout_at(deadline, Self::new(engine, intent, work, can_execute))
                .await
            {
                Ok(Ok(value)) => return Ok(value),
                Ok(Err(_)) if tokio::time::Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(500)).await
                }
                Ok(Err(error)) => return Err(error),
                Err(_) => bail!("pipeline proof preparation timeout"),
            }
        }
    }
    async fn new(engine: &Engine, intent: &[u8], work: &Work, can_execute: bool) -> Result<Self> {
        if can_execute {
            crate::public_pipeline::owner_policy(engine)?;
            crate::public_transfer::resource_limits(engine, 0).await?;
        }
        let job = work.validate()?;
        let lock = SYNCHRONIZE_LOCK.lock().await;
        let (context, mut verifier) =
            ContextProofs::prepare_recent(engine, &job.validate()?.payer, intent).await?;
        ensure!(context.rules == 8, "pipeline funding rules");
        let snapshot = verifier.reference_snapshot_for_rules(
            8,
            &context.query,
            context.reference(),
            now()?.0,
        )?;
        job.validate_funding(snapshot.assignment(), snapshot.reservation())?;
        let registry = dainet_public_application::reference::proof::verify_registry_for_rules(
            &context.registry,
            &context.query.application_genesis,
            snapshot.finalized().state_height,
            &snapshot.finalized().root,
            &snapshot.assignment().registry_policy,
            8,
        )?;
        let manifest = engine
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock"))?
            .manifest(&format!("blake3:{}", hex::encode(&job.validate()?.model)))?;
        let model = dainet_store::manifest::verify(&manifest)?;
        crate::runtime_registry::FundedRequest::validate_pipeline_model(job, &model)?;
        crate::funded_registry::recover(engine, &model, &registry).await?;
        Ok(Self {
            _lock: lock,
            context,
            verifier,
            work: work.clone(),
            can_execute,
        })
    }
    pub(crate) fn start(&mut self, engine: &Engine) -> Result<Vec<u8>> {
        ensure!(self.can_execute, "pipeline completion cannot start work");
        crate::public_pipeline::owner_policy(engine)?;
        Ok(self
            .verifier
            .sign_governed_pipeline_start(
                self.work.validate()?,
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
    pub(crate) fn admit(&mut self, engine: &Engine, role: u32, nonce: [u8; 32]) -> Result<()> {
        ensure!(self.can_execute, "pipeline completion cannot admit work");
        crate::public_pipeline::owner_policy(engine)?;
        let job = self.work.validate()?;
        let local = engine.identity.public_key();
        let scope = FundedRuntimeScope {
            executor: local,
            role,
            work_id: scoped_work_id(&self.context.query.intent, role, &local)?
                .as_slice()
                .try_into()?,
            start_nonce: nonce,
            job: job.commitment()?,
            model: job.validate()?.model.as_slice().try_into()?,
            runtime: dainet_settlement::pipeline_work::pipeline_runtime(&job.validate()?.adapter)?,
            suite: dainet_settlement::pipeline_work::pipeline_suite(),
        };
        self.verifier.admit_funded_runtime_for_rules(
            8,
            &self.context.query,
            &engine
                .config
                .network_profile
                .as_ref()
                .context("pipeline profile")?
                .network_id,
            &scope,
            self.context.funded(),
            now()?.0,
        )
    }
    pub(crate) fn result(&mut self, engine: &Engine, evidence: &Evidence) -> Result<Vec<u8>> {
        ensure!(
            evidence.job.as_ref() == self.work.job.as_ref(),
            "pipeline completion differs from admitted work"
        );
        Ok(self
            .verifier
            .sign_governed_pipeline_result(
                self.work.validate()?,
                evidence.commitment()?,
                evidence.start_nonce.as_slice().try_into()?,
                &engine.identity,
                &self.context.query,
                GovernedResultProofs {
                    reference: self.context.reference(),
                    provider_account: &self.context.local_account,
                },
                now()?.0,
            )?
            .bytes()
            .to_vec())
    }
}
