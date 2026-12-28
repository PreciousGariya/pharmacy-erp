//! Pictures of the original. They are patient data, so they're stored encrypted and every view is audited.
use laravel::db;
use laravel::http::UploadedFile;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use crate::modules::audit;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::shared::{files, signature};

#[derive(Clone, Debug, Serialize, db::FromRow)]
pub struct Scan {
    pub id: i64,
    #[serde(skip)]
    pub prescription_id: i64,
    pub content_type: String,
    pub size: i64,
}

pub async fn of(tenant_id: i64, prescription_ids: &[i64]) -> laravel::Result<Vec<Scan>> {
    if prescription_ids.is_empty() {
        return Ok(Vec::new());
    }

    db::query!(
        "SELECT id, prescription_id, content_type, size FROM prescription_scans
         WHERE tenant_id = {tenant_id} AND prescription_id IN ({...prescription_ids}) ORDER BY id"
    )
    .select_as::<Scan>()
    .await
}

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    /// The type comes from the file's contents, not from its name.
    #[validate(required, mimes("jpg", "png", "pdf"), max_kilobytes(4096))]
    scan: UploadedFile,
}

pub async fn store(
    tenancy: Tenancy,
    Params(prescription_id): Params<i64>,
    Valid(input): Valid<Upload>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PrescriptionsDispense)?);
    let content_type = input.scan.content_type().or_abort(422)?.to_string();
    let bytes = input.scan.bytes().await?;
    let sha256 = signature::sha256(&bytes);
    let size = bytes.len() as i64;

    let id = db::transaction(async |_| {
        let status = db::query!(
            "SELECT status FROM prescriptions
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {prescription_id} FOR UPDATE"
        )
        .scalar::<super::PrescriptionStatus>()
        .await?
        .or_abort(404)?;
        if status == super::PrescriptionStatus::Rejected {
            laravel::abort!(409, "This prescription was rejected.");
        }
        let scans = db::query!(
            "SELECT COUNT(*) FROM prescription_scans
             WHERE tenant_id = {tenant_id} AND prescription_id = {prescription_id}"
        )
        .scalar::<i64>()
        .await?;
        if scans.unwrap_or(0) >= 10 {
            laravel::abort!(409, "A prescription can have 10 scans.");
        }

        let (now, path) = (laravel::now(), format!("tenants/{tenant_id}/prescriptions/{prescription_id}/{sha256}"));
        let id = db::query!(
            "INSERT INTO prescription_scans (tenant_id, prescription_id, path, content_type, size, sha256, uploaded_by,
                 created_at)
             VALUES ({tenant_id}, {prescription_id}, {path}, {content_type}, {size}, {sha256}, {tenancy.user_id}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        audit::record(
            tenancy
                .event("prescription.scan.added")
                .branch(branch_id)
                .target("prescription", prescription_id)
                .details(json!({ "scan_id": id, "size": size, "sha256": sha256 })),
        )
        .await?;
        // Last, so that a row never lacks its file. The same file again overwrites itself...
        files::put(&path, &bytes).await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

pub async fn show(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<Response> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PrescriptionsView)?);
    let (prescription_id, path, content_type) = db::query!(
        "SELECT p.id, s.path, s.content_type FROM prescription_scans s
         JOIN prescriptions p ON p.id = s.prescription_id
         WHERE s.tenant_id = {tenant_id} AND p.branch_id = {branch_id} AND s.id = {id}"
    )
    .select_one_as::<(i64, String, String)>()
    .await?
    .or_abort(404)?;
    audit::record(
        tenancy
            .event("prescription.scan.viewed")
            .branch(branch_id)
            .target("prescription", prescription_id)
            .details(json!({ "scan_id": id })),
    )
    .await?;

    Ok(files::get(&path)
        .await?
        .with_header("content-type", content_type)
        .with_header("content-disposition", "inline")
        .with_header("x-content-type-options", "nosniff")
        .with_header("content-security-policy", "default-src 'none'; sandbox")
        .with_header("cache-control", "no-store")
        .into_response())
}
