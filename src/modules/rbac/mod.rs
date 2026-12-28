//! Permissions, roles and role assignment. Design: docs/adr/002-tenancy-and-authorization.md
pub mod handlers;

use laravel::db;
use laravel::model::{create, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// Every action the application checks. Keys follow docs/SECURITY_RBAC.md.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
pub enum Permission {
    #[serde(rename = "medicines.view")]
    MedicinesView,
    #[serde(rename = "medicines.create")]
    MedicinesCreate,
    #[serde(rename = "medicines.update")]
    MedicinesUpdate,
    #[serde(rename = "inventory.view")]
    InventoryView,
    #[serde(rename = "inventory.count")]
    InventoryCount,
    #[serde(rename = "inventory.adjust")]
    InventoryAdjust,
    #[serde(rename = "inventory.approve")]
    InventoryApprove,
    #[serde(rename = "purchase.create")]
    PurchaseCreate,
    #[serde(rename = "purchase.approve")]
    PurchaseApprove,
    #[serde(rename = "purchase.post")]
    PurchasePost,
    #[serde(rename = "sales.create")]
    SalesCreate,
    #[serde(rename = "sales.post")]
    SalesPost,
    #[serde(rename = "sales.return")]
    SalesReturn,
    #[serde(rename = "sales.cancel")]
    SalesCancel,
    #[serde(rename = "sales.discount.override")]
    SalesDiscountOverride,
    #[serde(rename = "payments.collect")]
    PaymentsCollect,
    #[serde(rename = "payments.refund")]
    PaymentsRefund,
    #[serde(rename = "payments.approve")]
    PaymentsApprove,
    #[serde(rename = "finance.cost.view")]
    FinanceCostView,
    #[serde(rename = "prescriptions.view")]
    PrescriptionsView,
    #[serde(rename = "prescriptions.verify")]
    PrescriptionsVerify,
    #[serde(rename = "prescriptions.dispense")]
    PrescriptionsDispense,
    #[serde(rename = "ward.request")]
    WardRequest,
    #[serde(rename = "ward.issue")]
    WardIssue,
    #[serde(rename = "reports.view")]
    ReportsView,
    #[serde(rename = "reports.export")]
    ReportsExport,
    #[serde(rename = "users.manage")]
    UsersManage,
    #[serde(rename = "branches.manage")]
    BranchesManage,
    #[serde(rename = "audit.view")]
    AuditView,
    #[serde(rename = "compliance.approve")]
    ComplianceApprove,
    #[serde(rename = "integration.manage")]
    IntegrationManage,
}

impl Permission {
    /// The permission a stored key names, or `None` for a key this version doesn't know.
    pub fn from_key(key: &str) -> Option<Self> {
        serde_json::from_value(key.into()).ok()
    }
}

/// The role that always holds `users.manage`, so it can't be edited.
pub const TENANT_ADMIN: &str = "Tenant admin";

/// Starting roles for a new tenant, from docs/SECURITY_RBAC.md. Tenants may edit all but the first.
fn default_roles() -> [(&'static str, &'static [Permission]); 10] {
    use Permission::*;

    [
        (
            TENANT_ADMIN,
            &[UsersManage, BranchesManage, AuditView, IntegrationManage, ReportsView],
        ),
        (
            "Branch manager",
            &[
                MedicinesView,
                MedicinesCreate,
                MedicinesUpdate,
                InventoryView,
                InventoryApprove,
                PurchaseApprove,
                SalesReturn,
                SalesCancel,
                SalesDiscountOverride,
                PaymentsApprove,
                FinanceCostView,
                ReportsView,
            ],
        ),
        (
            "Pharmacist",
            &[
                MedicinesView,
                InventoryView,
                PrescriptionsView,
                PrescriptionsVerify,
                PrescriptionsDispense,
                SalesCreate,
                SalesPost,
                // Only a pharmacist sells what needs a prescription, so they take the money for it...
                PaymentsCollect,
                WardIssue,
            ],
        ),
        ("Cashier", &[MedicinesView, SalesCreate, SalesPost, PaymentsCollect]),
        (
            "Storekeeper",
            &[
                MedicinesView,
                InventoryView,
                InventoryCount,
                InventoryAdjust,
                PurchasePost,
                WardIssue,
            ],
        ),
        (
            "Purchase manager",
            &[
                MedicinesView,
                MedicinesCreate,
                MedicinesUpdate,
                InventoryView,
                PurchaseCreate,
                PurchaseApprove,
                PurchasePost,
                FinanceCostView,
            ],
        ),
        (
            "Accountant",
            &[
                PaymentsApprove,
                PaymentsRefund,
                FinanceCostView,
                ReportsView,
                ReportsExport,
            ],
        ),
        ("Auditor", &[AuditView, ReportsView]),
        ("Ward staff", &[MedicinesView, WardRequest]),
        // Signs the compliance gate off (ADR-005). Only a qualified person should get it...
        (
            "Compliance owner",
            &[
                ComplianceApprove,
                MedicinesView,
                InventoryView,
                PrescriptionsView,
                AuditView,
            ],
        ),
    ]
}

#[model]
pub struct Role {
    pub id: i64,
    #[serde(skip)]
    pub tenant_id: i64,
    pub name: String,
    pub locked: bool,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,
}

/// Creates the starting roles and returns the ID of the tenant admin role.
pub async fn create_default_roles(tenant_id: i64) -> laravel::Result<i64> {
    let mut admin = None;

    for (name, permissions) in default_roles() {
        let locked = name == TENANT_ADMIN;
        let role = create!(Role {
            tenant_id,
            name,
            locked
        })
        .await?;
        set_permissions(&role, permissions).await?;

        if locked {
            admin = Some(role.id);
        }
    }

    admin.or_abort(500)
}

/// Replaces a role's permissions. Call it in a transaction.
pub async fn set_permissions(role: &Role, permissions: &[Permission]) -> laravel::Result<()> {
    let (tenant_id, role_id) = (role.tenant_id, role.id);

    db::query!("DELETE FROM role_permissions WHERE tenant_id = {tenant_id} AND role_id = {role_id}")
        .statement()
        .await?;

    for permission in permissions {
        db::query!(
            "INSERT IGNORE INTO role_permissions (tenant_id, role_id, permission)
             VALUES ({tenant_id}, {role_id}, {permission})"
        )
        .statement()
        .await?;
    }

    Ok(())
}

/// A role given to a member, in one branch or, without one, in every branch.
#[laravel::input]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Assignment {
    pub role_id: i64,
    pub branch_id: Option<i64>,
}

