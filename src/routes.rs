mod home;
pub use home::*;

mod login;
pub use login::*;

mod admin;
pub use admin::*;

mod health_check;

mod subscriptions;
mod subscriptions_confirm;

pub use health_check::health_check;
pub use subscriptions::subscribe;
pub use subscriptions_confirm::confirm;

pub(crate) fn error_chain_fmt(
    error: &impl std::error::Error,
    formatter: &mut std::fmt::Formatter<'_>,
) -> std::fmt::Result {
    writeln!(formatter, "{}\n", error)?;
    let mut source = error.source();
    while let Some(cause) = source {
        writeln!(formatter, "Caused by:\n\t{}", cause)?;
        source = cause.source();
    }
    Ok(())
}