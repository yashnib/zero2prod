use actix_web::{HttpResponse, web};
use sqlx::PgPool;
use sqlx::Row;
use uuid::Uuid;

#[derive(serde::Deserialize)]
#[serde(try_from = "String")]
pub struct SubscriptionToken(String);
#[derive(serde::Deserialize)]
pub struct Parameters {
    subscription_token: SubscriptionToken,
}

impl SubscriptionToken {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SubscriptionToken {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() == 25 && value.bytes().all(|b| b.is_ascii_alphanumeric()) {
            Ok(Self(value))
        } else {
            Err("invalid subscription token")
        }
    }
}
#[tracing::instrument(name = "Confirm a pending subscriber", skip(parameters))]
pub async fn confirm(parameters: web::Query<Parameters>, pool: web::Data<PgPool>) -> HttpResponse {
    let id =
        match get_subscriber_id_from_token(&pool, &parameters.subscription_token.as_str()).await {
            Ok(id) => id,
            Err(_) => return HttpResponse::InternalServerError().finish(),
        };
    match id {
        None => HttpResponse::Unauthorized().finish(),
        Some(subscriber_id) => {
            if confirm_subscriber(&pool, subscriber_id).await.is_err() {
                return HttpResponse::InternalServerError().finish();
            }
            HttpResponse::Ok().finish()
        }
    }
}

async fn confirm_subscriber(pool: &PgPool, subscriber_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
    UPDATE subscriptions
    SET status = 'confirmed'
    WHERE id = $1
    "#,
        subscriber_id,
    )
    .execute(pool)
    .await
    .map_err(|e| {
        tracing::error!("Failed to execute query: {:?}", e);
        e
    })?;
    Ok(())
}

async fn get_subscriber_id_from_token(
    pool: &PgPool,
    subscription_token: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    let result = sqlx::query(
        r#"
    SELECT subscriber_id FROM subscription_tokens
    WHERE subscription_token = $1
    "#,
    )
    .bind(subscription_token)
    .fetch_optional(pool)
    .await
    .map_err(|e| {
        tracing::error!("Failed to execute query: {:?}", e);
        e
    })?;
    Ok(result.map(|row| row.get::<Uuid, _>("subscriber_id")))
}
