//! Signed prices never authorize work or reserve funds. Approval is a separate,
//! authenticated local operation bound to the exact complete quote bundle.
use crate::{finality, runtime_client::Engine};
use anyhow::{ensure, Context, Result};
use dainet_finality_verifier::work::{ReferenceJob, WorkPolicy};
use dainet_protocol::public_work::{self as wire, Plan, Quote, QuoteRequest, Specification};
use dainet_store::rpc::{Request, Response};
use futures::{stream, StreamExt, TryStreamExt};
use prost::Message;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuoteInput {
    pub root: String,
    pub prompt: String,
    pub max_tokens: u32,
    pub budget: u64,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    pub plan_hex: String,
    pub intent: String,
    pub maximum_debit: u64,
    pub accept: bool,
    pub prompt: String,
}

pub fn policy(
    engine: &Engine,
    assignment: &dainet_settlement::reference_funding::Assignment,
    provider: Vec<u8>,
) -> Result<WorkPolicy> {
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("network profile")?;
    Ok(WorkPolicy {
        application_genesis: assignment.genesis.clone(),
        provider,
        policy: assignment.policy.clone(),
        suite: assignment.suite.clone(),
        model: assignment.model.clone(),
        runtime: assignment.runtime.clone(),
        maximum_header_age_seconds: profile.maximum_header_age_seconds,
        minimum_claim_lead_blocks: 2,
    })
}
/// Reserve some assignment lifetime for ordinary finalized-height skew between
/// quote peers. Every peer still checks its own exact authenticated deadline.
pub(crate) fn quote_lifetime(maximum: u64) -> u64 {
    let span = maximum.min(10_000);
    span.saturating_sub((span / 10).min(32))
}

pub(crate) fn scope(engine: &Engine, spec: &Specification) -> Result<()> {
    ensure!(
        engine.config.mode != "private",
        "public quotes unavailable in private mode"
    );
    let profile = engine
        .config
        .network_profile
        .as_ref()
        .context("network profile")?;
    ensure!(
        (if profile.reference_rules()? == 8 {
            matches!(spec.version, 2..=6)
        } else if profile.reference_rules()? >= 7 {
            matches!(spec.version, 2..=4)
        } else {
            spec.version == 1
        }) && spec.network == profile.network_id
            && Some(spec.fingerprint.as_str())
                == engine.config.trusted_profile_fingerprint.as_deref()
            && hex::encode(&spec.genesis) == profile.genesis_hash
            && hex::encode(&spec.reservation_genesis) == profile.reservation_genesis,
        "quote network or trust pin mismatch"
    );
    Ok(())
}

