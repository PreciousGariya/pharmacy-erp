//! The medicine master: what a product is. Stock and prices belong to its batches.
pub mod handlers;
pub mod import;

use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

/// How the law classes a medicine. The tenant's pharmacist sets it; this software doesn't know which
/// class a product has. `Unclassified` can't be dispensed (docs/BUSINESS_RULES.md, rule 11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Classification {
    Unclassified,
    OverTheCounter,
    ScheduleH,
    ScheduleH1,
    ScheduleX,
}

impl Classification {
    pub fn is_scheduled(self) -> bool {
        matches!(self, Self::ScheduleH | Self::ScheduleH1 | Self::ScheduleX)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MedicineStatus {
    Active,
    Discontinued,
}

#[derive(Clone, Debug, Serialize, db::FromRow)]
pub struct Medicine {
    pub id: i64,
    pub sku: String,
    pub name: String,
    pub generic_name: Option<String>,
    pub form: String,
    pub manufacturer: Option<String>,
    pub classification: Classification,
    pub prescription_required: bool,
    pub hsn_code: Option<String>,
    pub gst_rate: Option<Decimal>,
    pub cold_chain: bool,
    pub reorder_level: Option<i64>,
    pub status: MedicineStatus,
    /// The name of the unit that stock is counted in, such as `tablet`.
    pub base_unit: String,
}

#[derive(Clone, Debug, Serialize, db::FromRow)]
pub struct Unit {
    pub id: i64,
    pub medicine_id: i64,
    pub name: String,
    pub quantity: i64,
    pub barcode: Option<String>,
    pub saleable: bool,
}

/// The medicines with these IDs in the tenant, by ID. An unknown ID is left out.
pub async fn find(tenant_id: i64, ids: &[i64]) -> laravel::Result<Vec<Medicine>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    db::query!(
        "SELECT m.*, f.name AS manufacturer, u.name AS base_unit FROM medicines m
         JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
         LEFT JOIN manufacturers f ON f.id = m.manufacturer_id
         WHERE m.tenant_id = {tenant_id} AND m.id IN ({...ids}) ORDER BY m.id"
    )
    .select_as::<Medicine>()
    .await
}

pub async fn units(tenant_id: i64, medicine_ids: &[i64]) -> laravel::Result<Vec<Unit>> {
    if medicine_ids.is_empty() {
        return Ok(Vec::new());
    }

    db::query!(
        "SELECT id, medicine_id, name, quantity, barcode, saleable FROM medicine_units
         WHERE tenant_id = {tenant_id} AND medicine_id IN ({...medicine_ids}) ORDER BY medicine_id, quantity, id"
    )
    .select_as::<Unit>()
    .await
}
