use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde_json::{Value, json};

use super::{Location, LocationStatus, Storage};
use crate::modules::audit;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;

pub async fn index(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    let branch_id = tenancy.here(Permission::InventoryView)?;
    let locations = Location::query()
        .filter(Location::tenant_id.eq(tenancy.tenant_id) & Location::branch_id.eq(branch_id))
        .order_by(Location::code)
        .get()
        .await?;

    Ok(Json(json!({ "data": locations })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewLocation {
    #[transform(uppercase)]
    #[validate(required, max_length(20), alpha_dash)]
    code: String,
    #[validate(required, max_length(255))]
    name: String,
    storage: Storage,
}

pub async fn store(tenancy: Tenancy, Valid(input): Valid<NewLocation>) -> laravel::Result<(StatusCode, Json<Value>)> {
    let branch_id = tenancy.here(Permission::InventoryApprove)?;

    let location = db::transaction(async |_| {
        let location = match super::create(tenancy.tenant_id, branch_id, &input.code, &input.name, input.storage).await
        {
            Err(error) if db::is_unique_violation(&error) => {
                invalid!(code => "This branch already has a location with this code.")
            }
            other => other?,
        };
        audit::record(
            tenancy
                .event("location.created")
                .branch(branch_id)
                .target("location", location.id)
                .details(json!(location)),
        )
        .await?;

        Ok(location)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": location }))))
}

#[laravel::input(fills = Location)]
#[validate(authenticated)]
pub struct EditLocation {
    #[validate(required, max_length(255))]
    name: Sometimes<String>,
    storage: Sometimes<Storage>,
    status: Sometimes<LocationStatus>,
}

pub async fn update(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<EditLocation>,
) -> laravel::Result<Json<Value>> {
    let branch_id = tenancy.here(Permission::InventoryApprove)?;

    let location = db::transaction(async |_| {
        let mut location = Location::query()
            .filter(Location::tenant_id.eq(tenancy.tenant_id) & Location::branch_id.eq(branch_id) & Location::id.eq(id))
            .lock_for_update()
            .first_or_fail()
            .await?;
        let before = json!(location);
        update!(location { ..input }).await?;
        audit::record(
            tenancy
                .event("location.updated")
                .branch(branch_id)
                .target("location", id)
                .details(json!({ "before": before, "after": location })),
        )
        .await?;

        Ok(location)
    })
    .await?;

    Ok(Json(json!({ "data": location })))
}
