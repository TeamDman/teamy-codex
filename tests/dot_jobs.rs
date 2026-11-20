#![cfg(feature = "dot-jobs")]

#[path = "support/dot_jobs/mod.rs"]
mod support;

use reqwest::Client;
use std::fs;
use std::sync::Arc;
use std::time::Duration;
use support::CALLER;
use support::CONNECTOR;
use support::DotJobLoopbackServer;
use support::DotJobSubscriptionFile;
use support::DotJobWebhookFixture;
use support::NONCE;
use support::assert_claim_denied;
use support::replay_event;
use support::run_cli;
use support::run_connector_work;
use support::subscribe;
use support::verify_result;
use support::verify_unsubscribe;
use teamy_codex::dot_jobs::DotJobClient;
use teamy_codex::dot_jobs::DotJobServer;
use teamy_codex::dot_jobs::JobPhase;
use teamy_codex::dot_jobs::JobStatus;
use tokio::sync::mpsc;
use tokio::time::timeout;

#[tokio::test]
async fn dot_job_round_trip_rejects_duplicate_work_and_unauthorized_access() -> eyre::Result<()> {
    let subscriptions = DotJobSubscriptionFile::new();
    let (event_sender, mut events) = mpsc::unbounded_channel();
    let webhook = Arc::new(DotJobWebhookFixture::new(event_sender));
    let server = DotJobServer::new(
        CALLER,
        CONNECTOR,
        subscriptions.path().to_path_buf(),
        Arc::<DotJobWebhookFixture>::clone(&webhook),
    )?;
    let loopback = DotJobLoopbackServer::start(server).await?;
    let http = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()?;

    let subscription_id = subscribe(&http, &loopback.endpoint).await?;
    assert_eq!(webhook.verification_count(), 1);
    assert!(fs::metadata(subscriptions.path())?.len() > 0);
    loopback.stop().await?;

    // Restart with the existing subscription and the same webhook receiver.
    let server = DotJobServer::new(
        CALLER,
        CONNECTOR,
        subscriptions.path().to_path_buf(),
        Arc::<DotJobWebhookFixture>::clone(&webhook),
    )?;
    let loopback = DotJobLoopbackServer::start(server).await?;
    let endpoint = &loopback.endpoint;
    let client = DotJobClient::new(endpoint, CALLER)?;

    let prompt = format!("Echo this nonce exactly: {NONCE}");
    let submitted: JobStatus = run_cli(endpoint, &["submit"], Some(&prompt)).await?;
    assert_eq!(submitted.phase, JobPhase::Queued);
    let id = submitted.id;

    let event = timeout(Duration::from_secs(5), events.recv())
        .await?
        .expect("the submitted job emitted an event");
    let event_body = event.verify(&subscription_id)?;
    assert_eq!(event_body.data.job_id, id);
    assert!(!String::from_utf8_lossy(&event.body).contains(NONCE));

    assert_claim_denied(&http, endpoint, &id).await?;
    let claim_id =
        run_connector_work(&http, endpoint, &client, &event_body.data.job_id, &prompt).await?;
    replay_event(&http, endpoint, &event, &claim_id).await?;
    verify_result(&http, endpoint, &client, id).await?;
    verify_unsubscribe(&http, endpoint).await?;

    assert_eq!(webhook.verification_count(), 1);
    loopback.stop().await?;
    Ok(())
}
