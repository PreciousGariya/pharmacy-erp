//! Prescriptions: what was prescribed, a pharmacist's verification, and how much was dispensed.
//! Patient data: never put it in the audit trail or a log.
pub mod handlers;
pub mod scans;

use laravel::db;
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::modules::medicines::Medicine;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PrescriptionStatus {
    /// Written down, but not checked against the original.
    Recorded,
    Verified,
    Rejected,
}

#[derive(Clone, Debug, Serialize, db::FromRow)]
pub struct Item {
    pub id: i64,
    #[serde(skip)]
    pub prescription_id: i64,
    pub medicine_id: i64,
    pub medicine: String,
    pub base_unit: String,
    pub quantity: i64,
    pub dispensed: i64,
    pub dosage: Option<String>,
}

/// Whether selling the medicine takes a verified prescription.
pub fn needed(medicine: &Medicine) -> bool {
    medicine.prescription_required || medicine.classification.is_scheduled()
}

pub async fn items(tenant_id: i64, prescription_ids: &[i64]) -> laravel::Result<Vec<Item>> {
    if prescription_ids.is_empty() {
        return Ok(Vec::new());
    }

    db::query!(
        "SELECT i.id, i.prescription_id, i.medicine_id, m.name AS medicine, u.name AS base_unit, i.quantity,
             i.dispensed, i.dosage
         FROM prescription_items i
         JOIN medicines m ON m.id = i.medicine_id
         JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
         WHERE i.tenant_id = {tenant_id} AND i.prescription_id IN ({...prescription_ids}) ORDER BY i.id"
    )
    .select_as::<Item>()
    .await
}

/// What a prescription says besides its medicines, for the branch's rules.
#[derive(Clone, Copy, Debug, db::FromRow)]
pub struct Paper {
    /// Set for an order from a hospital.
    pub encounter_id: Option<i64>,
    pub issued_on: Date,
    pub has_registration: bool,
    pub has_address: bool,
    pub has_scan: bool,
}

/// A verified prescription of this branch with its items, or a 404.
pub async fn verified(tenant_id: i64, branch_id: i64, id: i64, today: Date) -> laravel::Result<(Paper, Vec<Item>)> {
    let paper = db::query!(
        "SELECT encounter_id, issued_on, prescriber_registration IS NOT NULL AS has_registration,
             patient_address IS NOT NULL AS has_address,
             EXISTS (SELECT 1 FROM prescription_scans s WHERE s.prescription_id = prescriptions.id) AS has_scan
         FROM prescriptions
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} AND status = 'verified'
           AND issued_on <= {today}"
    )
    .select_one_as::<Paper>()
    .await?
    .or_abort(404)?;

    Ok((paper, items(tenant_id, &[id]).await?))
}

/// Locks a prescription for a sale, and the hospital visit it belongs to before it, so that neither a
/// discharge nor a cancelled order can happen in between.
pub async fn lock(tenant_id: i64, branch_id: i64, id: i64) -> laravel::Result<()> {
    let encounter_id = db::query!(
        "SELECT encounter_id FROM prescriptions
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id}"
    )
    .scalar::<Option<i64>>()
    .await?
    .or_abort(404)?;
    if let Some(encounter_id) = encounter_id {
        db::query!("SELECT id FROM encounters WHERE tenant_id = {tenant_id} AND id = {encounter_id} FOR UPDATE")
            .scalar::<i64>()
            .await?;
    }
    db::query!("SELECT id FROM prescriptions WHERE tenant_id = {tenant_id} AND id = {id} FOR UPDATE")
        .scalar::<i64>()
        .await?;

    Ok(())
}

/// Counts a sale against the prescription. Fails with a 409 for more than is left on it.
pub async fn dispense(tenant_id: i64, id: i64, medicine_id: i64, quantity: i64) -> laravel::Result<()> {
    let updated = db::query!(
        "UPDATE prescription_items SET dispensed = dispensed + {quantity}
         WHERE tenant_id = {tenant_id} AND prescription_id = {id} AND medicine_id = {medicine_id}
           AND dispensed + {quantity} <= quantity"
    )
    .update()
    .await?;
    if updated == 0 {
        laravel::abort!(409, "This is more than the prescription still allows.");
    }

    Ok(())
}
