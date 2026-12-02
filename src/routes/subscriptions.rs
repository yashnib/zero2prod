use crate::domain::new_subscriber::NewSubscriber;
use crate::domain::subscriber_email::SubscriberEmail;
use crate::domain::subscriber_name::SubscriberName;
use crate::email_client::EmailClient;
use crate::routes::error_chain_fmt;
use crate::startup::ApplicationBaseUrl;
use actix_web::http::StatusCode;
use actix_web::{Error, HttpResponse, ResponseError, web};
use anyhow::Context;
use askama::Template;
use chrono::Utc;
use rand;
use rand::distributions::Alphanumeric;
use rand::{Rng, thread_rng};
use serde::Deserialize;
use serde::de::EnumAccess;
use sqlx::PgPool;
use sqlx::{Executor, Postgres, Transaction};
use std::fmt::{Debug, Display, Formatter};
use tracing::Instrument;
use tracing::callsite::register;
use uuid::Uuid;

#[derive(Debug)]
struct StoreTokenError(sqlx::Error);

impl ResponseError for StoreTokenError {}
impl Display for StoreTokenError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "A database error was encountered while trying to store a subscription token",
        )
    }
}
impl std::error::Error for StoreTokenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}
#[derive(thiserror::Error)]
pub enum SubscribeError {
    #[error("{0}")]
    ValidationError(String),
    #[error(transparent)]
    UnexpectedError(#[from] anyhow::Error),
}

impl std::fmt::Debug for SubscribeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        error_chain_fmt(self, f)
    }
}
impl ResponseError for SubscribeError {
    fn status_code(&self) -> StatusCode {
        match self {
            SubscribeError::ValidationError(_) => StatusCode::BAD_REQUEST,
            SubscribeError::UnexpectedError(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

#[derive(serde::Deserialize)]
pub struct FormData {
    email: String,
    name: String,
}
impl TryFrom<FormData> for NewSubscriber {
    type Error = String;
    fn try_from(form: FormData) -> Result<Self, Self::Error> {
        let name = SubscriberName::parse(form.name)?;
        let email = SubscriberEmail::parse(form.email)?;
        Ok(Self { email, name })
    }
}

#[tracing::instrument(
    name = "Adding a new subscriber",
    skip(form, pool, email_client, base_url),
    fields(
        subscriber_email = %form.email,
        subscriber_name = %form.name
)
)]
pub async fn subscribe(
    form: web::Form<FormData>,
    pool: web::Data<PgPool>,
    email_client: web::Data<EmailClient>,
    base_url: web::Data<ApplicationBaseUrl>,
) -> Result<HttpResponse, SubscribeError> {
    let mut transaction = pool
        .begin()
        .await
        .context("Failed to acquire a Postgres connection from the pool")?;

    let new_subscriber = form
        .into_inner()
        .try_into()
        .map_err(|e| SubscribeError::ValidationError(e))?;

    let subscriber_id = insert_subscriber(&mut transaction, &new_subscriber)
        .await
        .context("Failed to insert new subscriber in the database.")?;

    let subscription_token = generate_subscription_token();
    store_token(&mut transaction, subscriber_id, &subscription_token)
        .await
        .context("Failed to store the confirmation token for a new subscriber.")?;

    send_confirmation_email(
        &email_client,
        new_subscriber,
        &base_url.0,
        &subscription_token,
    )
    .await
    .context("Failed to send a confirmation email.")?;

    transaction
        .commit()
        .await
        .context("Failed to commit SQL transaction to store a new subscriber.")?;

    Ok(HttpResponse::Ok().finish())
}

pub async fn send_confirmation_email(
    email_client: &EmailClient,
    new_subscriber: NewSubscriber,
    base_url: &str,
    subscription_token: &str,
) -> Result<(), SubscribeError> {
    let confirmation_link = format!(
        "{}/subscriptions/confirm?subscription_token={}",
        base_url, subscription_token
    );
    let template_data = ConfirmationEmailTemplate {
        subscriber_name: new_subscriber.name.as_ref(),
        confirmation_link: &confirmation_link,
    };
    let html_body = template_data
        .render_html()
        .context("Failed to render the HTML confirmation email template.")?;
    let plain_body = template_data
        .render_text()
        .context("Failed to render the plain-text confirmation email template.")?;

    email_client
        .send_email(&new_subscriber.email, "Welcome", &html_body, &plain_body)
        .await
        .context("Failed to send the confirmation email.")?;
    Ok(())
}

#[derive(Template)]
#[template(path = "confirmation.html")]
struct ConfirmationHtmlTemplate<'a> {
    subscriber_name: &'a str,
    confirmation_link: &'a str,
}

#[derive(Template)]
#[template(path = "confirmation.txt", escape = "none")]
struct ConfirmationTextTemplate<'a> {
    subscriber_name: &'a str,
    confirmation_link: &'a str,
}

struct ConfirmationEmailTemplate<'a> {
    subscriber_name: &'a str,
    confirmation_link: &'a str,
}

impl ConfirmationEmailTemplate<'_> {
    fn render_html(&self) -> Result<String, askama::Error> {
        ConfirmationHtmlTemplate {
            subscriber_name: self.subscriber_name,
            confirmation_link: self.confirmation_link,
        }
        .render()
    }

    fn render_text(&self) -> Result<String, askama::Error> {
        ConfirmationTextTemplate {
            subscriber_name: self.subscriber_name,
            confirmation_link: self.confirmation_link,
        }
        .render()
    }
}

#[tracing::instrument(
    name = "Saving new subscriber details in the database",
    skip(new_subscriber, transaction)
)]
pub async fn insert_subscriber(
    transaction: &mut Transaction<'_, Postgres>,
    new_subscriber: &NewSubscriber,
) -> Result<Uuid, sqlx::Error> {
    let subscriber_id = Uuid::new_v4();

    let query = sqlx::query!(
        r#"
    INSERT INTO subscriptions (id, email, name, subscribed_at, status)
    VALUES ($1, $2, $3, $4, 'pending_confirmation')
    ON CONFLICT (email) DO UPDATE
    SET name = EXCLUDED.name,
        subscribed_at = EXCLUDED.subscribed_at
    RETURNING id
    "#,
        subscriber_id,
        new_subscriber.email.as_ref(),
        new_subscriber.name.as_ref(),
        Utc::now()
    );

    let row = query.fetch_one(&mut **transaction).await?;
    Ok(row.id)
}

fn generate_subscription_token() -> String {
    let mut rng = thread_rng();
    std::iter::repeat_with(|| rng.sample(Alphanumeric))
        .map(char::from)
        .take(25)
        .collect()
}

#[tracing::instrument(
    name = "Store subscription token in the database",
    skip(subscription_token, transaction)
)]
async fn store_token(
    transaction: &mut Transaction<'_, Postgres>,
    subscriber_id: Uuid,
    subscription_token: &str,
) -> Result<(), StoreTokenError> {
    sqlx::query(
        r#"
    INSERT INTO subscription_tokens (subscription_token, subscriber_id)
    VALUES ($1, $2)
    ON CONFLICT (subscriber_id) DO UPDATE
        SET subscription_token = EXCLUDED.subscription_token
    "#,
    )
    .bind(subscription_token)
    .bind(subscriber_id)
    .execute(&mut **transaction)
    .await
    .map_err(StoreTokenError)?;
    Ok(())
}
