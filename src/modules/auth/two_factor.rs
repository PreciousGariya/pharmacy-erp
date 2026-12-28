//! The second sign-in step: a code from an authenticator app, or a recovery code.
use laravel::auth::{Auth, TwoFactor};
use laravel::hash::Password;
use laravel::prelude::*;
use serde_json::{Value, json};

use super::handlers::record;
use crate::modules::users::User;

#[laravel::input]
#[validate(anyone)]
pub struct Challenge {
    #[validate(required)]
    code: Password,
}

pub async fn challenge(two_factor: TwoFactor<User>, Valid(form): Valid<Challenge>) -> laravel::Result<StatusCode> {
    let waiting = two_factor.challenged_user().await?;

    match two_factor.challenge(&form.code).await {
        Ok(user) => record("auth.signed_in", user.id).await?,
        Err(error) => {
            if error.status() == StatusCode::UNPROCESSABLE_ENTITY
                && let Some(user) = waiting
            {
                record("auth.two_factor_failed", user.id).await?;
            }

            return Err(error);
        }
    }

    Ok(StatusCode::NO_CONTENT)
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmPassword {
    #[validate(required)]
    password: Password,
}

/// Opens the routes behind `RequirePassword` for a while.
pub async fn confirm_password(auth: Auth<User>, Valid(form): Valid<ConfirmPassword>) -> laravel::Result<StatusCode> {
    auth.confirm_password(&form.password).await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    two_factor: TwoFactor<User>,
) -> laravel::Result<Json<Value>> {
    let setup = match two_factor.pending()? {
        Some(setup) => json!({ "qr_code_svg": setup.qr_code_svg()?, "key": setup.secret() }),
        None => Value::Null,
    };
    let recovery_codes = user.two_factor.as_ref().map(|credentials| credentials.recovery_codes());

    Ok(Json(json!({
        "enabled": user.has_two_factor(),
        "setup": setup,
        "recovery_codes": recovery_codes,
    })))
}

pub async fn enable(two_factor: TwoFactor<User>) -> laravel::Result<StatusCode> {
    two_factor.enable().await?;

    Ok(StatusCode::NO_CONTENT)
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmSetup {
    #[validate(required)]
    code: Password,
}

pub async fn confirm(
    Authenticated(user): Authenticated<User>,
    two_factor: TwoFactor<User>,
    Valid(form): Valid<ConfirmSetup>,
) -> laravel::Result<StatusCode> {
    two_factor.confirm(&form.code).await?;
    record("auth.two_factor_enabled", user.id).await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn regenerate_recovery_codes(
    Authenticated(user): Authenticated<User>,
    two_factor: TwoFactor<User>,
) -> laravel::Result<StatusCode> {
    two_factor.regenerate_recovery_codes().await?;
    record("auth.recovery_codes_replaced", user.id).await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn disable(
    Authenticated(user): Authenticated<User>,
    two_factor: TwoFactor<User>,
) -> laravel::Result<StatusCode> {
    two_factor.disable().await?;
    if user.has_two_factor() {
        record("auth.two_factor_disabled", user.id).await?;
    }

    Ok(StatusCode::NO_CONTENT)
}

/// The challenge page belongs to the Vue app, like `reset_page`. The framework needs its URL.
#[laravel::auth::page(two_factor_challenge)]
pub async fn challenge_page() -> laravel::Result<StatusCode> {
    laravel::abort!(404)
}
