use laravel::auth::Passwords;
use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use super::{MembershipStatus, TenantMembership, User, add_member, find_or_create};
use crate::modules::rbac::{self, Assignment, Permission};
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, saas};

#[derive(Serialize, db::FromRow)]
struct Member {
    id: i64,
    name: String,
    email: String,
    status: MembershipStatus,
    expires_at: Option<Timestamp>,
}

const PER_PAGE: i64 = 50;

#[laravel::query]
pub struct Page {
    /// Show members after this one.
    after: Option<i64>,
}

pub async fn index(tenancy: Tenancy, Query(page): Query<Page>) -> laravel::Result<Json<Value>> {
    tenancy.require(Permission::UsersManage)?;

    let (tenant_id, after, limit) = (tenancy.tenant_id, page.after.unwrap_or(0), PER_PAGE + 1);
    let mut members = db::query!(
        "SELECT m.id, m.name, u.email, m.status, m.expires_at FROM tenant_memberships m
         JOIN users u ON u.id = m.user_id
         WHERE m.tenant_id = {tenant_id} AND m.id > {after}
         ORDER BY m.id LIMIT {limit}"
    )
    .select_as::<Member>()
    .await?;
    let more = members.len() as i64 == limit;
    members.truncate(PER_PAGE as usize);
    let next = members.last().filter(|_| more).map(|member| member.id);

    let assignments = db::query!(
        "SELECT membership_id, role_id, branch_id FROM user_roles WHERE tenant_id = {tenant_id} ORDER BY id"
    )
    .select_as::<(i64, i64, Option<i64>)>()
    .await?;

    let data: Vec<_> = members
        .into_iter()
        .map(|member| {
            let roles: Vec<_> = assignments
                .iter()
                .filter(|(membership_id, ..)| *membership_id == member.id)
                .map(|&(_, role_id, branch_id)| Assignment { role_id, branch_id })
                .collect();
            json!({
                "id": member.id, "name": member.name, "email": member.email,
                "status": member.status, "roles": roles, "expires_at": member.expires_at,
            })
        })
        .collect();

    Ok(Json(json!({ "data": data, "next_after": next })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewMember {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    email: String,
    #[validate(max_items(50))]
    roles: Vec<Assignment>,
    /// The last day of access, such as for support.
    access_until: Option<Date>,
}

/// When access that lasts through this day ends.
fn end_of(tenancy: &Tenancy, last: Option<Date>) -> laravel::Result<Option<Timestamp>> {
    last.map(|day| Ok(tenancy.bounds(day, day)?.1)).transpose()
}

/// Adds a member. The answer is the same whether or not the address already had an account.
pub async fn store(
    tenancy: Tenancy,
    passwords: Passwords<User>,
    Valid(input): Valid<NewMember>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    tenancy.require(Permission::UsersManage)?;

    let expires_at = end_of(&tenancy, input.access_until)?;

    let (id, new) = db::transaction(async |_| {
        rbac::lock_tenant(tenancy.tenant_id).await?;
        let (user, new) = find_or_create(&input.name, &input.email).await?;
        let mut membership = match add_member(tenancy.tenant_id, &user, &input.name).await {
            Err(error) if db::is_unique_violation(&error) => invalid!(email => "This person is already a member."),
            other => other?,
        };
        update!(membership { expires_at }).await?;
        saas::check_limits(tenancy.tenant_id).await?;
        rbac::assign(tenancy.tenant_id, membership.id, &input.roles).await?;
        audit::record(
            tenancy
                .event("member.added")
                .target("membership", membership.id)
                .details(json!({ "roles": input.roles, "access_until": input.access_until })),
        )
        .await?;

        Ok((membership.id, new))
    })
    .await?;

    // The member exists either way, and can ask for another link on the sign-in page...
    if new && let Err(error) = passwords.send_reset_link(&input.email).await {
        tracing::error!(%error, membership.id = id, "The new member's password link wasn't sent");
    }

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditMember {
    #[validate(required, max_length(255))]
    name: Sometimes<String>,
    status: Sometimes<MembershipStatus>,
    #[validate(max_items(50))]
    roles: Sometimes<Vec<Assignment>>,
    access_until: Sometimes<Option<Date>>,
}

pub async fn update(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<EditMember>,
) -> laravel::Result<StatusCode> {
    tenancy.require(Permission::UsersManage)?;

    let tenant_id = tenancy.tenant_id;
    let (name, status, roles) = (input.name.present(), input.status.present(), input.roles.present());
    db::transaction(async |_| {
        rbac::lock_tenant(tenant_id).await?;

        let mut membership = TenantMembership::query()
            .filter(TenantMembership::tenant_id.eq(tenant_id) & TenantMembership::id.eq(id))
            .first_or_fail()
            .await?;
        let was_counted = membership.status == MembershipStatus::Active && membership.expires_at.is_none();
        if let Some(name) = &name {
            update!(membership { name: name.as_str() }).await?;
        }
        if let Some(status) = status {
            update!(membership { status }).await?;
        }
        if let Some(last) = input.access_until.present() {
            let expires_at = end_of(&tenancy, *last)?;
            update!(membership { expires_at }).await?;
        }
        if !was_counted && membership.status == MembershipStatus::Active && membership.expires_at.is_none() {
            saas::check_limits(tenant_id).await?;
        }
        if let Some(roles) = &roles {
            rbac::assign(tenant_id, id, roles).await?;
        }
        rbac::ensure_manager_remains(tenant_id).await?;

        audit::record(tenancy.event("member.updated").target("membership", id).details(json!({
            "status": status, "roles": &roles, "access_until": input.access_until.present(),
        })))
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}
