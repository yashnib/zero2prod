use crate::telemetry::spawn_blocking_with_tracing;
use anyhow::Context;
use argon2::{Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version};
use argon2::password_hash::SaltString;
use secrecy::{ExposeSecret, Secret};
use sqlx::PgPool;
mod middleware;
pub use middleware::{
    change_password, validate_credentials,
    AuthError, Credentials
};
pub use middleware::reject_anonymous_users;

pub use middleware::UserId;
