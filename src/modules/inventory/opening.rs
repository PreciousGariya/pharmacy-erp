//! Opening stock from a CSV file: a preview that lists every problem, then one submission with all of it or nothing.
//! Someone else approves it like any other adjustment, and only then is there stock.
use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use super::adjustments::{AdjustmentKind, AdjustmentStatus, LineInput, NewAdjustment, submit};
use super::{Bucket, lock_medicines};
use crate::modules::batches::{Batch, BatchInput, find_or_create};
use crate::modules::medicines::{self, Unit};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::warehouse;
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::signature;
use crate::shared::table::{self, Cells, MOST_SHOWN, Problem, Table, Upload};

/// Opening stock is large by nature. Bigger pharmacies send a file for each location or shelf.
const TABLE: Table = Table {
    of: "batches",
    most_rows: 2000,
    is_column: |name| COLUMNS.contains(&name),
    required: &["batch_no", "expiry", "quantity", "cost", "mrp"],
};

/// Quantity, cost, MRP and price are all for one `pack`.
const COLUMNS: [&str; 11] = [
    "sku", "barcode", "pack", "batch_no", "expiry", "quantity", "loose", "cost", "mrp", "price", "state",
];

#[laravel::query]
pub struct Target {
    location_id: i64,
}

/// A line of the file, before its medicine is known.
struct Row {
    line: u64,
    sku: Option<String>,
    barcode: Option<String>,
    pack: Option<String>,
    batch_no: String,
    expiry: String,
    quantity: i64,
    /// Base units from an opened pack.
    loose: i64,
    cost: Decimal,
    mrp: Decimal,
    price: Option<Decimal>,
    bucket: Bucket,
}

struct Item {
    line: u64,
    medicine_id: i64,
    medicine: String,
    pack: String,
    batch: BatchInput,
    bucket: Bucket,
    quantity: i64,
    unit_cost: Decimal,
    expired: bool,
}

pub async fn preview(
    tenancy: Tenancy,
    Query(target): Query<Target>,
    Valid(input): Valid<Upload>,
) -> laravel::Result<Json<Value>> {
    let branch_id = tenancy.here(Permission::InventoryAdjust)?;
    warehouse::active(tenancy.tenant_id, branch_id, target.location_id).await?;
    let (count, items, problems) = read(&tenancy, target.location_id, &input.file.bytes().await?).await?;
    let mut value = Decimal::from(0);
    for item in &items {
        value += &item.unit_cost * &Decimal::from(item.quantity);
    }
    let sample: Vec<_> = items
        .iter()
        .take(10)
        .map(|item| {
            json!({
                "medicine": item.medicine, "pack": item.pack, "pack_quantity": item.batch.price_quantity,
                "batch_no": item.batch.batch_no, "expiry": item.batch.expiry, "mrp": item.batch.mrp,
                "quantity": item.quantity, "bucket": item.bucket,
            })
        })
        .collect();

    Ok(Json(json!({ "data": {
        "count": count,
        "value": value.round(2),
        "expired": items.iter().filter(|item| item.expired).count(),
        "sample": sample,
        "problem_count": problems.len(),
        "problems": &problems[..problems.len().min(MOST_SHOWN)],
    } })))
}

