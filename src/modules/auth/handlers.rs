use laravel::auth::{Auth, Passwords};
use laravel::db;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::session::Session;
use serde::Serialize;
use serde_json::{Value, json};

use crate::modules::audit;
use crate::modules::branches::Branch;
use crate::modules::tenants::{self, Tenancy, Tenant, company};
use crate::modules::users::User;

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
}

/// Answers `{"two_factor": true}` instead of a 204 when the user must still enter a code.
pub async fn login(auth: Auth<User>, form: Valid<Login>) -> laravel::Result<StatusCode> {
    let attempt = auth.attempt(&form.email, &form.password).await;

    match attempt {
        Ok(user) => record("auth.signed_in", user.id).await?,
        Err(error) => {
            // Throttled attempts aren't recorded, so guessing can't flood the trail...
            if error.status() == StatusCode::UNPROCESSABLE_ENTITY
                && let Some(user) = User::query().filter(User::email.eq(&form.email)).first().await?
            {
                record("auth.sign_in_failed", user.id).await?;
            }

            return Err(error);
        }
    }

    Ok(StatusCode::NO_CONTENT)
}

pub async fn logout(auth: Auth<User>, Authenticated(user): Authenticated<User>) -> laravel::Result<StatusCode> {
    record("auth.signed_out", user.id).await?;
    auth.logout().await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Records an event about an identity in the user's first active tenant.
pub(super) async fn record(action: &'static str, user_id: i64) -> laravel::Result<()> {
    let tenant_id = Tenancy::load(user_id, None, None)
        .await?
        .map(|tenancy| tenancy.tenant_id);

    audit::record(audit::Event::new(action, tenant_id, Some(user_id)).target("user", user_id)).await
}

#[laravel::input]
#[validate(anyone)]
pub struct ForgotPassword {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
}

/// Answers the same whether or not the address has an account.
pub async fn forgot_password(
    passwords: Passwords<User>,
    Valid(form): Valid<ForgotPassword>,
) -> laravel::Result<StatusCode> {
    passwords.send_reset_link(&form.email).await?;

    Ok(StatusCode::NO_CONTENT)
}

#[laravel::input]
#[validate(anyone)]
pub struct ResetPassword {
    #[validate(required)]
    token: String,
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required, password(min = 12), confirmed)]
    password: Password,
}

pub async fn reset_password(
    passwords: Passwords<User>,
    Valid(form): Valid<ResetPassword>,
) -> laravel::Result<StatusCode> {
    let user = passwords.reset(&form.email, &form.token, &form.password).await?;
    record("auth.password_reset", user.id).await?;

    Ok(StatusCode::NO_CONTENT)
}

/// The address that emailed reset links open. The web server sends it to the Vue app, so this
/// handler only gives the framework a URL to build.
#[laravel::auth::page(reset_password)]
pub async fn reset_page() -> laravel::Result<StatusCode> {
    laravel::abort!(404)
}

#[derive(Serialize, db::FromRow)]
struct TenantChoice {
    id: i64,
    name: String,
}

pub async fn me(Authenticated(user): Authenticated<User>, tenancy: Option<Tenancy>) -> laravel::Result<Json<Value>> {
    let (user_id, now) = (user.id, laravel::now());
    let tenants = db::query!(
        "SELECT t.id, t.name FROM tenants t
         JOIN tenant_memberships m ON m.tenant_id = t.id
         WHERE m.user_id = {user_id} AND m.status = 'active' AND t.status = 'active'
           AND (m.expires_at IS NULL OR m.expires_at > {now})
         ORDER BY t.name"
    )
    .select_as::<TenantChoice>()
    .await?;

    let context = match tenancy {
        Some(tenancy) => {
            let branches = Branch::query()
                .filter(Branch::tenant_id.eq(tenancy.tenant_id) & Branch::id.is_in(tenancy.branches()))
                .order_by(Branch::code)
                .get()
                .await?;
            json!({
                "tenant": Tenant::find_or_fail(tenancy.tenant_id).await?,
                "logo_id": company::find(tenancy.tenant_id).await?.logo_id,
                "branches": branches,
                "branch_id": tenancy.branch(),
                "permissions": tenancy.permissions(),
                "tenant_permissions": tenancy.tenant_permissions(),
            })
        }
        None => Value::Null,
    };

    Ok(Json(json!({
        "user": { "id": user.id, "name": user.name, "email": user.email, "two_factor": user.has_two_factor(),
            "platform_admin": user.platform_admin },
        "tenants": tenants,
        "context": context,
    })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ChooseContext {
    tenant_id: i64,
    branch_id: Option<i64>,
}

/// Chooses the tenant and branch to work in, from those the user belongs to.
pub async fn choose_context(
    Authenticated(user): Authenticated<User>,
    session: Session,
    Valid(input): Valid<ChooseContext>,
) -> laravel::Result<StatusCode> {
    let tenancy = Tenancy::load(user.id, Some(input.tenant_id), input.branch_id)
        .await?
        .or_abort(404)?;
    laravel::abort_if(input.branch_id.is_some() && tenancy.branch() != input.branch_id, 404)?;

    tenants::select(&session, &tenancy);

    Ok(StatusCode::NO_CONTENT)
}