/// Replaces a member's roles. Call it in a transaction. A role or branch of another tenant fails
/// like one that doesn't exist.
pub async fn assign(tenant_id: i64, membership_id: i64, assignments: &[Assignment]) -> laravel::Result<()> {
    db::query!("DELETE FROM user_roles WHERE tenant_id = {tenant_id} AND membership_id = {membership_id}")
        .statement()
        .await?;

    for (index, assignment) in assignments.iter().enumerate() {
        if assignments[..index].contains(assignment) {
            continue;
        }

        let Assignment { role_id, branch_id } = *assignment;
        let inserted = db::query!(
            "INSERT INTO user_roles (tenant_id, membership_id, role_id, branch_id)
             VALUES ({tenant_id}, {membership_id}, {role_id}, {branch_id})"
        )
        .statement()
        .await;

        match inserted {
            Err(error) if db::is_foreign_key_violation(&error) => {
                laravel::validation::invalid!(roles => "Choose a role and branch of this organization.")
            }
            other => other?,
        };
    }

    Ok(())
}

/// Locks the tenant, so changes to who may manage users happen one at a time.
pub async fn lock_tenant(tenant_id: i64) -> laravel::Result<()> {
    db::query!("SELECT id FROM tenants WHERE id = {tenant_id} FOR UPDATE")
        .scalar::<i64>()
        .await?
        .or_abort(404)?;

    Ok(())
}

/// Fails unless an active member still holds `users.manage` for the whole tenant. Call it at the
/// end of a transaction that began with [`lock_tenant`].
pub async fn ensure_manager_remains(tenant_id: i64) -> laravel::Result<()> {
    let permission = Permission::UsersManage;
    let managers = db::query!(
        "SELECT COUNT(*) FROM tenant_memberships m
         JOIN user_roles ur ON ur.tenant_id = m.tenant_id AND ur.membership_id = m.id AND ur.branch_id IS NULL
         JOIN role_permissions rp ON rp.tenant_id = ur.tenant_id AND rp.role_id = ur.role_id
         WHERE m.tenant_id = {tenant_id} AND m.status = 'active' AND m.expires_at IS NULL AND rp.permission = {permission}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0);

    if managers == 0 {
        laravel::abort!(409, "At least one active member must be able to manage users.");
    }

    Ok(())
}
