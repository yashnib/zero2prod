//! main.rs

use std::fmt::{Debug, Display};
use env_logger::Env;
use secrecy::ExposeSecret;
use sqlx::PgPool;
use std::net::TcpListener;
use tokio::task::JoinError;
use tracing::Subscriber;
use tracing::subscriber::set_global_default;
use tracing_bunyan_formatter::{BunyanFormattingLayer, JsonStorageLayer};
use tracing_log::LogTracer;
use tracing_subscriber::{EnvFilter, Registry, layer::SubscriberExt};
use zero2prod::configuration::{EmailClientSettings, get_configuration};
use zero2prod::email_client::EmailClient;
use zero2prod::startup::Application;
use zero2prod::telemetry::{get_subscriber, init_subscriber};
use zero2prod::issue_delivery_worker::run_worker_until_stopped;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // We are falling back to printing all logs at info-level or above
    // if the RUST_LOG environment variable has not been set.
    let subscriber = get_subscriber("zero2prod".into(), "info".into(), std::io::stdout);
    init_subscriber(subscriber);

    let configuration = get_configuration().expect("Failed to read configuration.");
    let application = Application::build(configuration.clone()).await?;
    let application_task = tokio::spawn(application.run_until_stopped());
    let worker_task = tokio::spawn(run_worker_until_stopped(configuration));
    tokio::select! {
        o = application_task => report_exit("API", o),
        o = worker_task => report_exit("Background worker", o),
    }
    Ok(())
}

fn report_exit(
    task_name: &str,
    outcome: Result<Result<(), impl Debug + Display>, JoinError>,
) {
    match outcome {
        Ok(Ok(())) => {
            tracing::info!("{} has exited", task_name);
        }
        Ok(Err(e)) => {
            tracing::error!(
                error.cause_chain = ?e,
                error.message = %e,
                "{} failed",
                task_name
            )
        }

        Err(e) => {
            tracing::error!(
            error.cause_chain = ?e,
            error.message = %e,
            "{}' task failed to complete",
            task_name
            )
        }
    }
}