pub async fn receive(engine: &Engine, peer: &str, rpc: &Request) -> Result<Response> {
    ensure!(
        engine.config.mode != "private"
            && engine.config.sharing
            && engine.config.resources.enabled
            && !*engine.paused.borrow()
            && rpc.operation == wire::QUOTE_OPERATION
            && rpc.offset == 0
            && rpc.path.is_empty()
            && rpc.peer.is_empty(),
        "public quotes disabled or invalid"
    );
    let at = dainet_scheduler::now()?;
    let signed = dainet_protocol::verify(&rpc.data, wire::REQUEST_KIND, at)?;
    let body = signed.body();
    ensure!(
        body.issued_at <= at.saturating_add(5)
            && body.expires_at - body.issued_at <= 60
            && dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&body.issuer)))?
                .to_string()
                == peer,
        "quote request peer or expiry mismatch"
    );
    let request: QuoteRequest = wire::canonical(&body.payload, wire::MAX_QUOTE_REQUEST)?;
    let spec = request.specification.context("quote specification")?;
    scope(engine, &spec)?;
    let state = finality::settlement_state(&engine.config)?
        .context("fresh finalized assignment unavailable")?
        .select_current(&spec.assignment)?;
    spec.validate(&state.assignment, state.height)?;
    ensure!(
        state.policy_enabled
            && spec.payer == body.issuer
            && spec.payer != engine.identity.public_key()
            && rpc.id == hex::encode(&spec.intent)
            && spec
                .payees(&state.assignment)
                .contains(&(request.role, engine.identity.public_key().to_vec()))
            && (matches!(spec.version, 3..=6)
                || (state.assignment.runtime == dainet_reference_execution::runtime_root()
                    && state.assignment.suite == dainet_reference_execution::suite_root())),
        "quote role, payer or runtime unavailable"
    );
    let (price_numerator, price_denominator) = if spec.version == 6 {
        engine
            .config
            .public_pipeline_pricing
            .as_ref()
            .context("owner has not set pipeline prices")?
            .rate(request.role)?
    } else if spec.version == 5 {
        engine
            .config
            .public_validation_pricing
            .as_ref()
            .context("owner has not set validation prices")?
            .rate(request.role)?
    } else if spec.version == 4 {
        engine
            .config
            .public_custody_pricing
            .as_ref()
            .context("owner has not set storage lease prices")?
            .rate(request.role)?
    } else if spec.version == 3 {
        engine
            .config
            .public_transfer_pricing
            .as_ref()
            .context("owner has not set transfer prices")?
            .rate(request.role)?
    } else {
        engine
            .config
            .public_pricing
            .as_ref()
            .context("owner has not set public prices")?
            .rate(request.role)?
    };
    let root = format!("blake3:{}", hex::encode(&state.assignment.model));
    let store = engine
        .store
        .lock()
        .map_err(|_| anyhow::anyhow!("store lock"))?;
    let manifest = dainet_store::manifest::verify(&store.manifest(&root)?)?;
    ensure!(
        (matches!(spec.version, 3 | 4)
            || if spec.version == 6 {
                manifest.runtime == "gpt2-pipeline-v1"
            } else {
                manifest.runtime == "smollm2-135m-instruct-v1"
            })
            && manifest.id()? == root,
        "reference model unavailable"
    );
    if let Some(job) = &spec.transfer {
        dainet_store::funded_transfer::validate_manifest(job, &manifest)?;
        if request.role == 1 {
            crate::public_transfer::provider_policy(engine)?;
            for chunk in &job.chunks {
                ensure!(
                    store.chunk_present(&format!("blake3:{}", hex::encode(&chunk.digest)))?,
                    "quoted transfer content unavailable"
                );
            }
        }
    }
    if let Some(job) = &spec.custody {
        dainet_store::funded_transfer::validate_manifest(&job.content(), &manifest)?;
        crate::public_custody::owner_policy(engine, job, request.role == 1)?;
        if request.role == 1 {
            for chunk in &job.chunks {
                ensure!(
                    store.chunk_present(&format!("blake3:{}", hex::encode(&chunk.digest)))?,
                    "quoted storage content unavailable"
                );
            }
        }
    }
    if let Some(job) = &spec.pipeline {
        crate::public_pipeline::owner_policy(engine)?;
        ensure!(at < job.validate()?.expires_at, "pipeline parent expired");
        crate::runtime_registry::FundedRequest::validate_pipeline_model(job, &manifest)?;
        dainet_store::verify_execution(&engine.config.cache_dir, &manifest, job.stage)?;
    }
    if let Some(work) = &spec.validation {
        crate::public_validation::owner_policy(engine)?;
        crate::runtime_registry::FundedRequest::validate_validation_model(
            work.validate()?,
            &work.proposal,
            &state
                .registry
                .as_ref()
                .context("validation registry")?
                .policy()?,
            &manifest,
            at,
        )?;
        for chunk in manifest.chunks() {
            ensure!(
                store.chunk_present(&chunk.hash)?,
                "quoted validation artifacts unavailable"
            );
        }
    }
    drop(store);
    if spec.validation.is_none() {
        // A retained manifest is not current registry admission. In particular, a
        // revoked or still-pending model must not attract newly approved funding.
        ensure!(
            engine
                .registry
                .as_ref()
                .context("model registry unavailable")?
                .lock()
                .map_err(|_| anyhow::anyhow!("registry lock"))?
                .status(&manifest, at)?
                .state
                == "admitted",
            "model is not currently admitted"
        );
    }
    let quote = Quote {
        specification_hash: spec.hash().to_vec(),
        role: request.role,
        maximum_units: if request.role == 1 {
            spec.provider_units()?
        } else {
            1
        },
        price_numerator,
        price_denominator,
    };
    let mut jobs = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?;
    let data = if let Some((old, bytes)) = jobs.issued_quote(&spec.intent, request.role)? {
        ensure!(
            old == spec.encode_to_vec(),
            "intent already quoted with different terms"
        );
        dainet_protocol::verify(&bytes, wire::QUOTE_KIND, at)?;
        bytes
    } else {
        let bytes = jobs.sign(&engine.identity, wire::QUOTE_KIND, at + 300, &quote)?;
        jobs.record_quote(&spec, request.role, &bytes, state.height)?;
        bytes
    };
    Ok(Response {
        data,
        ..Default::default()
    })
}

