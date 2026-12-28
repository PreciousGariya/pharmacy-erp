//! Commands that a client may send again, such as a checkout after a lost answer.
use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;
use laravel::db;
use laravel::prelude::*;
use serde::Serialize;

use crate::modules::tenants::Tenancy;

/// The `Idempotency-Key` header: a new random value for each new command, repeated when resending it.
pub struct IdempotencyKey(String);

impl<S: Send + Sync> FromRequestParts<S> for IdempotencyKey {
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> laravel::Result<Self> {
        let key = parts
            .headers
            .get("idempotency-key")
            .and_then(|value| value.to_str().ok())
            .filter(|key| (8..=100).contains(&key.len()));

        match key {
            Some(key) => Ok(Self(key.to_owned())),
            None => laravel::abort!(400, "Send an Idempotency-Key header of 8 to 100 characters."),
        }
    }
}

/// Runs `work` once per key, in one transaction, and returns the ID it made. The same request sent
/// again gets the first one's ID. A different request with the same key is a 409.
pub async fn once(
    tenancy: &Tenancy,
    operation: &'static str,
    IdempotencyKey(key): &IdempotencyKey,
    request: &impl Serialize,
    work: impl Future<Output = laravel::Result<i64>> + Send,
) -> laravel::Result<i64> {
    let (tenant_id, user_id) = (tenancy.tenant_id, tenancy.user_id);
    let request = serde_json::to_string(request)?;

    db::transaction(async |_| {
        let now = laravel::now();
        // A second request with the key waits here until the first one ends...
        let claimed = db::query!(
            "INSERT INTO idempotency_keys (tenant_id, user_id, operation, `key`, request_hash, created_at)
             VALUES ({tenant_id}, {user_id}, {operation}, {key}, SHA2({request}, 256), {now})"
        )
        .insert()
        .await;
        match claimed {
            Err(error) if db::is_unique_violation(&error) => {
                let (same, result) = db::query!(
                    "SELECT request_hash = SHA2({request}, 256), result_id FROM idempotency_keys
                     WHERE tenant_id = {tenant_id} AND user_id = {user_id} AND operation = {operation}
                       AND `key` = {key} FOR SHARE"
                )
                .select_one_as::<(bool, Option<i64>)>()
                .await?
                .or_abort(409)?;
                if !same {
                    laravel::abort!(409, "This key was already used for a different request.");
                }

                return result.or_abort(409);
            }
            other => other?,
        };

        let id = work.await?;
        db::query!(
            "UPDATE idempotency_keys SET result_id = {id}
             WHERE tenant_id = {tenant_id} AND user_id = {user_id} AND operation = {operation} AND `key` = {key}"
        )
        .update()
        .await?;

        Ok(id)
    })
    .await
}