pub async fn store(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Query(target): Query<Target>,
    Valid(input): Valid<Upload>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let branch_id = tenancy.here(Permission::InventoryAdjust)?;
    let location_id = target.location_id;
    let bytes = input.file.bytes().await?;
    let request = (branch_id, location_id, signature::sha256(&bytes));

    let id = once(&tenancy, "stock.opening.import", &key, &request, async {
        let (_, items, problems) = read(&tenancy, location_id, &bytes).await?;
        refuse(&problems)?;
        let medicines: Vec<_> = items.iter().map(|item| item.medicine_id).collect();
        lock_medicines(tenancy.tenant_id, &medicines).await?;
        // Another import of the same shelf may have finished while this one waited for the lock...
        refuse(&opened(tenancy.tenant_id, location_id, &items).await?)?;

        let mut lines = Vec::with_capacity(items.len());
        for item in &items {
            let batch_id = match find_or_create(&tenancy, item.medicine_id, &item.batch).await {
                Ok(id) => id,
                Err(error) => {
                    let said = table::refusals(error)?;
                    let message = said.first().map_or("Check it.", |(_, message)| message);
                    invalid!(file => format!("Nothing was added. Line {}: {message}", item.line));
                }
            };
            lines.push(LineInput {
                batch_id,
                bucket: item.bucket,
                quantity: item.quantity,
                unit_cost: Some(item.unit_cost.clone()),
            });
        }
        let adjustment = NewAdjustment {
            kind: AdjustmentKind::Opening,
            location_id,
            reason: "Opening stock from a file".into(),
            method: None,
            witness: None,
            certificate: None,
            lines,
        };

        submit(&tenancy, branch_id, &adjustment).await
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

fn refuse(problems: &[Problem]) -> laravel::Result<()> {
    if let Some(Problem { line, column, message }) = problems.first() {
        invalid!(file => format!("Nothing was added. Line {line}, {column}: {message}"));
    }

    Ok(())
}

/// How many lines the file has, those that could be read, and everything that is wrong.
async fn read(tenancy: &Tenancy, location_id: i64, bytes: &[u8]) -> laravel::Result<(usize, Vec<Item>, Vec<Problem>)> {
    let (rows, mut problems) = table::read(bytes, &TABLE, row)?;
    let shelf = Shelf::load(tenancy.tenant_id, &rows).await?;
    let today = tenancy.today()?;

    let mut items = Vec::with_capacity(rows.len());
    // By medicine and batch number: the line and what it said, because one batch has one expiry and MRP...
    let mut batches: HashMap<(i64, String), usize> = HashMap::new();
    let mut states: HashMap<(i64, String, i64), u64> = HashMap::new();
    for row in &rows {
        let mut problem = |column: &str, message: String| {
            problems.push(Problem {
                line: row.line,
                column: column.to_owned(),
                message,
            });
        };
        let (medicine_id, unit) = match shelf.unit(row) {
            Ok(found) => found,
            Err((column, message)) => {
                problem(column, message);
                continue;
            }
        };
        let batch = BatchInput {
            batch_no: row.batch_no.to_uppercase(),
            manufactured_on: None,
            expiry: row.expiry.clone(),
            mrp: row.mrp.clone(),
            price: row.price.clone(),
            price_quantity: unit.quantity,
        };
        let mut broken = table::broken_rules(&batch).await?;
        let expires_on = match batch.check() {
            Ok(date) => Some(date),
            Err(error) => {
                broken.extend(table::refusals(error)?);
                None
            }
        };
        let known = !broken.iter().any(|(field, _)| field == "batch_no");
        for (field, message) in broken {
            problem(&field, message);
        }
        let quantity = row
            .quantity
            .checked_mul(unit.quantity)
            .and_then(|quantity| quantity.checked_add(row.loose))
            .filter(|quantity| row.quantity >= 0 && row.loose >= 0 && (1..=1_000_000_000).contains(quantity));
        if quantity.is_none() {
            problem("quantity", "Enter how many packs there are, above zero.".into());
        }
        if row.cost < Decimal::from(0) || row.cost > Decimal::from(100_000_000) {
            problem("cost", "Enter what one pack cost, without GST.".into());
        }
        let (Some(expires_on), Some(quantity), true) = (expires_on, quantity, known) else {
            continue;
        };

        let batch_key = (medicine_id, batch.batch_no.clone());
        if let Some(existing) = shelf.batches.get(&batch_key)
            && !existing.agrees(expires_on, &batch)
        {
            problem(
                "batch_no",
                format!(
                    "This batch is already known with the expiry {} and an MRP of {} for {}. Check the pack.",
                    existing.expiry_printed, existing.mrp, existing.price_quantity
                ),
            );
        }
        if let Some(first) = states.insert((medicine_id, batch.batch_no.clone(), row.bucket as i64), row.line) {
            problem(
                "batch_no",
                format!("This batch is also on line {first}. Add the two up."),
            );
        }
        let item = Item {
            line: row.line,
            medicine_id,
            medicine: shelf.names.get(&medicine_id).cloned().unwrap_or_default(),
            pack: unit.name.clone(),
            unit_cost: (&row.cost / &Decimal::from(unit.quantity)).round(6),
            batch,
            bucket: row.bucket,
            quantity,
            expired: expires_on < today,
        };
        match batches.get(&batch_key).map(|index: &usize| &items[*index]) {
            Some(first) if !same_pack(first, &item) => problem(
                "batch_no",
                format!("Line {} has this batch with another expiry or MRP.", first.line),
            ),
            Some(_) => {}
            None => {
                batches.insert(batch_key, items.len());
            }
        }
        items.push(item);
    }
    problems.extend(opened(tenancy.tenant_id, location_id, &items).await?);
    problems.sort_by_key(|problem| problem.line);

    Ok((rows.len(), items, problems))
}

fn same_pack(a: &Item, b: &Item) -> bool {
    a.batch.check().ok() == b.batch.check().ok()
        && &a.batch.mrp * &Decimal::from(b.batch.price_quantity)
            == &b.batch.mrp * &Decimal::from(a.batch.price_quantity)
}

fn row(cells: &mut Cells) -> Row {
    let state = cells.text("state").to_lowercase();
    let bucket = match state.as_str() {
        "" | "saleable" => Bucket::Saleable,
        "quarantine" => Bucket::Quarantine,
        "damaged" => Bucket::Damaged,
        _ => {
            cells.problem("state", "Enter saleable, quarantine or damaged, or leave it empty.");
            Bucket::Quarantine
        }
    };
    for column in ["quantity", "cost", "mrp"] {
        if cells.text(column).is_empty() {
            cells.problem(column, "This is missing.");
        }
    }
    // A missing or unreadable cell is reported here once. One stands in for it, so the line can be checked further...
    let one = || Decimal::from(1);

    Row {
        line: cells.line,
        sku: cells.code("sku"),
        barcode: cells.code("barcode"),
        pack: cells.optional("pack"),
        batch_no: cells.code("batch_no").unwrap_or_default(),
        expiry: cells.text("expiry"),
        quantity: cells.number("quantity", "Enter a whole number.").unwrap_or(1),
        loose: cells.number("loose", "Enter a whole number.").unwrap_or(0),
        cost: cells
            .number("cost", "Enter an amount, such as 21.50.")
            .unwrap_or_else(one),
        mrp: cells
            .number("mrp", "Enter an amount, such as 30.00.")
            .unwrap_or_else(one),
        price: cells.number("price", "Enter an amount, such as 28.00."),
        bucket,
    }
}

/// What the tenant already knows about the medicines in a file.
struct Shelf {
    /// In lower case.
    skus: HashMap<String, i64>,
    barcodes: HashMap<String, (i64, i64)>,
    names: HashMap<i64, String>,
    units: HashMap<i64, Vec<Unit>>,
    batches: HashMap<(i64, String), Batch>,
}

impl Shelf {
    async fn load(tenant_id: i64, rows: &[Row]) -> laravel::Result<Self> {
        let skus: Vec<_> = rows.iter().filter_map(|row| row.sku.as_deref()).collect();
        let codes: Vec<_> = rows.iter().filter_map(|row| row.barcode.as_deref()).collect();
        let skus: HashMap<_, _> = if skus.is_empty() {
            HashMap::new()
        } else {
            db::query!("SELECT LOWER(sku), id FROM medicines WHERE tenant_id = {tenant_id} AND sku IN ({...skus})")
                .select_as::<(String, i64)>()
                .await?
                .into_iter()
                .collect()
        };
        let barcodes: HashMap<_, _> = if codes.is_empty() {
            HashMap::new()
        } else {
            db::query!(
                "SELECT LOWER(barcode), medicine_id, id FROM medicine_units
                 WHERE tenant_id = {tenant_id} AND barcode IN ({...codes})"
            )
            .select_as::<(String, i64, i64)>()
            .await?
            .into_iter()
            .map(|(code, medicine_id, unit_id)| (code, (medicine_id, unit_id)))
            .collect()
        };
        let ids: HashSet<_> = skus
            .values()
            .copied()
            .chain(barcodes.values().map(|(id, _)| *id))
            .collect();
        let ids: Vec<_> = ids.into_iter().collect();

        let mut units: HashMap<i64, Vec<Unit>> = HashMap::new();
        for unit in medicines::units(tenant_id, &ids).await? {
            units.entry(unit.medicine_id).or_default().push(unit);
        }
        let numbers: Vec<_> = rows.iter().map(|row| row.batch_no.as_str()).collect();
        let batches = if ids.is_empty() {
            Vec::new()
        } else {
            db::query!(
                "SELECT * FROM medicine_batches
                 WHERE tenant_id = {tenant_id} AND medicine_id IN ({...ids}) AND batch_no IN ({...numbers})"
            )
            .select_as::<Batch>()
            .await?
        };

        Ok(Self {
            names: medicines::find(tenant_id, &ids)
                .await?
                .into_iter()
                .map(|medicine| (medicine.id, medicine.name))
                .collect(),
            batches: batches
                .into_iter()
                .map(|batch| ((batch.medicine_id, batch.batch_no.to_uppercase()), batch))
                .collect(),
            skus,
            barcodes,
            units,
        })
    }

    /// The medicine of a line and the pack its numbers are for, or the column that is wrong and why.
    fn unit(&self, row: &Row) -> Result<(i64, &Unit), (&'static str, String)> {
        let by_sku = match &row.sku {
            Some(sku) => Some(*self.skus.get(&sku.to_lowercase()).ok_or_else(|| {
                (
                    "sku",
                    format!("There is no medicine with the SKU \"{sku}\". Add it first."),
                )
            })?),
            None => None,
        };
        let by_code = match &row.barcode {
            Some(code) => Some(
                *self
                    .barcodes
                    .get(&code.to_lowercase())
                    .ok_or_else(|| ("barcode", format!("No medicine has the barcode \"{code}\".")))?,
            ),
            None => None,
        };
        let medicine_id = match (by_sku, by_code) {
            (Some(sku), Some((code, _))) if sku != code => {
                return Err((
                    "barcode",
                    "The SKU and the barcode belong to different medicines.".into(),
                ));
            }
            (Some(id), _) | (None, Some((id, _))) => id,
            (None, None) => return Err(("sku", "Enter the SKU or a barcode.".into())),
        };

        let units = self.units.get(&medicine_id).map(Vec::as_slice).unwrap_or_default();
        let unit = match (&row.pack, by_code) {
            (Some(pack), _) => units
                .iter()
                .find(|unit| unit.name.to_lowercase() == pack.to_lowercase()),
            (None, Some((_, unit_id))) => units.iter().find(|unit| unit.id == unit_id),
            // Guessing between a tablet and a strip would make every price wrong by ten...
            (None, None) => units.first().filter(|_| units.len() == 1),
        };

        unit.map(|unit| (medicine_id, unit)).ok_or_else(|| {
            let names: Vec<_> = units.iter().map(|unit| unit.name.as_str()).collect();
            (
                "pack",
                format!("Say which pack the numbers are for: {}.", names.join(", ")),
            )
        })
    }
}

/// Batches that already have opening stock in this location. The same file sent twice would double the stock.
async fn opened(tenant_id: i64, location_id: i64, items: &[Item]) -> laravel::Result<Vec<Problem>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let (kind, rejected) = (AdjustmentKind::Opening, AdjustmentStatus::Rejected);
    let ids: Vec<_> = items.iter().map(|item| item.medicine_id).collect();
    let found: HashMap<_, _> = db::query!(
        "SELECT b.medicine_id, b.batch_no, l.bucket, a.id FROM stock_adjustments a
         JOIN stock_adjustment_lines l ON l.adjustment_id = a.id AND l.tenant_id = a.tenant_id
         JOIN medicine_batches b ON b.id = l.batch_id
         WHERE a.tenant_id = {tenant_id} AND a.location_id = {location_id} AND a.kind = {kind}
           AND a.status <> {rejected} AND b.medicine_id IN ({...ids})"
    )
    .select_as::<(i64, String, Bucket, i64)>()
    .await?
    .into_iter()
    .map(|(medicine_id, batch_no, bucket, id)| ((medicine_id, batch_no.to_uppercase(), bucket as i64), id))
    .collect();

    Ok(items
        .iter()
        .filter_map(|item| {
            let id = found.get(&(item.medicine_id, item.batch.batch_no.clone(), item.bucket as i64))?;
            Some(Problem {
                line: item.line,
                column: "batch_no".into(),
                message: format!("This batch already has opening stock here, in submission {id}. Remove the line."),
            })
        })
        .collect())
}
