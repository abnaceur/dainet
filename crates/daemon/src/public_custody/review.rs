use super::peer::{context, wall};
use super::*;
use dainet_protocol::custody as wire;
use dainet_settlement::{
    custody_work::{OfferEvidence, ReviewEvidence},
    reference_funding::DecisionCertificate,
};
use dainet_store::rpc::{Request, Response};
use prost::Message;

fn request(engine: &Engine, intent: &[u8], action: u32) -> Result<wire::Request> {
    let (network, fingerprint) = context(engine)?;
    Ok(wire::Request {
        version: 4,
        network: network.into(),
        fingerprint: fingerprint.into(),
        intent: intent.to_vec(),
        action,
        ..Default::default()
    })
}
async fn send(engine: &Engine, recipient: &[u8], request: wire::Request) -> Result<Response> {
    let (network, fingerprint) = context(engine)?;
    wire::validate(&request.encode_to_vec(), network, fingerprint)?;
    let data = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .sign(
            &engine.identity,
            wire::KIND,
            dainet_scheduler::now()? + 60,
            &request,
        )?;
    let response = engine
        .network
        .as_ref()
        .context("custody network")?
        .transfer(Request {
            operation: wire::OPERATION,
            id: hex::encode(&request.intent),
            data,
            peer: dainet_p2p::node_peer(&format!("ed25519:{}", hex::encode(recipient)))?
                .to_string(),
            ..Default::default()
        })
        .await?;
    ensure!(
        response.error.is_empty(),
        "custody peer unavailable or request rejected"
    );
    Ok(response)
}
pub(crate) async fn dispatch(engine: &Engine, intent: &[u8], job: &CustodyJob) -> Result<()> {
    let mut r = request(engine, intent, 1)?;
    r.job = Some(job.clone());
    send(engine, &job.provider, r).await?;
    Ok(())
}
async fn renew(
    engine: &Engine,
    intent: &[u8],
    grant: &mut dainet_finality_verifier::journal::AdmittedCustodyReview,
    refresh_at: &mut tokio::time::Instant,
    deadline: tokio::time::Instant,
) -> Result<()> {
    owner_policy(engine, grant.job(), false)?;
    ensure!(
        tokio::time::Instant::now() < deadline,
        "custody reviewer owner deadline"
    );
    if tokio::time::Instant::now() >= *refresh_at {
        match finality::custody::Prepared::new(engine, intent, grant.job()).await {
            Ok(prepared) => {
                prepared.renew_review(engine, grant)?;
                *refresh_at = tokio::time::Instant::now() + Duration::from_secs(5);
            }
            Err(_) => {
                let registry = engine
                    .registry
                    .as_ref()
                    .context("custody registry")?
                    .lock()
                    .map_err(|_| anyhow::anyhow!("registry lock"))?;
                grant.ensure_registry_admitted(&registry, wall()?)?;
                *refresh_at = tokio::time::Instant::now() + Duration::from_secs(1);
            }
        }
    }
    crate::public_transfer::resource_limits(engine, 0).await?;
    Ok(())
}
async fn sample_live(
    engine: &Engine,
    grant: &dainet_finality_verifier::journal::AdmittedCustodyReview,
    deadline: tokio::time::Instant,
) -> Result<()> {
    owner_policy(engine, grant.job(), false)?;
    ensure!(
        tokio::time::Instant::now() < deadline,
        "custody reviewer owner deadline"
    );
    crate::public_transfer::resource_limits(engine, 0).await?;
    let registry = engine
        .registry
        .as_ref()
        .context("custody registry")?
        .lock()
        .map_err(|_| anyhow::anyhow!("registry lock"))?;
    grant.ensure_registry_admitted(&registry, wall()?)
}
pub(crate) async fn decision(
    engine: &Engine,
    intent: &[u8],
    evidence: &OfferEvidence,
    role: u32,
    nonce: [u8; 32],
) -> Result<DecisionCertificate> {
    evidence.validate()?;
    let job = evidence.job.as_ref().context("custody evidence job")?;
    let state = finality::settlement_state(&engine.config)?.context("custody decision finality")?;
    let reservation = state
        .reservations
        .iter()
        .find(|r| r.funding.as_ref().is_some_and(|f| f.intent == intent))
        .context("custody decision funding")?;
    let funding = reservation.funding.as_ref().context("custody funding")?;
    let assignment = state.assignment_for(funding)?;
    evidence.verify_funding(assignment, reservation)?;
    if role == 3 {
        let mut records = std::collections::BTreeMap::new();
        let saved = engine
            .jobs
            .lock()
            .map_err(|_| anyhow::anyhow!("journal lock"))?
            .custody_reviews(intent)?;
        for bytes in saved {
            let value = ReviewEvidence::decode_canonical(&bytes)?;
            value.verify_funding(assignment, reservation)?;
            records.insert(value.validate()?.witness.clone(), value);
        }
        for witness in &assignment.reviewers {
            if records.len() >= assignment.review_quorum()? {
                break;
            }
            if records.contains_key(witness) {
                continue;
            }
            let reply = match send(engine, witness, request(engine, intent, 5)?).await {
                Ok(reply) => reply,
                Err(_) => continue,
            };
            let value = ReviewEvidence::decode_canonical(&reply.data)?;
            value.verify_funding(assignment, reservation)?;
            ensure!(
                value.validate()?.witness == *witness,
                "custody history peer mismatch"
            );
            engine
                .jobs
                .lock()
                .map_err(|_| anyhow::anyhow!("journal lock"))?
                .save_custody_review(intent, &reply.data)?;
            records.insert(witness.clone(), value);
        }
        return finality::custody::Prepared::new(engine, intent, job)
            .await?
            .adjudicate(
                engine,
                job,
                nonce,
                &records.into_values().collect::<Vec<_>>(),
            );
    }
    ensure!(role == 2, "custody decision role");
    // Recover only the exact saved observation/vote, never a new timed observer.
    let saved = engine
        .jobs
        .lock()
        .map_err(|_| anyhow::anyhow!("journal lock"))?
        .custody_reviews(intent)?;
    for bytes in saved {
        let value = ReviewEvidence::decode_canonical(&bytes)?;
        value.verify_funding(assignment, reservation)?;
        let witness = value.validate()?;
        if witness.witness == engine.identity.public_key() {
            ensure!(
                witness.start_nonce == nonce,
                "custody recovered start mismatch"
            );
            return value.certificate.context("custody recovered certificate");
        }
    }
    owner_policy(engine, job, false)?;
    let _capacity = engine.content_capacity()?;
    let mut grant = finality::custody::Prepared::wait(engine, intent, job)
        .await?
        .admit_review(engine, job, nonce)?;
    let deadline = tokio::time::Instant::now()
        + Duration::from_secs(u64::from(engine.config.resources.max_seconds).min(600));
    let mut begun = tokio::time::Instant::now();
    let mut refresh_at = begun + Duration::from_secs(5);
    for round in 0..3_u64 {
        let due = begun + Duration::from_secs(job.lease_seconds * round / 2);
        while tokio::time::Instant::now() < due {
            renew(engine, intent, &mut grant, &mut refresh_at, deadline).await?;
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        renew(engine, intent, &mut grant, &mut refresh_at, deadline).await?;
        let challenge = {
            let registry = engine
                .registry
                .as_ref()
                .context("custody registry")?
                .lock()
                .map_err(|_| anyhow::anyhow!("registry lock"))?;
            grant.begin_round(&engine.identity, &registry, wall()?)?
        };
        if round == 0 {
            begun = tokio::time::Instant::now();
        }
        let sample_deadline =
            tokio::time::Instant::now() + Duration::from_secs(job.response_seconds);
        let mut r = request(engine, intent, 2)?;
        r.challenge = Some(challenge.clone());
        let answer = loop {
            sample_live(engine, &grant, deadline).await?;
            let reply =
                tokio::time::timeout_at(sample_deadline, send(engine, &job.provider, r.clone()))
                    .await
                    .context("custody answer timeout")?;
            if let Ok(reply) = reply {
                if !reply.data.is_empty() {
                    break reply;
                }
            }
            ensure!(
                tokio::time::Instant::now() < sample_deadline,
                "custody answer deadline"
            );
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        {
            owner_policy(engine, job, false)?;
            ensure!(
                tokio::time::Instant::now() < deadline,
                "custody reviewer owner deadline"
            );
            let registry = engine
                .registry
                .as_ref()
                .context("custody registry")?
                .lock()
                .map_err(|_| anyhow::anyhow!("registry lock"))?;
            grant.accept_answer(&answer.data, &registry, wall()?)?;
        }
        let total = challenge.selected_chunk(job)?.bytes;
        let mut offset = 0;
        while offset < total {
            sample_live(engine, &grant, deadline).await?;
            let mut r = request(engine, intent, 3)?;
            r.challenge_hash = challenge.commitment().to_vec();
            r.offset = offset;
            // A transport timeout can follow a successful provider read. Retry
            // this exact offset under the SAME sample deadline; the provider's
            // existing two-times-chunk byte budget still counts every read.
            // Never restart the round or advance the consumer on a lost reply.
            let reply = loop {
                sample_live(engine, &grant, deadline).await?;
                if let Ok(reply) =
                    tokio::time::timeout_at(sample_deadline, send(engine, &job.provider, r.clone()))
                        .await
                        .context("custody range timeout")?
                {
                    break reply;
                }
                ensure!(
                    tokio::time::Instant::now() < sample_deadline,
                    "custody range deadline"
                );
                tokio::time::sleep(Duration::from_millis(250)).await;
            };
            let registry = engine
                .registry
                .as_ref()
                .context("custody registry")?
                .lock()
                .map_err(|_| anyhow::anyhow!("registry lock"))?;
            owner_policy(engine, job, false)?;
            ensure!(
                tokio::time::Instant::now() < deadline,
                "custody reviewer owner deadline"
            );
            grant.push(offset, &reply.data, &registry, wall()?)?;
            offset += reply.data.len() as u64;
        }
        let registry = engine
            .registry
            .as_ref()
            .context("custody registry")?
            .lock()
            .map_err(|_| anyhow::anyhow!("registry lock"))?;
        owner_policy(engine, job, false)?;
        grant.finish_round(&engine.identity, &registry, wall()?)?;
        eprintln!(
            "{}",
            serde_json::json!({"event":"custody_round_observed","intent":hex::encode(intent),"round":round,"at":dainet_scheduler::now()?})
        );
    }
    loop {
        owner_policy(engine, job, false)?;
        ensure!(
            tokio::time::Instant::now() < deadline,
            "custody reviewer owner deadline"
        );
        {
            let registry = engine
                .registry
                .as_ref()
                .context("custody registry")?
                .lock()
                .map_err(|_| anyhow::anyhow!("registry lock"))?;
            grant.ensure_registry_admitted(&registry, wall()?)?;
        }
        match tokio::time::timeout_at(
            deadline,
            finality::custody::Prepared::new(engine, intent, job),
        )
        .await
        {
            Ok(Ok(prepared)) => {
                prepared.renew_review(engine, &mut grant)?;
                return prepared.finish_review(engine, grant);
            }
            Ok(Err(_)) => tokio::time::sleep(Duration::from_millis(500)).await,
            Err(_) => anyhow::bail!("custody final observation proof deadline"),
        }
    }
}
