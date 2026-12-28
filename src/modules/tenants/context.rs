use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;
use laravel::db;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::modules::audit;
use crate::modules::rbac::Permission;
use crate::modules::users::User;

const TENANT: &str = "tenant_id";
const BRANCH: &str = "branch_id";

/// The signed-in user's place in a tenant, loaded from the database for each request. Handlers have
/// no other source of a tenant ID, so a route without this argument can't reach tenant data.
#[derive(Clone, Debug)]
pub struct Tenancy {
    pub user_id: i64,
    pub tenant_id: i64,
    pub membership_id: i64,
    pub timezone: String,
    /// The active branches the member has a role in, by code.
    branches: Vec<i64>,
    selected_branch: Option<i64>,
    grants: Vec<Grant>,
}

#[derive(Clone, Debug)]
struct Grant {
    permission: Permission,
    /// `None` grants it in every branch.
    branch_id: Option<i64>,
}

impl Tenancy {
    /// Loads the user's membership in `tenant_id`, or in their first active tenant without one.
    /// Returns `None` when the user has no active membership in an active tenant.
    pub async fn load(user_id: i64, tenant_id: Option<i64>, branch_id: Option<i64>) -> laravel::Result<Option<Self>> {
        let now = laravel::now();
        let found = db::query!(
            "SELECT m.id, m.tenant_id, t.timezone FROM tenant_memberships m
             JOIN tenants t ON t.id = m.tenant_id
             WHERE m.user_id = {user_id} AND m.status = 'active' AND t.status = 'active'
               AND (m.expires_at IS NULL OR m.expires_at > {now})
               AND ({tenant_id} IS NULL OR m.tenant_id = {tenant_id})
             ORDER BY m.id LIMIT 1"
        )
        .select_one_as::<(i64, i64, String)>()
        .await?;
        let Some((membership_id, tenant_id, timezone)) = found else {
            return Ok(None);
        };

        let grants = db::query!(
            "SELECT rp.permission, ur.branch_id FROM user_roles ur
             JOIN role_permissions rp ON rp.tenant_id = ur.tenant_id AND rp.role_id = ur.role_id
             WHERE ur.tenant_id = {tenant_id} AND ur.membership_id = {membership_id}"
        )
        .select_as::<(String, Option<i64>)>()
        .await?
        .into_iter()
        .filter_map(|(key, branch_id)| {
            Some(Grant {
                permission: Permission::from_key(&key)?,
                branch_id,
            })
        })
        .collect();

        let branches = db::query!(
            "SELECT b.id FROM branches b
             WHERE b.tenant_id = {tenant_id} AND b.status = 'active' AND EXISTS (
                 SELECT 1 FROM user_roles ur
                 WHERE ur.tenant_id = b.tenant_id AND ur.membership_id = {membership_id}
                   AND (ur.branch_id IS NULL OR ur.branch_id = b.id)
             )
             ORDER BY b.code"
        )
        .select_as::<i64>()
        .await?;

        Ok(Some(Self {
            user_id,
            tenant_id,
            membership_id,
            timezone,
            selected_branch: branch_id
                .filter(|id| branches.contains(id))
                .or_else(|| branches.first().copied()),
            branches,
            grants,
        }))
    }

    /// The active branches this member may work in.
    pub fn branches(&self) -> &[i64] {
        &self.branches
    }

    /// The branch the member is working in, or `None` when they have no active branch.
    pub fn branch(&self) -> Option<i64> {
        self.selected_branch
    }

    /// Whether the permission is granted for the whole tenant.
    pub fn can(&self, permission: Permission) -> bool {
        self.grants
            .iter()
            .any(|grant| grant.permission == permission && grant.branch_id.is_none())
    }

    /// Whether the permission is granted in an active branch.
    pub fn can_in(&self, permission: Permission, branch_id: i64) -> bool {
        self.branches.contains(&branch_id)
            && self
                .grants
                .iter()
                .any(|grant| grant.permission == permission && grant.branch_id.is_none_or(|id| id == branch_id))
    }