struct QuoteProgress {
    started: std::time::Instant,
    phase: &'static str,
}
impl QuoteProgress {
    fn phase(&mut self, phase: &'static str) {
        self.phase = phase;
        eprintln!(
            "{}",
            serde_json::json!({"event":"public_quote_progress", "phase":phase,
            "elapsed_ms":self.started.elapsed().as_millis()})
        );
    }
}
impl Drop for QuoteProgress {
    fn drop(&mut self) {
        // No prompt, model, account, intent or signed payload enters this log.
        eprintln!(
            "{}",
            serde_json::json!({"event":"public_quote_finished", "phase":self.phase,
            "elapsed_ms":self.started.elapsed().as_millis()})
        );
    }
}

// Retransmit the same signed advisory request: issuing a fresh intent after an
// ambiguous reply would consume another offer slot. Nothing here funds work.
async fn retry_quote<F, Fut>(request: Request, mut transfer: F) -> Result<Response>
where
    F: FnMut(Request) -> Fut,
    Fut: std::future::Future<Output = Result<Response>>,
{
    for attempt in 0..3 {
        dainet_protocol::verify(&request.data, wire::REQUEST_KIND, dainet_scheduler::now()?)?;
        match transfer(request.clone()).await {
            Ok(reply) if reply.error.is_empty() => return Ok(reply),
            Ok(_) | Err(_) if attempt < 2 => {
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
            _ => anyhow::bail!("funded role quote unavailable after bounded retries"),
        }
    }
    unreachable!("bounded quote attempts return")
}

pub async fn prepare(engine: &Engine, bytes: &[u8]) -> Result<serde_json::Value> {
    ensure!(
        bytes.len() <= 8192 && engine.config.mode != "private" && !*engine.paused.borrow(),
        "public quote unavailable or oversized"
    );
    let input: QuoteInput = serde_json::from_slice(bytes)?;
    ensure!(
        input.prompt.len() <= 4096
            && !input.prompt.is_empty()
            && (1..=32).contains(&input.max_tokens)
            && input.budget <= 1_000_000_000
            && matches!(input.mode.as_deref(), None | Some("auto" | "community")),
        "invalid public request limits or mode"
    );
    if input.mode.as_deref() == Some("auto") && input.provider.is_none() {
        let local = engine.clone();
        let root = input.root.clone();
        if tokio::task::spawn_blocking(move || local.local_available(&root)).await? {
            return Ok(
                serde_json::json!({"version":1,"execution_mode":"local","maximum_debit":0,"reserved":0,"root":input.root}),
            );
        }
    }
    let network = engine
        .network
        .as_ref()
        .context("peer networking disabled")?;
    let mut progress = QuoteProgress {
        started: std::time::Instant::now(),
        phase: "snapshot",
    };
    progress.phase("snapshot");
    // Quotes are advisory and every payee checks the same assignment. A fresh
    // protected projection is sufficient here; payer signing still refreshes and
    // verifies proofs independently after explicit approval.
    let state = match finality::settlement_state(&engine.config) {
        Ok(Some(state)) => state,
        _ => {
            progress.phase("synchronize");
            tokio::time::timeout(
                std::time::Duration::from_secs(6),
                finality::refresh(&engine.config, Some(network), engine.identity.public_key()),
            )
            .await
            .context("quote finality unavailable; retry after synchronization")??;
            finality::settlement_state(&engine.config)?
                .context("fresh finalized balance unavailable")?
        }
    };
    dainet_store::manifest::validate_hash(&input.root)?;
    let state = state.select_model(
        &hex::decode(&input.root[7..])?,
        &dainet_reference_execution::runtime_root(),
        &dainet_reference_execution::suite_root(),
    )?;
    let profile = engine.config.network_profile.as_ref().context("profile")?;
    ensure!(
        state.policy_enabled
            && input.root == format!("blake3:{}", hex::encode(&state.assignment.model))
            && input.budget > 0
            && input.budget <= state.available,
        "model unavailable or insufficient finalized balance"
    );
    // Discovery supplies candidates, never settlement trust. Every role must
    // independently sign this same specification before the caller can approve.
    let provider = network
        .snapshot()
        .peers
        .into_iter()
        .filter(|p| {
            p.connected
                && p.compute
                && p.signed_record_fresh
                && !p.banned
                && engine.eligible(&p.peer_id)
                && p.model_roots.contains(&input.root)
                && input
                    .provider
                    .as_ref()
                    .is_none_or(|wanted| wanted == &p.node_id)
        })
        .filter_map(|p| {
            p.node_id
                .strip_prefix("ed25519:")
                .and_then(|v| hex::decode(v).ok())
        })
        .find(|key| {
            key.len() == 32
                && key.as_slice() != engine.identity.public_key()
                && !state.assignment.reviewers.contains(key)
                && !state.assignment.adjudicators.contains(key)
        })
        .context("no connected provider for this admitted model")?;
    let job = ReferenceJob::new(
        &policy(engine, &state.assignment, provider.clone())?,
        input.prompt,
        input.max_tokens,
    )?;
    let span = quote_lifetime(state.assignment.maximum_lifetime_blocks);
    let work = span
        .checked_sub(state.assignment.challenge_blocks)
        .context("assignment lifetime")?
        / 3;
    ensure!(work >= 4, "assignment lifetime too short for quoted work");
    let mut spec = Specification {
        version: if profile.reference_rules()? >= 7 {
            2
        } else {
            1
        },
        network: profile.network_id.clone(),
        fingerprint: engine
            .config
            .trusted_profile_fingerprint
            .clone()
            .context("profile pin")?,
        genesis: state.assignment.genesis.clone(),
        reservation_genesis: hex::decode(&profile.reservation_genesis)?,
        assignment: state.assignment.id()?,
        payer: engine.identity.public_key().to_vec(),
        provider,
        intent: rand::random::<[u8; 32]>().to_vec(),
        job: job.commitment().to_vec(),
        maximum_output_tokens: input.max_tokens,
        transfer: None,
        custody: None,
        validation: None,
        pipeline: None,
        maximum_debit: input.budget,
        sequence: state
            .sequence
            .checked_add(1)
            .context("payer sequence exhausted")?,
        provider_deadline: state
            .height
            .checked_add(work)
            .context("deadline overflow")?,
        review_deadline: state
            .height
            .checked_add(work * 2)
            .context("deadline overflow")?,
        final_deadline: state
            .height
            .checked_add(span)
            .context("deadline overflow")?,
    };
    if spec.version == 2 {
        spec.intent = spec.scoped_intent()?;
    }
    gather(engine, &state, spec, &mut progress).await
}

pub(crate) async fn quote_plan(
    engine: &Engine,
    state: &finality::SettlementState,
    spec: Specification,
) -> Result<serde_json::Value> {
    let mut progress = QuoteProgress {
        started: std::time::Instant::now(),
        phase: "snapshot",
    };
    gather(engine, state, spec, &mut progress).await
}

async fn gather(
    engine: &Engine,
    state: &finality::SettlementState,
    spec: Specification,
    progress: &mut QuoteProgress,
) -> Result<serde_json::Value> {
    let network = engine
        .network
        .as_ref()
        .context("peer networking disabled")?;
    spec.validate(&state.assignment, state.height)?;
    progress.phase("peer_quotes");
    let quotes = stream::iter(spec.payees(&state.assignment))
        .map(|(role, key)| {
            let spec = spec.clone();
            async move {
                let peer =
                    dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(&key)))?.to_string();
                let at = dainet_scheduler::now()?;
                let data = engine
                    .jobs
                    .lock()
                    .map_err(|_| anyhow::anyhow!("job lock"))?
                    .sign(
                        &engine.identity,
                        wire::REQUEST_KIND,
                        at + 60,
                        &QuoteRequest {
                            specification: Some(spec.clone()),
                            role,
                        },
                    )?;
                let reply = retry_quote(
                    Request {
                        operation: wire::QUOTE_OPERATION,
                        peer,
                        id: hex::encode(&spec.intent),
                        data,
                        ..Default::default()
                    },
                    |request| network.transfer(request),
                )
                .await?;
                let signed = dainet_protocol::verify(
                    &reply.data,
                    wire::QUOTE_KIND,
                    dainet_scheduler::now()?,
                )?;
                ensure!(
                    signed.body().issuer == key,
                    "quote response signer mismatch"
                );
                Ok::<_, anyhow::Error>(reply.data)
            }
        })
        .buffer_unordered(4)
        .try_collect::<Vec<_>>();
    let quotes = tokio::time::timeout(std::time::Duration::from_secs(30), quotes)
        .await
        .context("peer quote phase timed out")??;
    progress.phase("preview");
    let plan = Plan {
        specification: Some(spec),
        quotes,
    };
    let funding = wire::funding(
        &plan,
        &state.assignment,
        state.height,
        dainet_scheduler::now()?,
    )?;
    let mut preview = finality::preview_funding(&engine.config, &engine.identity, funding)?;
    preview["execution_mode"] = "community".into();
    if let Some(job) = plan
        .specification
        .as_ref()
        .and_then(|spec| spec.transfer.as_ref())
    {
        preview["work_class"] = "transfer".into();
        preview["units"] = "verified_bytes".into();
        preview["content_bytes"] = job.units()?.into();
        preview["root"] = format!("blake3:{}", hex::encode(&job.model)).into();
        preview["recipient"] = hex::encode(&job.recipient).into();
        preview["chunks"] = serde_json::json!(job.chunks.iter().map(|c|serde_json::json!({"hash":format!("blake3:{}",hex::encode(&c.digest)),"bytes":c.bytes})).collect::<Vec<_>>());
        preview["verification"] = "Funded review of an exact recipient-signed content receipt, with challenge and adjudication.".into();
        preview["privacy"] = "The provider and assigned reviewers learn the requested content identities and destination. A receipt does not establish independent operators or private routing.".into();
    }

    if let Some(job) = plan
        .specification
        .as_ref()
        .and_then(|spec| spec.custody.as_ref())
    {
        preview["work_class"] = "custody".into();
        preview["units"] = "byte_seconds".into();
        preview["content_bytes"] = job.bytes()?.into();
        preview["byte_seconds"] = job.units()?.into();
        preview["lease_seconds"] = job.lease_seconds.into();
        preview["response_seconds"] = job.response_seconds.into();
        preview["root"] = format!("blake3:{}", hex::encode(&job.model)).into();
        preview["chunks"] = serde_json::json!(job.chunks.iter().map(|c|serde_json::json!({"hash":format!("blake3:{}",hex::encode(&c.digest)),"bytes":c.bytes})).collect::<Vec<_>>());
        preview["verification"] = "Three timed full-chunk samples over the lease, verified by the assigned funded quorum, with challenge and historical adjudication.".into();
        preview["privacy"] = "Providers and assigned witnesses learn the content identities. Sampling does not prove continuous possession, independent operators or resistance to outsourced responses.".into();
    }
    if let Some(work) = plan
        .specification
        .as_ref()
        .and_then(|spec| spec.validation.as_ref())
    {
        let job = work.validate()?;
        preview["work_class"] = "validation".into();
        preview["units"] = "completed_suite_executions".into();
        preview["provider_units"] = 1.into();
        preview["root"] = format!("blake3:{}", hex::encode(&job.model)).into();
        preview["proposal"] = hex::encode(&job.proposal).into();
        preview["proposer"] = hex::encode(&job.proposer).into();
        preview["verification"] = "Independent fixed-suite execution and funded quorum review. Matching completed negative validation can be paid; payment does not admit a model.".into();
        preview["privacy"] = "The provider and assigned reviewers receive the exact signed proposal and fixed validation transcript.".into();
    }
    preview["plan_hex"] = hex::encode(plan.encode_to_vec()).into();
    preview["quotes_expire_at"] = plan
        .quotes
        .iter()
        .map(|b| {
            dainet_protocol::verify(
                b,
                wire::QUOTE_KIND,
                dainet_scheduler::now().unwrap_or(u64::MAX),
            )
            .map(|v| v.body().expires_at)
        })
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .min()
        .context("quotes missing")?
        .into();
    progress.phase("complete");
    Ok(preview)
}

