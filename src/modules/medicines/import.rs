//! Adds many medicines from a CSV file: a preview that lists every problem, then all of them or none.
//! The same file is sent twice and checked twice, so nothing has to be kept in between.
use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::str::FromStr;

use laravel::db;
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::{InvalidInput, Validate, ValidationError, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use super::handlers::{MedicineInput, SaltInput, UnitInput, create};
use super::{Classification, MedicineStatus};
use crate::modules::audit;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::signature;

/// All of them are added in one transaction, which should end well within a minute.
const MOST_ROWS: usize = 2000;
const MOST_SHOWN: usize = 100;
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

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    #[validate(required, extensions("csv"), max_kilobytes(2048))]
    file: UploadedFile,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Problem {
    /// The line in the file, where the header is line 1.
    line: u64,
    column: String,
    message: String,
}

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
    let Ok(text) = str::from_utf8(bytes) else {
        invalid!(file => "The file isn't UTF-8. In Excel, save it as \"CSV UTF-8\".");
    };
    let (rows, mut problems) = parse(text)?;

    for row in &rows {
        for (field, message) in broken_rules(&row.medicine).await? {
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

fn parse(text: &str) -> laravel::Result<(Vec<Row>, Vec<Problem>)> {
    let text = text.trim_start_matches('\u{feff}');
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    let mut columns = HashMap::new();
    for (index, name) in reader.headers()?.iter().enumerate() {
        let name = name.to_lowercase().replace(' ', "_");
        if !is_column(&name) {
            invalid!(file => format!("There is no column \"{name}\". Use the names in the template."));
        }
        if columns.insert(name.clone(), index).is_some() {
            invalid!(file => format!("The column \"{name}\" is there twice."));
        }
    }
    for name in ["sku", "name", "form", "base_unit"] {
        if !columns.contains_key(name) {
            invalid!(file => format!("The column \"{name}\" is missing."));
        }
    }

    let (mut rows, mut problems) = (Vec::new(), Vec::new());
    let mut lines = Lines { text, byte: 0, line: 1 };
    for record in reader.records() {
        let record = match record {
            Ok(record) => record,
            Err(error) => {
                let line = lines.at(error.position());
                invalid!(file => format!("Line {line} doesn't have as many cells as the first line."));
            }
        };
        // Excel leaves empty lines at the end...
        if record.iter().all(str::is_empty) {
            continue;
        }
        if rows.len() == MOST_ROWS {
            invalid!(file => format!("A file can hold {MOST_ROWS} medicines. Split it."));
        }
        let mut cells = Cells {
            line: lines.at(record.position()),
            record: &record,
            columns: &columns,
            problems: &mut problems,
        };
        rows.push(cells.row());
    }
    if rows.is_empty() {
        invalid!(file => "The file holds no medicines.");
    }

    Ok((rows, problems))
}

/// Counts lines as a spreadsheet does. The reader's own count is one short after Windows line ends.
struct Lines<'a> {
    text: &'a str,
    byte: usize,
    line: u64,
}

impl Lines<'_> {
    /// The line where the record at `position` starts. Ask in the order of the file.
    fn at(&mut self, position: Option<&csv::Position>) -> u64 {
        let bytes = self.text.as_bytes();
        let mut end = position.map_or(self.byte, |position| position.byte() as usize);
        // A record's position can be the line end before it...
        while matches!(bytes.get(end), Some(b'\r' | b'\n')) {
            end += 1;
        }
        self.line += bytes[self.byte..end].iter().filter(|byte| **byte == b'\n').count() as u64;
        self.byte = end;

        self.line
    }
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

struct Cells<'a> {
    line: u64,
    record: &'a csv::StringRecord,
    columns: &'a HashMap<String, usize>,
    problems: &'a mut Vec<Problem>,
}

impl Cells<'_> {
    fn row(&mut self) -> Row {
        let mut units = vec![UnitInput {
            name: self.text("base_unit"),
            quantity: 1,
            barcode: self.code("base_unit_barcode"),
            saleable: true,
        }];
        let mut unit_columns = vec!["base_unit".to_owned()];
        let mut composition = Vec::new();
        for n in GROUPS {
            let (pack, quantity) = (format!("pack_{n}"), format!("pack_{n}_quantity"));
            let (name, barcode) = (self.text(&pack), self.code(&format!("{pack}_barcode")));
            if !name.is_empty() || !self.text(&quantity).is_empty() || barcode.is_some() {
                if self.text(&quantity).is_empty() {
                    self.problem(&quantity, "Say how many base units the pack holds.");
                }
                units.push(UnitInput {
                    name,
                    quantity: self.number(&quantity, "Enter a whole number.").unwrap_or(2),
                    barcode,
                    saleable: true,
                });
                unit_columns.push(pack);
            }
            let (salt, strength) = (self.text(&format!("salt_{n}")), self.text(&format!("strength_{n}")));
            if !salt.is_empty() || !strength.is_empty() {
                composition.push(SaltInput { salt, strength });
            }
        }

        let medicine = MedicineInput {
            sku: self.code("sku").unwrap_or_default(),
            name: self.text("name"),
            generic_name: self.optional("generic_name"),
            form: self.text("form"),
            manufacturer: self.optional("manufacturer"),
            classification: self.classification(),
            prescription_required: self.yes("prescription_required"),
            hsn_code: self.optional("hsn_code"),
            gst_rate: self.number("gst_rate", "Enter a number, such as 12 or 12.5, without %."),
            cold_chain: self.yes("cold_chain"),
            reorder_level: self.number("reorder_level", "Enter a whole number."),
            status: MedicineStatus::Active,
            units,
            composition,
        };

        Row {
            line: self.line,
            medicine,
            unit_columns,
        }
    }

    fn problem(&mut self, column: &str, message: impl Display) {
        self.problems.push(Problem {
            line: self.line,
            column: column.to_owned(),
            message: message.to_string(),
        });
    }

    fn text(&self, column: &str) -> String {
        let cell = self.columns.get(column).and_then(|index| self.record.get(*index));

        cell.unwrap_or_default().to_owned()
    }

    fn optional(&self, column: &str) -> Option<String> {
        Some(self.text(column)).filter(|text| !text.is_empty())
    }

    /// A SKU or barcode. Excel shows a long number as 8.90123E+12 and saves it like that, which loses digits.
    fn code(&mut self, column: &str) -> Option<String> {
        let code = self.optional(column)?;
        if code.to_uppercase().contains("E+") && f64::from_str(&code).is_ok() {
            self.problem(
                column,
                "Excel has shortened this number. Format the column as text and enter it again.",
            );
        }

        Some(code)
    }

    fn number<T: FromStr>(&mut self, column: &str, message: &str) -> Option<T> {
        let number = self.optional(column)?.parse().ok();
        if number.is_none() {
            self.problem(column, message);
        }

        number
    }

    fn yes(&mut self, column: &str) -> bool {
        match self.text(column).to_lowercase().as_str() {
            "yes" | "y" | "true" | "1" => true,
            "" | "no" | "n" | "false" | "0" => false,
            _ => {
                self.problem(column, "Enter yes or no.");
                false
            }
        }
    }

    fn classification(&mut self) -> Classification {
        let text = self.text("classification").to_lowercase().replace(' ', "_");
        if text.is_empty() {
            return Classification::Unclassified;
        }

        serde_json::from_value(json!(text)).unwrap_or_else(|_| {
            self.problem(
                "classification",
                "Enter over_the_counter, schedule_h, schedule_h1 or schedule_x, or leave it empty for the pharmacist.",
            );
            Classification::Unclassified
        })
    }
}

/// What the form for one medicine would refuse, by field.
async fn broken_rules(medicine: &MedicineInput) -> laravel::Result<Vec<(String, String)>> {
    let list = |invalid: &InvalidInput| {
        invalid
            .errors()
            .iter()
            .flat_map(|(field, messages)| {
                messages
                    .iter()
                    .map(|message| (field.to_string(), message.to_string()))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let mut broken = match medicine.validate().await {
        Ok(()) => Vec::new(),
        Err(ValidationError::Invalid(invalid)) => list(&invalid),
        Err(ValidationError::Failed(error)) => return Err(error),
    };
    if let Err(error) = medicine.check() {
        match error.downcast_ref::<InvalidInput>() {
            Some(invalid) => broken.extend(list(invalid)),
            None => return Err(error),
        }
    }

    Ok(broken)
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
