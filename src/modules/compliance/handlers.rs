use laravel::db;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use super::{Area, policies, standing};
use crate::modules::audit;
use crate::modules::medicines::Classification;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;

/// Who may see how the branch stands. No patient data is in it.
pub const VIEWERS: &[Permission] = &[
    Permission::ComplianceApprove,
    Permission::BranchesManage,
    Permission::PrescriptionsVerify,
    Permission::AuditView,
];

#[derive(Serialize, db::FromRow)]
struct LicenceRow {
    id: i64,
    kind: String,
    number: String,
    authority: Option<String>,
    valid_from: Date,
    valid_until: Option<Date>,
    withdrawn_at: Option<Timestamp>,
    withdrawn_reason: Option<String>,
}

#[derive(Serialize, db::FromRow)]
struct SignoffRow {
    id: i64,
    area: Area,
    reference: String,
    jurisdiction: String,
    interpretation: String,
    effective_from: Date,
    review_on: Date,
    credential: String,
    signed_by: String,
    created_at: Timestamp,
    withdrawn_at: Option<Timestamp>,
    withdrawn_reason: Option<String>,
}

pub async fn show(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id, today) = (tenancy.tenant_id, tenancy.here_any(VIEWERS)?, tenancy.today()?);
    let standing = standing(tenant_id, branch_id, today).await?;
    let licences = db::query!(
        "SELECT id, kind, number, authority, valid_from, valid_until, withdrawn_at, withdrawn_reason FROM licences
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} ORDER BY id DESC LIMIT 100"
    )
    .select_as::<LicenceRow>()
    .await?;
    let signoffs = db::query!(
        "SELECT s.id, s.area, s.reference, s.jurisdiction, s.interpretation, s.effective_from, s.review_on,
             s.credential, u.name AS signed_by, s.created_at, s.withdrawn_at, s.withdrawn_reason
         FROM compliance_signoffs s
         JOIN users u ON u.id = s.signed_by
         WHERE s.tenant_id = {tenant_id} AND s.branch_id = {branch_id} ORDER BY s.id DESC LIMIT 200"
    )
    .select_as::<SignoffRow>()
    .await?;

    Ok(Json(json!({ "data": {
        "live": standing.is_live(), "signed": standing.signed, "licensed": standing.licensed, "today": today,
        "areas": Area::VARIANTS, "licences": licences, "signoffs": signoffs,
        "policies": policies(tenant_id, branch_id, Date::MAX).await?,
    } })))
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewLicence {
    #[validate(required, max_length(100))]
    kind: String,
    #[validate(required, max_length(100))]
    number: String,
    #[validate(max_length(255))]
    authority: Option<String>,
    valid_from: Date,
    valid_until: Option<Date>,
}