pub fn approved(engine: &Engine, bytes: &[u8]) -> Result<Plan> {
    ensure!(bytes.len() <= 55_000, "approval size");
    let approval: Approval = serde_json::from_slice(bytes)?;
    ensure!(
        approval.accept && approval.plan_hex.len() <= wire::MAX_PLAN * 2,
        "explicit quote approval required"
    );
    let plan: Plan = wire::canonical(&hex::decode(approval.plan_hex)?, wire::MAX_PLAN)?;
    let spec = plan.specification.as_ref().context("specification")?;
    scope(engine, spec)?;
    ensure!(
        matches!(spec.version, 1 | 2),
        "typed services require their explicit approval paths"
    );
    ensure!(
        spec.payer == engine.identity.public_key()
            && hex::encode(&spec.intent) == approval.intent
            && spec.maximum_debit == approval.maximum_debit,
        "approval differs from quoted payer, intent or maximum debit"
    );
    Ok(plan)
}

/// Confirmation authorizes only this funding transaction; inclusion, dispatch,
/// execution, review and payment are distinct subsequent states.
pub async fn submit(engine: &Engine, bytes: &[u8]) -> Result<serde_json::Value> {
    let plan = approved(engine, bytes)?;
    let spec = plan.specification.as_ref().context("specification")?;
    let approval: Approval = serde_json::from_slice(bytes)?;
    ensure!(!*engine.paused.borrow(), "node paused");
    let execution = dainet_protocol::settlement::ProviderExecution {
        payer: spec.payer.clone(),
        intent: spec.intent.clone(),
        prompt: approval.prompt,
        maximum_output_tokens: spec.maximum_output_tokens,
    };
    // An exact repeated confirmation observes the same durable request. It does
    // not require still-live quote envelopes or create another payment.
    let old = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?
        .public_request(&spec.intent)
        .ok();
    if let Some(old) = old {
        ensure!(
            old.plan == plan.encode_to_vec() && old.execution == execution.encode_to_vec(),
            "confirmed request changed"
        );
        return crate::public_requester::status(engine, &spec.intent);
    }
    let state = finality::settlement_state(&engine.config)?
        .context("fresh finalized state unavailable")?
        .select_current(&spec.assignment)?;
    let job = ReferenceJob::new(
        &policy(engine, &state.assignment, spec.provider.clone())?,
        execution.prompt.clone(),
        execution.maximum_output_tokens,
    )?;
    ensure!(
        job.commitment().as_slice() == spec.job,
        "approved prompt changed"
    );
    let funding = wire::funding(
        &plan,
        &state.assignment,
        state.height,
        dainet_scheduler::now()?,
    )?;
    finality::preview_funding(&engine.config, &engine.identity, funding.clone())?;
    let mut jobs = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?;
    if funding.version == 3 {
        jobs.enable_scoped_retention(&funding.genesis.as_slice().try_into()?, &engine.identity)?;
    }
    jobs.approve_public_request(
        &spec.intent,
        &plan.encode_to_vec(),
        &execution.encode_to_vec(),
        &funding.encode_to_vec(),
    )?;
    Ok(
        serde_json::json!({"version":1,"status":"APPROVED","intent":hex::encode(&spec.intent),
        "maximum_debit":spec.maximum_debit,"finality":false}),
    )
}

