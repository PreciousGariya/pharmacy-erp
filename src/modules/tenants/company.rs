//! How the organization presents itself: its name, logo, address and tax numbers. Sales copy them, so a later change
//! never alters an invoice.
use laravel::db;
use laravel::http::UploadedFile;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use super::Tenancy;
use crate::modules::audit;
use crate::modules::rbac::{self, Permission};
use crate::shared::{files, signature};

#[derive(Serialize, db::FromRow)]
pub struct Company {
    name: String,
    legal_name: Option<String>,
    address: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    website: Option<String>,
    /// For branches without their own.
    pub gstin: Option<String>,
    pan: Option<String>,
    registration_number: Option<String>,
    invoice_note: Option<String>,
    pub logo_id: Option<i64>,
}

pub async fn find(tenant_id: i64) -> laravel::Result<Company> {
    db::query!(
        "SELECT t.name, c.legal_name, c.address, c.phone, c.email, c.website, c.gstin, c.pan, c.registration_number,
             c.invoice_note, c.logo_id
         FROM tenants t LEFT JOIN company_profiles c ON c.tenant_id = t.id WHERE t.id = {tenant_id}"
    )
    .select_one_as::<Company>()
    .await?
    .or_abort(404)
}

pub async fn show(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    tenancy.require(Permission::BranchesManage)?;

    Ok(Json(json!({ "data": find(tenancy.tenant_id).await? })))
}

/// Of the tax numbers only the shape is checked, not whether they exist or belong to the company.
#[laravel::input]
#[validate(authenticated)]
pub struct CompanyInput {
    #[validate(required, max_length(255))]
    name: String,
    #[validate(max_length(255))]
    legal_name: Option<String>,
    #[validate(max_length(500))]
    address: Option<String>,
    #[validate(max_length(30))]
    phone: Option<String>,
    #[validate(email, max_length(255))]
    email: Option<String>,
    #[validate(max_length(255))]
    website: Option<String>,
    #[transform(uppercase)]
    #[validate(regex(r"\A[0-9]{2}[A-Z0-9]{13}\z"))]
    gstin: Option<String>,
    #[transform(uppercase)]
    #[validate(regex(r"\A[A-Z]{5}[0-9]{4}[A-Z]\z"))]
    pan: Option<String>,
    #[transform(uppercase)]
    #[validate(max_length(50))]
    registration_number: Option<String>,
    #[validate(max_length(500))]
    invoice_note: Option<String>,
}

pub async fn update(tenancy: Tenancy, Valid(input): Valid<CompanyInput>) -> laravel::Result<Json<Value>> {
    let tenant_id = tenancy.tenant_id;
    change(&tenancy, "company.updated", async {
        let now = laravel::now();
        db::query!("UPDATE tenants SET name = {input.name}, updated_at = {now} WHERE id = {tenant_id}")
            .update()
            .await?;
        db::query!(
            "INSERT INTO company_profiles (tenant_id, legal_name, address, phone, email, website, gstin, pan,
                 registration_number, invoice_note, created_at, updated_at)
             VALUES ({tenant_id}, {input.legal_name}, {input.address}, {input.phone}, {input.email}, {input.website},
                 {input.gstin}, {input.pan}, {input.registration_number}, {input.invoice_note}, {now}, {now}) AS new
             ON DUPLICATE KEY UPDATE legal_name = new.legal_name, address = new.address, phone = new.phone,
                 email = new.email, website = new.website, gstin = new.gstin, pan = new.pan,
                 registration_number = new.registration_number, invoice_note = new.invoice_note,
                 updated_at = new.updated_at"
        )
        .insert()
        .await?;

        Ok(())
    })
    .await
}

#[laravel::input]
#[validate(authenticated)]
pub struct Logo {
    /// The type comes from the file's contents, not from its name. An SVG can carry scripts, so it isn't taken.
    #[validate(required, mimes("jpg", "png"), max_kilobytes(1024))]
    logo: UploadedFile,
}

pub async fn store_logo(tenancy: Tenancy, Valid(input): Valid<Logo>) -> laravel::Result<Json<Value>> {
    let tenant_id = tenancy.tenant_id;
    let content_type = input.logo.content_type().or_abort(422)?.to_string();
    let bytes = input.logo.bytes().await?;
    let sha256 = signature::sha256(&bytes);
    let path = format!("tenants/{tenant_id}/logos/{sha256}");

    change(&tenancy, "company.logo.changed", async {
        let now = laravel::now();
        // The same picture again is the logo it was before...
        db::query!(
            "INSERT INTO company_logos (tenant_id, path, content_type, sha256, uploaded_by, created_at)
             VALUES ({tenant_id}, {path}, {content_type}, {sha256}, {tenancy.user_id}, {now})
             ON DUPLICATE KEY UPDATE id = id"
        )
        .insert()
        .await?;
        db::query!(
            "INSERT INTO company_profiles (tenant_id, logo_id, created_at, updated_at)
             SELECT {tenant_id}, l.id, {now}, {now} FROM company_logos l
             WHERE l.tenant_id = {tenant_id} AND l.sha256 = {sha256}
             ON DUPLICATE KEY UPDATE logo_id = l.id, updated_at = {now}"
        )
        .insert()
        .await?;

        files::put(&path, &bytes).await
    })
    .await
}

pub async fn remove_logo(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    let tenant_id = tenancy.tenant_id;
    change(&tenancy, "company.logo.removed", async {
        let now = laravel::now();
        db::query!("UPDATE company_profiles SET logo_id = NULL, updated_at = {now} WHERE tenant_id = {tenant_id}")
            .update()
            .await?;

        Ok(())
    })
    .await
}

/// One of the organization's logos, also an earlier one that an old invoice shows. Every member may see it.
pub async fn logo(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<Response> {
    let tenant_id = tenancy.tenant_id;
    let (path, content_type) =
        db::query!("SELECT path, content_type FROM company_logos WHERE tenant_id = {tenant_id} AND id = {id}")
            .select_one_as::<(String, String)>()
            .await?
            .or_abort(404)?;

    Ok(files::get(&path)
        .await?
        .with_header("content-type", content_type)
        .with_header("x-content-type-options", "nosniff")
        .with_header("content-security-policy", "default-src 'none'; sandbox")
        // A logo with this ID never changes...
        .with_header("cache-control", "private, max-age=86400, immutable")
        .into_response())
}

async fn change(
    tenancy: &Tenancy,
    action: &'static str,
    work: impl Future<Output = laravel::Result<()>> + Send,
) -> laravel::Result<Json<Value>> {
    tenancy.require(Permission::BranchesManage)?;

    let after = db::transaction(async |_| {
        rbac::lock_tenant(tenancy.tenant_id).await?;
        let before = find(tenancy.tenant_id).await?;
        work.await?;
        let after = find(tenancy.tenant_id).await?;
        audit::record(
            tenancy
                .event(action)
                .target("tenant", tenancy.tenant_id)
                .details(json!({ "before": before, "after": after })),
        )
        .await?;

        Ok(after)
    })
    .await?;

    Ok(Json(json!({ "data": after })))
}