    /// Fails with a 403 unless the permission is granted for the whole tenant.
    pub fn require(&self, permission: Permission) -> laravel::Result<()> {
        laravel::abort_unless(self.can(permission), 403)
    }

    /// Fails with a 404 for a branch the member can't see, and a 403 without the permission there.
    pub fn require_in(&self, permission: Permission, branch_id: i64) -> laravel::Result<()> {
        laravel::abort_unless(self.branches.contains(&branch_id), 404)?;
        laravel::abort_unless(self.can_in(permission, branch_id), 403)
    }

    /// The selected branch, or a 403 without one or without the permission in it.
    pub fn here(&self, permission: Permission) -> laravel::Result<i64> {
        let branch_id = self.branch().or_abort(403)?;
        self.require_in(permission, branch_id)?;

        Ok(branch_id)
    }

    /// Like [`here`](Self::here), for an action that several permissions allow.
    pub fn here_any(&self, permissions: &[Permission]) -> laravel::Result<i64> {
        let branch_id = self.branch().or_abort(403)?;
        laravel::abort_unless(
            permissions.iter().any(|&permission| self.can_in(permission, branch_id)),
            403,
        )?;

        Ok(branch_id)
    }

    /// Today's date where the tenant is.
    pub fn today(&self) -> laravel::Result<Date> {
        Ok(laravel::now().in_tz(&self.timezone)?.date())
    }

    /// When the first day begins and the last one ends, where the tenant is.
    pub fn bounds(&self, from: Date, to: Date) -> laravel::Result<(Timestamp, Timestamp)> {
        let begins = |day: Date| -> laravel::Result<Timestamp> { Ok(day.in_tz(&self.timezone)?.timestamp()) };

        Ok((begins(from)?, begins(to.tomorrow()?)?))
    }

    /// The permissions that apply to work in the selected branch, for the frontend to show and hide actions.
    pub fn permissions(&self) -> Vec<Permission> {
        Permission::VARIANTS
            .iter()
            .copied()
            .filter(|&permission| self.can(permission) || self.branch().is_some_and(|id| self.can_in(permission, id)))
            .collect()
    }

    /// The permissions held for the whole tenant.
    pub fn tenant_permissions(&self) -> Vec<Permission> {
        Permission::VARIANTS
            .iter()
            .copied()
            .filter(|&permission| self.can(permission))
            .collect()
    }

    /// An audit event by this user in this tenant.
    pub fn event(&self, action: &'static str) -> audit::Event {
        audit::Event::new(action, Some(self.tenant_id), Some(self.user_id))
    }
}

/// Remembers the tenant and branch to work in. The next request validates both again.
pub fn select(session: &Session, tenancy: &Tenancy) {
    session.put(TENANT, tenancy.tenant_id);
    session.put(BRANCH, tenancy.branch());
}

impl<S: Send + Sync> FromRequestParts<S> for Tenancy {
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> laravel::Result<Self> {
        optional(parts, state).await?.or_abort(403)
    }
}

impl<S: Send + Sync> laravel::axum::extract::OptionalFromRequestParts<S> for Tenancy {
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> laravel::Result<Option<Self>> {
        optional(parts, state).await
    }
}

async fn optional<S: Send + Sync>(parts: &mut Parts, state: &S) -> laravel::Result<Option<Tenancy>> {
    let Authenticated(user) = <Authenticated<User> as FromRequestParts<S>>::from_request_parts(parts, state).await?;
    let session = <Session as FromRequestParts<S>>::from_request_parts(parts, state)
        .await
        .ok();
    let chosen = |key| session.as_ref().and_then(|session| session.get::<i64>(key));

    // A chosen tenant that no longer admits the user is an error, not a silent move to another one...
    Tenancy::load(user.id, chosen(TENANT), chosen(BRANCH)).await
}
