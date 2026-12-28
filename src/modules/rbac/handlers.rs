use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use super::{Permission, Role, ensure_manager_remains, lock_tenant, set_permissions};
use crate::modules::audit;
use crate::modules::tenants::Tenancy;

#[derive(Serialize)]
struct RoleDetail {
    #[serde(flatten)]
    role: Role,
    permissions: Vec<Permission>,
}

pub async fn index(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    tenancy.require(Permission::UsersManage)?;

    let tenant_id = tenancy.tenant_id;
    let grants =
        db::query!("SELECT role_id, permission FROM role_permissions WHERE tenant_id = {tenant_id} ORDER BY id")
            .select_as::<(i64, String)>()
            .await?;

    let roles: Vec<_> = Role::query()
        .filter(Role::tenant_id.eq(tenant_id))
        .order_by(Role::name)
        .get()
        .await?
        .into_iter()
        .map(|role| RoleDetail {
            permissions: grants
                .iter()
                .filter(|(role_id, _)| *role_id == role.id)
                .filter_map(|(_, key)| Permission::from_key(key))
                .collect(),
            role,
        })
        .collect();

    Ok(Json(json!({ "data": roles, "permissions": Permission::VARIANTS })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewRole {
    #[validate(required, max_length(100))]
    name: String,
    #[validate(max_items(100))]
    permissions: Vec<Permission>,
}

pub async fn store(tenancy: Tenancy, Valid(input): Valid<NewRole>) -> laravel::Result<(StatusCode, Json<Value>)> {
    tenancy.require(Permission::UsersManage)?;

    let tenant_id = tenancy.tenant_id;
    let role = db::transaction(async |_| {
        let role = duplicate_name(
            create!(Role {
                tenant_id,
                name: &input.name,
                locked: false
            })
            .await,
        )?;
        set_permissions(&role, &input.permissions).await?;
        audit::record(tenancy.event("role.created").target("role", role.id).details(json!({
            "name": role.name, "permissions": input.permissions,
        })))
        .await?;

        Ok(role)
    })
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(json!({ "data": RoleDetail { role, permissions: input.permissions } })),
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditRole {
    #[validate(required, max_length(100))]
    name: Sometimes<String>,
    #[validate(max_items(100))]
    permissions: Sometimes<Vec<Permission>>,
}

pub async fn update(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<EditRole>,
) -> laravel::Result<StatusCode> {
    tenancy.require(Permission::UsersManage)?;

    let tenant_id = tenancy.tenant_id;
    let (name, permissions) = (input.name.present(), input.permissions.present());
    db::transaction(async |_| {
        lock_tenant(tenant_id).await?;

        let mut role = Role::query()
            .filter(Role::tenant_id.eq(tenant_id) & Role::id.eq(id))
            .first_or_fail()
            .await?;
        laravel::abort_if(role.locked, 409)?;

        if let Some(name) = &name {
            duplicate_name(update!(role { name: name.as_str() }).await)?;
        }
        if let Some(permissions) = &permissions {
            set_permissions(&role, permissions).await?;
        }
        ensure_manager_remains(tenant_id).await?;

        audit::record(tenancy.event("role.updated").target("role", id).details(json!({
            "name": &name, "permissions": &permissions,
        })))
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

fn duplicate_name<T>(result: laravel::Result<T>) -> laravel::Result<T> {
    match result {
        Err(error) if db::is_unique_violation(&error) => invalid!(name => "A role with this name already exists."),
        other => other,
    }
}
