//! Buying: orders, goods receipts, supplier invoices and returns. Only a receipt adds stock.
pub mod invoices;
pub mod orders;
pub mod receipts;
pub mod returns;

use laravel::numeric::Decimal;
use laravel::validation::invalid;

use crate::modules::medicines::{self, Medicine, Unit};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;

/// Whether the member may see what things cost in the selected branch.
fn sees_prices(tenancy: &Tenancy) -> bool {
    tenancy
        .here_any(&[Permission::PurchaseCreate, Permission::FinanceCostView])
        .is_ok()
}

/// The medicine, the pack bought and its GST rate, or a 422 on `lines`.
fn pack<'a>(
    medicines: &'a [Medicine],
    units: &'a [Unit],
    medicine_id: i64,
    unit_id: i64,
) -> laravel::Result<(&'a Medicine, &'a Unit)> {
    let medicine = medicines.iter().find(|medicine| medicine.id == medicine_id);
    let unit = units
        .iter()
        .find(|unit| unit.id == unit_id && unit.medicine_id == medicine_id);

    match (medicine, unit) {
        (Some(medicine), Some(unit)) => Ok((medicine, unit)),
        _ => invalid!(lines => "Choose a medicine and one of its units."),
    }
}

/// The rate typed on the line, or else the medicine's own.
fn gst_rate(line: Option<&Decimal>, medicine: &Medicine) -> laravel::Result<Decimal> {
    match line.or(medicine.gst_rate.as_ref()) {
        Some(rate) => Ok(rate.clone()),
        None => invalid!(lines => format!("Enter the GST rate for {}.", medicine.name)),
    }
}

async fn lookup(tenant_id: i64, ids: &[i64]) -> laravel::Result<(Vec<Medicine>, Vec<Unit>)> {
    Ok((
        medicines::find(tenant_id, ids).await?,
        medicines::units(tenant_id, ids).await?,
    ))
}