/// Automatic peer work must match an actual price issued by this node. An
/// operator's explicit local execute command remains a separate authorization.
pub fn require_offer(
    engine: &Engine,
    funding: &dainet_settlement::reference_funding::Funding,
    role: u32,
) -> Result<()> {
    let (spec, bytes) = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("job lock"))?
        .issued_quote(&funding.intent, role)?
        .context("no locally issued public offer")?;
    let spec: Specification = wire::canonical(&spec, wire::MAX_SPECIFICATION)?;
    scope(engine, &spec)?;
    // The envelope was authenticated when issued. Recheck its signature at its
    // issue time: transport expiry does not revoke a finalized block-bound offer.
    let envelope = dainet_protocol::SignedEnvelope::decode(bytes.as_slice())?;
    let issued = envelope
        .body
        .as_ref()
        .context("issued quote body")?
        .issued_at;
    let signed = dainet_protocol::verify(&bytes, wire::QUOTE_KIND, issued)?;
    let quote: Quote = wire::canonical(&signed.body().payload, 1024)?;
    let local = engine.identity.public_key();
    let line = funding
        .lines
        .iter()
        .find(|line| {
            line.role == role && line.terms.as_ref().is_some_and(|line| line.payee == local)
        })
        .and_then(|line| line.terms.as_ref())
        .context("funded offer line")?;
    ensure!(
        signed.body().issuer == local
            && quote.specification_hash == spec.hash()
            && quote.role == role
            && spec.genesis == funding.genesis
            && spec.reservation_genesis == funding.reservation_genesis
            && spec.assignment == funding.assignment
            && spec.payer == funding.payer
            && spec.provider == funding.provider
            && spec.intent == funding.intent
            && spec.job == funding.job
            && spec.maximum_debit == funding.maximum_debit
            && spec.sequence == funding.sequence
            && spec.provider_deadline == funding.provider_deadline
            && spec.review_deadline == funding.review_deadline
            && spec.final_deadline == funding.final_deadline
            && quote.maximum_units == line.maximum_units
            && quote.price_numerator == line.price_numerator
            && quote.price_denominator == line.price_denominator,
        "funded work differs from locally issued price"
    );
    Ok(())
}

