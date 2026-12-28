//! Adds many medicines from a CSV file: a preview that lists every problem, then all of them or none.
//! The same file is sent twice and checked twice, so nothing has to be kept in between.
use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::prelude::*;
use laravel::validation::{InvalidInput, invalid};
use serde_json::{Value, json};

use super::handlers::{MedicineInput, SaltInput, UnitInput, create};
use super::{Classification, MedicineStatus};
use crate::modules::audit;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::signature;
use crate::shared::table::{self, Cells, MOST_SHOWN, Problem, Table, Upload};

/// All of them are added in one transaction, which should end well within a minute.
const TABLE: Table = Table {
    of: "medicines",
    most_rows: 2000,
    is_column,
    required: &["sku", "name", "form", "base_unit"],
};
/// `pack_1` to `pack_5` and `salt_1` to `salt_5`.
const GROUPS: std::ops::RangeInclusive<usize> = 1..=5;

const COLUMNS: [&str; 12] = [
    "sku",
    "name",
    "generic_name",
    "form",
    "manufacturer",
    "classification",
    "prescription_required",
    "hsn_code",
    "gst_rate",
    "cold_chain",
    "reorder_level",
    "base_unit",
];

struct Row {
    line: u64,
    medicine: MedicineInput,
    /// The columns that each unit came from.
    unit_columns: Vec<String>,
}

pub async fn preview(tenancy: Tenancy, Valid(input): Valid<Upload>) -> laravel::Result<Json<Value>> {
    tenancy.here(Permission::MedicinesCreate)?;
    let (rows, problems) = read(tenancy.tenant_id, &input.file.bytes().await?).await?;
    let unclassified = rows
        .iter()
        .filter(|row| row.medicine.classification == Classification::Unclassified)
        .count();
    let sample: Vec<_> = rows.iter().take(10).map(|row| &row.medicine).collect();

    Ok(Json(json!({ "data": {
        "count": rows.len(),
        "unclassified": unclassified,
        "sample": sample,
        "problem_count": problems.len(),
        "problems": &problems[..problems.len().min(MOST_SHOWN)],
    } })))
}

pub async fn store(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Valid(input): Valid<Upload>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    tenancy.here(Permission::MedicinesCreate)?;
    let bytes = input.file.bytes().await?;
    let sha256 = signature::sha256(&bytes);

    let count = once(&tenancy, "medicine.import", &key, &sha256, async {
        let (rows, problems) = read(tenancy.tenant_id, &bytes).await?;
        if let Some(Problem { line, column, message }) = problems.first() {
            invalid!(file => format!("Nothing was added. Line {line}, {column}: {message}"));
        }
        for row in &rows {
            // Only what someone else added since the check above, or what only MySQL sees as the same...
            if let Err(error) = create(&tenancy, &row.medicine).await {
                let line = row.line;
                match error.downcast_ref::<InvalidInput>() {
                    Some(_) => invalid!(file => format!(
                        "Nothing was added. Line {line}: its SKU, or a barcode, unit or salt in it, is already in use."
                    )),
                    None => return Err(error),
                }
            }
        }
        audit::record(
            tenancy
                .event("medicine.imported")
                .details(json!({ "count": rows.len(), "sha256": sha256 })),
        )
        .await?;

        Ok(rows.len() as i64)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "count": count } }))))
}

/// The medicines in the file and everything that is wrong with them. A file that isn't a table at all is a 422.
async fn read(tenant_id: i64, bytes: &[u8]) -> laravel::Result<(Vec<Row>, Vec<Problem>)> {
    let (rows, mut problems) = table::read(bytes, &TABLE, row)?;

    for row in &rows {
        let mut broken = table::broken_rules(&row.medicine).await?;
        if let Err(error) = row.medicine.check() {
            broken.extend(table::refusals(error)?);
        }
        for (field, message) in broken {
            problems.push(Problem {
                line: row.line,
                column: column(&field, &row.unit_columns),
                message,
            });
        }
    }
    problems.extend(repeated(&rows));
    problems.extend(taken(tenant_id, &rows).await?);
    problems.sort_by_key(|problem| problem.line);

    Ok((rows, problems))
}

fn is_column(name: &str) -> bool {
    COLUMNS.contains(&name)
        || name == "base_unit_barcode"
        || GROUPS.into_iter().any(|n| {
            [
                format!("pack_{n}"),
                format!("pack_{n}_quantity"),
                format!("pack_{n}_barcode"),
                format!("salt_{n}"),
                format!("strength_{n}"),
            ]
            .iter()
            .any(|column| column == name)
        })
}

