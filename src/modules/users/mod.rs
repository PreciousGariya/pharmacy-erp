//! User identities and their membership in tenants. One identity may belong to several tenants.
pub mod handlers;

use laravel::auth::{Authenticatable, RememberToken, TwoFactorCredentials};
use laravel::crypt::Encrypted;
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[serde(skip)]
    pub two_factor: Option<Encrypted<TwoFactorCredentials>>,
    /// Runs the service (ADR-008). It opens no tenant.
    #[serde(skip)]
    pub platform_admin: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Self::new(&user.email).with_name(&user.name)
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
            platform_admin: false,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MembershipStatus {
    Active,
    Disabled,
}

#[model]
pub struct TenantMembership {
    pub id: i64,
    #[serde(skip)]
    pub tenant_id: i64,
    pub user_id: i64,
    /// The name this tenant gave the member. Showing the identity's own name would reveal that
    /// someone already had an account elsewhere.
    pub name: String,
    pub status: MembershipStatus,
    /// When the access ends by itself, such as for support.
    pub expires_at: Option<Timestamp>,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,
}

/// Returns the user with this email address, and whether it's new. A new user has a random
/// password nobody knows, so they must set one through a password reset link.
pub async fn find_or_create(name: &str, email: &str) -> laravel::Result<(User, bool)> {
    if let Some(user) = User::query().filter(User::email.eq(email)).first().await? {
        return Ok((user, false));
    }

    let password = laravel::str::random(40);
    let user = create!(User {
        name,
        email,
        password: password.as_str(),
        platform_admin: false,
    })
    .await?;

    Ok((user, true))
}

pub async fn add_member(tenant_id: i64, user: &User, name: &str) -> laravel::Result<TenantMembership> {
    create!(TenantMembership {
        tenant_id,
        user_id: user.id,
        name,
        status: MembershipStatus::Active,
    })
    .await
}
