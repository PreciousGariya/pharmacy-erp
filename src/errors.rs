use laravel::errors::{self, Errors};
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::json;

/// Gives every API error the body docs/API_SPECIFICATION.md describes.
pub fn configure(errors: &mut Errors) {
    errors.respond(|response, error, request| {
        // A sign-in that still needs a code is an `Err` with a 200 answer...
        if !request.path().starts_with("/api/") || response.status().is_success() {
            return response;
        }

        let code = match response.status().as_u16() {
            401 => "unauthenticated",
            403 => "forbidden",
            404 => "not_found",
            409 => "conflict",
            422 => "validation_failed",
            423 => "password_required",
            429 => "too_many_requests",
            503 => "unavailable",
            400..=499 => "bad_request",
            _ => "server_error",
        };
        let fields = error
            .downcast_ref::<InvalidInput>()
            .map_or(json!({}), |invalid| json!(invalid));

        response.with_body(Json(json!({
            "code": code,
            "message": errors::public_message(error),
            "field_errors": fields,
            "request_id": request.id(),
        })))
    });
}