fn row(cells: &mut Cells) -> Row {
    let mut units = vec![UnitInput {
        name: cells.text("base_unit"),
        quantity: 1,
        barcode: cells.code("base_unit_barcode"),
        saleable: true,
    }];
    let mut unit_columns = vec!["base_unit".to_owned()];
    let mut composition = Vec::new();
    for n in GROUPS {
        let (pack, quantity) = (format!("pack_{n}"), format!("pack_{n}_quantity"));
        let (name, barcode) = (cells.text(&pack), cells.code(&format!("{pack}_barcode")));
        if !name.is_empty() || !cells.text(&quantity).is_empty() || barcode.is_some() {
            if cells.text(&quantity).is_empty() {
                cells.problem(&quantity, "Say how many base units the pack holds.");
            }
            units.push(UnitInput {
                name,
                quantity: cells.number(&quantity, "Enter a whole number.").unwrap_or(2),
                barcode,
                saleable: true,
            });
            unit_columns.push(pack);
        }
        let (salt, strength) = (cells.text(&format!("salt_{n}")), cells.text(&format!("strength_{n}")));
        if !salt.is_empty() || !strength.is_empty() {
            composition.push(SaltInput { salt, strength });
        }
    }

    let medicine = MedicineInput {
        sku: cells.code("sku").unwrap_or_default(),
        name: cells.text("name"),
        generic_name: cells.optional("generic_name"),
        form: cells.text("form"),
        manufacturer: cells.optional("manufacturer"),
        classification: classification(cells),
        prescription_required: cells.yes("prescription_required"),
        hsn_code: cells.optional("hsn_code"),
        gst_rate: cells.number("gst_rate", "Enter a number, such as 12 or 12.5, without %."),
        cold_chain: cells.yes("cold_chain"),
        reorder_level: cells.number("reorder_level", "Enter a whole number."),
        status: MedicineStatus::Active,
        units,
        composition,
    };

    Row {
        line: cells.line,
        medicine,
        unit_columns,
    }
}

fn classification(cells: &mut Cells) -> Classification {
    let text = cells.text("classification").to_lowercase().replace(' ', "_");
    if text.is_empty() {
        return Classification::Unclassified;
    }

    serde_json::from_value(json!(text)).unwrap_or_else(|_| {
        cells.problem(
            "classification",
            "Enter over_the_counter, schedule_h, schedule_h1 or schedule_x, or leave it empty for the pharmacist.",
        );
        Classification::Unclassified
    })
}
/// The column for a field such as `units.1.quantity`.
fn column(field: &str, unit_columns: &[String]) -> String {
    let parts: Vec<_> = field.split('.').collect();
    match parts[..] {
        ["units", index, part] => {
            let unit = index.parse().ok().and_then(|index: usize| unit_columns.get(index));
            match (unit, part) {
                (Some(unit), "name") => unit.clone(),
                (Some(unit), part) => format!("{unit}_{part}"),
                _ => field.to_owned(),
            }
        }
        ["units"] => "packs".to_owned(),
        ["composition", _, part] => part.to_owned(),
        _ => field.to_owned(),
    }
}

/// SKUs and barcodes that the file uses twice, and units and salts that one medicine names twice.
fn repeated(rows: &[Row]) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut seen: HashMap<(&str, String), u64> = HashMap::new();
    for row in rows {
        let line = row.line;
        let mut problem = |column: &str, message: String| {
            problems.push(Problem {
                line,
                column: column.to_owned(),
                message,
            });
        };
        let barcodes = barcodes(&row.medicine).map(|code| ("barcode", code));
        for (kind, code) in [("sku", row.medicine.sku.as_str())].into_iter().chain(barcodes) {
            if let Some(first) = seen.insert((kind, code.to_lowercase()), line)
                && !code.is_empty()
            {
                problem(kind, format!("\"{code}\" is also on line {first}."));
            }
        }
        let mut names = HashSet::new();
        for name in row.medicine.units.iter().map(|unit| &unit.name) {
            if !name.is_empty() && !names.insert(name.to_lowercase()) {
                problem("packs", format!("Two units are called \"{name}\"."));
            }
        }
        let mut salts = HashSet::new();
        for salt in row.medicine.composition.iter().map(|part| &part.salt) {
            if !salt.is_empty() && !salts.insert(salt.to_lowercase()) {
                problem("salt", format!("\"{salt}\" is there twice."));
            }
        }
    }

    problems
}

fn barcodes(medicine: &MedicineInput) -> impl Iterator<Item = &str> {
    medicine.units.iter().filter_map(|unit| unit.barcode.as_deref())
}

/// SKUs and barcodes that the tenant already has. An import only adds: it never changes a medicine.
async fn taken(tenant_id: i64, rows: &[Row]) -> laravel::Result<Vec<Problem>> {
    let skus: Vec<_> = rows.iter().map(|row| row.medicine.sku.as_str()).collect();
    let codes: Vec<_> = rows.iter().flat_map(|row| barcodes(&row.medicine)).collect();
    let known = db::query!("SELECT LOWER(sku) FROM medicines WHERE tenant_id = {tenant_id} AND sku IN ({...skus})")
        .select_as::<String>()
        .await?;
    let used = if codes.is_empty() {
        Vec::new()
    } else {
        db::query!(
            "SELECT LOWER(barcode) FROM medicine_units WHERE tenant_id = {tenant_id} AND barcode IN ({...codes})"
        )
        .select_as::<String>()
        .await?
    };
    let (known, used): (HashSet<_>, HashSet<_>) = (known.into_iter().collect(), used.into_iter().collect());

    let mut problems = Vec::new();
    for row in rows {
        let sku = &row.medicine.sku;
        if known.contains(&sku.to_lowercase()) {
            problems.push(Problem {
                line: row.line,
                column: "sku".into(),
                message: format!("There already is a medicine with the SKU \"{sku}\". Remove the line."),
            });
        }
        for code in barcodes(&row.medicine).filter(|code| used.contains(&code.to_lowercase())) {
            problems.push(Problem {
                line: row.line,
                column: "barcode".into(),
                message: format!("Another medicine already has the barcode \"{code}\"."),
            });
        }
    }

    Ok(problems)
}