#[cfg(test)]
pub(crate) fn test_offer(
    engine: &Engine,
    funding: &dainet_settlement::reference_funding::Funding,
    role: u32,
) {
    let line = funding
        .lines
        .iter()
        .find(|line| {
            line.role == role && line.terms.as_ref().unwrap().payee == engine.identity.public_key()
        })
        .unwrap()
        .terms
        .as_ref()
        .unwrap();
    let spec = Specification {
        version: if funding.version == 3 { 2 } else { 1 },
        network: engine
            .config
            .network_profile
            .as_ref()
            .unwrap()
            .network_id
            .clone(),
        fingerprint: engine.config.trusted_profile_fingerprint.clone().unwrap(),
        genesis: funding.genesis.clone(),
        reservation_genesis: funding.reservation_genesis.clone(),
        assignment: funding.assignment.clone(),
        payer: funding.payer.clone(),
        provider: funding.provider.clone(),
        intent: funding.intent.clone(),
        job: funding.job.clone(),
        maximum_output_tokens: 2,
        transfer: None,
        custody: None,
        validation: None,
        pipeline: None,
        maximum_debit: funding.maximum_debit,
        sequence: funding.sequence,
        provider_deadline: funding.provider_deadline,
        review_deadline: funding.review_deadline,
        final_deadline: funding.final_deadline,
    };
    let quote = Quote {
        specification_hash: spec.hash().to_vec(),
        role,
        maximum_units: line.maximum_units,
        price_numerator: line.price_numerator,
        price_denominator: line.price_denominator,
    };
    let at = dainet_scheduler::now().unwrap();
    let mut jobs = engine.jobs.lock().unwrap();
    let signed = jobs
        .sign(&engine.identity, wire::QUOTE_KIND, at + 300, &quote)
        .unwrap();
    jobs.record_quote(&spec, role, &signed, 1).unwrap();
}