pub async fn store_licence(
    tenancy: Tenancy,
    Valid(input): Valid<NewLicence>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let branch_id = tenancy.here_any(&[Permission::ComplianceApprove, Permission::BranchesManage])?;
    if input.valid_until.is_some_and(|until| until < input.valid_from) {
        invalid!(valid_until => "The licence ends before it begins.");
    }
    let (tenant_id, now) = (tenancy.tenant_id, laravel::now());

    let id = db::transaction(async |_| {
        let id = db::query!(
            "INSERT INTO licences (tenant_id, branch_id, kind, number, authority, valid_from, valid_until, created_by,
                 created_at)
             VALUES ({tenant_id}, {branch_id}, {input.kind}, {input.number}, {input.authority}, {input.valid_from},
                 {input.valid_until}, {tenancy.user_id}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        audit::record(
            tenancy
                .event("licence.recorded")
                .branch(branch_id)
                .target("licence", id)
                .details(json!(input)),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewSignoff {
    area: Area,
    #[validate(required, max_length(500))]
    reference: String,
    #[validate(required, max_length(100))]
    jurisdiction: String,
    #[validate(required, max_length(2000))]
    interpretation: String,
    effective_from: Date,
    review_on: Date,
    /// What entitles the signer to decide this.
    #[validate(required, max_length(255))]
    credential: String,
}

/// Signs an area off in the user's own name.
pub async fn store_signoff(
    tenancy: Tenancy,
    Valid(input): Valid<NewSignoff>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::ComplianceApprove)?);
    if input.review_on <= tenancy.today()? {
        invalid!(review_on => "Choose a later day to check this again.");
    }

    let id = db::transaction(async |_| {
        let now = laravel::now();
        let id = db::query!(
            "INSERT INTO compliance_signoffs (tenant_id, branch_id, area, reference, jurisdiction, interpretation,
                 effective_from, review_on, credential, signed_by, created_at)
             VALUES ({tenant_id}, {branch_id}, {input.area}, {input.reference}, {input.jurisdiction},
                 {input.interpretation}, {input.effective_from}, {input.review_on}, {input.credential},
                 {tenancy.user_id}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        audit::record(
            tenancy
                .event("compliance.signed")
                .branch(branch_id)
                .target("compliance_signoff", id)
                .details(json!(input)),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Withdrawal {
    #[validate(required, max_length(500))]
    reason: String,
}

pub async fn withdraw_licence(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<Withdrawal>,
) -> laravel::Result<StatusCode> {
    let branch_id = tenancy.here_any(&[Permission::ComplianceApprove, Permission::BranchesManage])?;
    let (tenant_id, now) = (tenancy.tenant_id, laravel::now());

    db::transaction(async |_| {
        let updated = db::query!(
            "UPDATE licences SET withdrawn_by = {tenancy.user_id}, withdrawn_at = {now},
                 withdrawn_reason = {input.reason}
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} AND withdrawn_at IS NULL"
        )
        .update()
        .await?;
        laravel::abort_unless(updated == 1, 404)?;
        audit::record(
            tenancy
                .event("licence.withdrawn")
                .branch(branch_id)
                .target("licence", id)
                .details(json!({ "reason": input.reason })),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn withdraw_signoff(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<Withdrawal>,
) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::ComplianceApprove)?);

    db::transaction(async |_| {
        let now = laravel::now();
        let updated = db::query!(
            "UPDATE compliance_signoffs SET withdrawn_by = {tenancy.user_id}, withdrawn_at = {now},
                 withdrawn_reason = {input.reason}
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} AND withdrawn_at IS NULL"
        )
        .update()
        .await?;
        laravel::abort_unless(updated == 1, 404)?;
        audit::record(
            tenancy
                .event("compliance.withdrawn")
                .branch(branch_id)
                .target("compliance_signoff", id)
                .details(json!({ "reason": input.reason })),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewPolicy {
    classification: Classification,
    allowed: bool,
    needs_registration: bool,
    needs_address: bool,
    needs_scan: bool,
    #[serde(default)]
    wholesale: bool,
    #[serde(default)]
    online: bool,
    #[validate(min_value(1), max_value(3650))]
    valid_days: Option<i32>,
    #[validate(required, max_length(500))]
    reference: String,
    effective_from: Date,
}

/// Replaces the branch's rules for a class from a date. The past keeps its rules.
pub async fn store_policy(
    tenancy: Tenancy,
    Valid(input): Valid<NewPolicy>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::ComplianceApprove)?);
    if !input.classification.is_scheduled() {
        invalid!(classification => "Rules are for Schedule H, H1 and X.");
    }
    if input.effective_from < tenancy.today()? {
        invalid!(effective_from => "Rules can’t change the past.");
    }

    let id = db::transaction(async |_| {
        let now = laravel::now();
        let id = db::query!(
            "INSERT INTO schedule_policies (tenant_id, branch_id, classification, allowed, needs_registration,
                 needs_address, needs_scan, wholesale, online, valid_days, reference, effective_from, created_by, created_at)
             VALUES ({tenant_id}, {branch_id}, {input.classification}, {input.allowed}, {input.needs_registration},
                 {input.needs_address}, {input.needs_scan}, {input.wholesale}, {input.online}, {input.valid_days}, {input.reference},
                 {input.effective_from}, {tenancy.user_id}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        audit::record(
            tenancy
                .event("schedule_policy.set")
                .branch(branch_id)
                .target("schedule_policy", id)
                .details(json!(input)),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[laravel::query]
pub struct Period {
    from: Date,
    to: Date,
    /// Show lines before this ID.
    before: Option<i64>,
}

#[derive(Serialize, db::FromRow)]
pub struct RegisterRow {
    id: i64,
    sold_on: Date,
    sale_id: i64,
    sale_number: String,
    classification: Classification,
    medicine_name: String,
    batch_no: String,
    base_unit: String,
    quantity: i64,
    returned: i64,
    patient_name: String,
    patient_address: Option<String>,
    prescriber_name: String,
    prescriber_registration: Option<String>,
    prescription_number: String,
    prescribed_on: Date,
    verified_by: Option<String>,
    dispensed_by: String,
}

pub struct RegisterPart<'a> {
    pub tenant_id: i64,
    pub branches: &'a [i64],
    pub from: Date,
    pub to: Date,
    pub before: i64,
    pub limit: i64,
}

/// The scheduled medicines that branches dispensed, newest first. They hold patient data, so the caller audits.
pub async fn register_rows(part: RegisterPart<'_>) -> laravel::Result<Vec<RegisterRow>> {
    let branches = part.branches;
    db::query!(
        "SELECT i.id, s.sold_on, s.id AS sale_id, s.number AS sale_number, i.classification, i.medicine_name,
             b.batch_no, u.name AS base_unit, i.quantity, i.returned, p.patient_name, p.patient_address,
             p.prescriber_name, p.prescriber_registration, p.number AS prescription_number,
             p.issued_on AS prescribed_on, v.name AS verified_by, d.name AS dispensed_by
         FROM sale_items i
         JOIN sales s ON s.id = i.sale_id
         JOIN prescriptions p ON p.id = s.prescription_id
         JOIN medicine_batches b ON b.id = i.batch_id
         JOIN medicine_units u ON u.medicine_id = i.medicine_id AND u.quantity = 1
         JOIN users d ON d.id = s.sold_by
         LEFT JOIN users v ON v.id = p.decided_by
         WHERE s.tenant_id = {part.tenant_id} AND s.branch_id IN ({...branches})
           AND s.sold_on BETWEEN {part.from} AND {part.to} AND i.id < {part.before}
           AND i.classification IN ('schedule_h', 'schedule_h1', 'schedule_x')
         ORDER BY i.id DESC LIMIT {part.limit}"
    )
    .select_as::<RegisterRow>()
    .await
}

pub async fn register(tenancy: Tenancy, Query(period): Query<Period>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PrescriptionsView)?);
    let mut rows = register_rows(RegisterPart {
        tenant_id,
        branches: &[branch_id],
        from: period.from,
        to: period.to,
        before: period.before.unwrap_or(i64::MAX),
        limit: 101,
    })
    .await?;
    let more = rows.len() > 100;
    rows.truncate(100);
    let next = rows.last().filter(|_| more).map(|row| row.id);
    audit::record(
        tenancy
            .event("register.viewed")
            .branch(branch_id)
            .details(json!({ "from": period.from, "to": period.to, "lines": rows.len() })),
    )
    .await?;

    Ok(Json(json!({ "data": rows, "next_before": next })))
}