#[cfg(test)]
mod retry_tests {
    use super::*;

    fn request(expires_at: u64) -> Request {
        let now = dainet_scheduler::now().unwrap();
        Request {
            operation: wire::QUOTE_OPERATION,
            peer: "fixed-role-peer".into(),
            id: "fixed-intent".into(),
            data: dainet_protocol::sign(
                &dainet_identity::Identity::generate(),
                wire::REQUEST_KIND,
                1,
                now - 1,
                expires_at,
                vec![1],
            )
            .unwrap(),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn retries_preserve_exact_signed_request_and_stop_at_three() {
        let request = request(dainet_scheduler::now().unwrap() + 60);
        let expected = request.encode_to_vec();
        let mut calls = 0;
        let result = retry_quote(request.clone(), |value| {
            assert_eq!(value.encode_to_vec(), expected);
            calls += 1;
            std::future::ready(if calls == 3 {
                Ok(Response {
                    data: vec![42],
                    ..Default::default()
                })
            } else if calls == 1 {
                Err(anyhow::anyhow!("ambiguous transport loss"))
            } else {
                Ok(Response {
                    error: "execution_timeout".into(),
                    ..Default::default()
                })
            })
        })
        .await
        .unwrap();
        assert_eq!(calls, 3);
        assert_eq!(result.data, vec![42]);
        calls = 0;
        assert!(retry_quote(request, |_| {
            calls += 1;
            std::future::ready(Err(anyhow::anyhow!("unavailable")))
        })
        .await
        .is_err());
        assert_eq!(calls, 3);
    }

    #[tokio::test]
    async fn expiry_blocks_transport_and_success_is_never_retried_for_bad_signature() {
        let mut calls = 0;
        assert!(retry_quote(request(dainet_scheduler::now().unwrap()), |_| {
            calls += 1;
            std::future::ready(Ok(Response::default()))
        })
        .await
        .is_err());
        assert_eq!(calls, 0);
        let reply = retry_quote(request(dainet_scheduler::now().unwrap() + 60), |_| {
            calls += 1;
            std::future::ready(Ok(Response {
                data: vec![0],
                ..Default::default()
            }))
        })
        .await
        .unwrap();
        assert_eq!(calls, 1);
        assert!(dainet_protocol::verify(
            &reply.data,
            wire::QUOTE_KIND,
            dainet_scheduler::now().unwrap()
        )
        .is_err());
    }
}
