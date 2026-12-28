//! Exports to files. A queue worker makes them, and they are stored encrypted for a week.
use laravel::prelude::*;
use laravel::queue::{Queueable, job};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::{db, storage, task};
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook, XlsxError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Column, Dates, Kind, MOST_ROWS, Period, Report, branches, number, scope, totals};
use crate::modules::audit;
use crate::modules::tenants::Tenancy;
use crate::shared::files;
use crate::shared::idempotency::{IdempotencyKey, once};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum FileFormat {
    Csv,
    Xlsx,
}

impl FileFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
        }
    }

    fn content_type(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ExportStatus {
    Pending,
    Ready,
    Failed,
    Expired,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewExport {
    from: Date,
    to: Date,
    all_branches: bool,
    format: FileFormat,
}

pub async fn store(
    tenancy: Tenancy,
    Params(report): Params<Report>,
    key: IdempotencyKey,
    Valid(input): Valid<NewExport>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let period = Period {
        from: input.from,
        to: input.to,
    };
    let scope = scope(
        &tenancy,
        report,
        branches(&tenancy, report, input.all_branches, true),
        period,
        true,
    )?;
    let (tenant_id, user_id) = (tenancy.tenant_id, tenancy.user_id);

    let id = once(&tenancy, "report.export", &key, &json!([report, input]), async {
        let now = laravel::now();
        let waiting = db::query!(
            "SELECT COUNT(*) FROM report_exports
             WHERE tenant_id = {tenant_id} AND user_id = {user_id} AND status = 'pending' AND expires_at > {now}"
        )
        .scalar::<i64>()
        .await?;
        if waiting.unwrap_or(0) >= 5 {
            laravel::abort!(409, "Five of your exports are still being made. Wait for one to end.");
        }
        let (branch_ids, expires_at) = (json!(scope.branches), &now + 168.hours());
        let status = ExportStatus::Pending;
        let id = db::query!(
            "INSERT INTO report_exports (tenant_id, user_id, report, format, status, branch_ids, date_from, date_to,
                 created_at, expires_at)
             VALUES ({tenant_id}, {user_id}, {report}, {input.format}, {status}, {branch_ids}, {input.from},
                 {input.to}, {now}, {expires_at})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        audit::record(tenancy.event("report.exported").target("report_export", id).details(json!({
            "report": report, "branches": scope.branches, "from": input.from, "to": input.to, "format": input.format,
        })))
        .await?;
        MakeExport { export_id: id }.dispatch().await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    report: Report,
    format: FileFormat,
    status: ExportStatus,
    date_from: Date,
    date_to: Date,
    row_count: Option<i32>,
    problem: Option<String>,
    created_at: Timestamp,
    expires_at: Timestamp,
}

/// The member's own exports, newest first.
pub async fn index(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    let (tenant_id, user_id) = (tenancy.tenant_id, tenancy.user_id);
    let rows = db::query!(
        "SELECT id, report, format, status, date_from, date_to, row_count, problem, created_at, expires_at
         FROM report_exports WHERE tenant_id = {tenant_id} AND user_id = {user_id} ORDER BY id DESC LIMIT 20"
    )
    .select_as::<Row>()
    .await?;
    let data: Vec<_> = rows
        .iter()
        .map(|row| {
            let mut value = json!(row);
            value["title"] = json!(row.report.title());
            value
        })
        .collect();

    Ok(Json(json!({ "data": data })))
}

/// The file, for the person who asked for it, as long as they may still see what is in it.
pub async fn download(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<Response> {
    let (tenant_id, user_id, now) = (tenancy.tenant_id, tenancy.user_id, laravel::now());
    let status = ExportStatus::Ready;
    let (report, format, branch_ids, from, to, with_cost) = db::query!(
        "SELECT report, format, branch_ids, date_from, date_to, with_cost FROM report_exports
         WHERE tenant_id = {tenant_id} AND user_id = {user_id} AND id = {id} AND status = {status}
           AND expires_at > {now}"
    )
    .select_one_as::<(Report, FileFormat, Value, Date, Date, bool)>()
    .await?
    .or_abort(404)?;
    let scope = scope(
        &tenancy,
        report,
        serde_json::from_value(branch_ids)?,
        Period { from, to },
        true,
    )?;
    laravel::abort_unless(scope.with_cost || !with_cost, 403)?;
    let bytes = files::get(&path(tenant_id, id)).await?;
    audit::record(
        tenancy
            .event("report.downloaded")
            .target("report_export", id)
            .details(json!({ "report": report })),
    )
    .await?;

    let key = serde_json::to_value(report)?;
    let name = format!("{}-{to}.{}", key.as_str().unwrap_or("report"), format.extension());
    Ok(bytes
        .with_header("content-type", format.content_type())
        .with_header("content-disposition", format!("attachment; filename=\"{name}\""))
        .with_header("x-content-type-options", "nosniff")
        .with_header("cache-control", "no-store")
        .into_response())
}

fn path(tenant_id: i64, id: i64) -> String {
    format!("tenants/{tenant_id}/exports/{id}")
}

#[derive(Queueable)]
struct MakeExport {
    export_id: i64,
}

#[job(tries = 2, backoff = 30.seconds(), timeout = 5.minutes())]
impl MakeExport {
    async fn handle(self) -> laravel::Result<()> {
        let (id, status) = (self.export_id, ExportStatus::Pending);
        let Some((tenant_id, user_id, report, format, branch_ids, from, to)) = db::query!(
            "SELECT tenant_id, user_id, report, format, branch_ids, date_from, date_to FROM report_exports
             WHERE id = {id} AND status = {status}"
        )
        .select_one_as::<(i64, i64, Report, FileFormat, Value, Date, Date)>()
        .await?
        else {
            return Ok(());
        };

        // The person may have lost access since they asked...
        let tenancy = Tenancy::load(user_id, Some(tenant_id), None).await?;
        let branch_ids = serde_json::from_value(branch_ids)?;
        let Some(scope) =
            tenancy.and_then(|tenancy| scope(&tenancy, report, branch_ids, Period { from, to }, true).ok())
        else {
            return finish(id, Err("You may no longer export this report.")).await;
        };
        let mut rows = report.rows(&scope).await?;
        if rows.len() > MOST_ROWS {
            return finish(id, Err("This report is too long. Choose a shorter time.")).await;
        }

        let (count, with_cost) = (rows.len() as i32, scope.with_cost);
        let columns = report.columns(with_cost);
        for column in columns.iter().filter(|column| column.kind == Kind::Time) {
            for value in rows.iter_mut().filter_map(|row| row.get_mut(column.key)) {
                let time: Timestamp = serde_json::from_value(value.take())?;
                *value = json!(time.in_tz(&scope.timezone)?.strftime("%Y-%m-%d %H:%M").to_string());
            }
        }
        let when = match report.dates() {
            Dates::Period => format!("{from} to {to}"),
            Dates::Until => format!("Until {to}"),
            Dates::Now => format!("On {}", scope.today),
        };
        let bytes = task::spawn_blocking(move || match format {
            FileFormat::Csv => csv(&columns, &rows),
            FileFormat::Xlsx => xlsx(report.title(), &when, &columns, &rows),
        })
        .await??;
        files::put(&path(tenant_id, id), &bytes).await?;

        finish(id, Ok((count, with_cost))).await
    }

    async fn failed(self, _: &laravel::Error) -> laravel::Result<()> {
        finish(self.export_id, Err("Something went wrong. Try again.")).await
    }
}

async fn finish(id: i64, result: Result<(i32, bool), &str>) -> laravel::Result<()> {
    let (now, pending) = (laravel::now(), ExportStatus::Pending);
    let (status, rows, with_cost, problem) = match result {
        Ok((rows, with_cost)) => (ExportStatus::Ready, Some(rows), with_cost, None),
        Err(problem) => (ExportStatus::Failed, None, false, Some(problem)),
    };
    db::query!(
        "UPDATE report_exports SET status = {status}, row_count = {rows}, with_cost = {with_cost},
             problem = {problem}, finished_at = {now}
         WHERE id = {id} AND status = {pending}"
    )
    .update()
    .await?;

    Ok(())
}

/// Deletes the files of old exports. Their rows stay, to show who took what.
pub async fn prune() -> laravel::Result<()> {
    let (now, expired) = (laravel::now(), ExportStatus::Expired);
    let old = db::query!(
        "SELECT id, tenant_id FROM report_exports WHERE expires_at <= {now} AND status <> {expired} LIMIT 1000"
    )
    .select_as::<(i64, i64)>()
    .await?;
    for (id, tenant_id) in old {
        storage::delete(&path(tenant_id, id)).await?;
        db::query!("UPDATE report_exports SET status = {expired} WHERE id = {id}")
            .update()
            .await?;
    }

    Ok(())
}

/// A cell as text. A key such as `schedule_h1` reads as `Schedule h1`.
fn text(column: &Column, value: &Value) -> String {
    let text = match value {
        Value::Null => return String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    match column.kind {
        Kind::Words => {
            let words = text.replace('_', " ");
            let mut letters = words.chars();
            letters
                .next()
                .map(|first| first.to_uppercase().chain(letters).collect())
                .unwrap_or_default()
        }
        _ => text,
    }
}

fn csv(columns: &[Column], rows: &[Value]) -> laravel::Result<Vec<u8>> {
    // The mark tells Excel that names are UTF-8...
    let mut file = String::from("\u{feff}");
    let labels: Vec<_> = columns.iter().map(|column| field(column.label)).collect();
    file.push_str(&labels.join(","));
    file.push_str("\r\n");
    for row in rows {
        let cells: Vec<_> = columns
            .iter()
            .map(|column| {
                let text = text(column, &row[column.key]);
                match column.kind {
                    Kind::Money | Kind::Percent | Kind::Count | Kind::Number => text,
                    _ => field(&text),
                }
            })
            .collect();
        file.push_str(&cells.join(","));
        file.push_str("\r\n");
    }

    Ok(file.into_bytes())
}

/// Quotes a text. A spreadsheet runs a text that begins like a formula, so it gets an apostrophe.
fn field(text: &str) -> String {
    let guard = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        "'"
    } else {
        ""
    };

    format!("\"{guard}{}\"", text.replace('"', "\"\""))
}

fn xlsx(title: &str, when: &str, columns: &[Column], rows: &[Value]) -> laravel::Result<Vec<u8>> {
    let bold = Format::new().set_bold();
    let (money, bold_money) = (
        Format::new().set_num_format("#,##0.00"),
        Format::new().set_bold().set_num_format("#,##0.00"),
    );
    let date = Format::new().set_num_format("yyyy-mm-dd");
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.write_string_with_format(0, 0, title, &bold)?;
    sheet.write_string(1, 0, when)?;
    sheet.set_freeze_panes(4, 0)?;

    let sums = totals(columns, rows)?;
    let last = 4 + rows.len() as u32;
    for (index, (column, sum)) in (0u16..).zip(columns.iter().zip(sums)) {
        sheet.write_string_with_format(3, index, column.label, &bold)?;
        sheet.set_column_width(index, if column.kind == Kind::Text { 24 } else { 14 })?;
        for (line, row) in (4u32..).zip(rows) {
            let value = &row[column.key];
            if value.is_null() {
                continue;
            }
            match column.kind {
                // A cell holds 15 digits, more than any amount here has...
                Kind::Money | Kind::Percent => {
                    sheet.write_number_with_format(line, index, float(value)?, &money)?;
                }
                Kind::Count | Kind::Number => {
                    sheet.write_number(line, index, float(value)?)?;
                }
                Kind::Date => {
                    let day = ExcelDateTime::parse_from_str(value.as_str().unwrap_or_default())?;
                    sheet.write_datetime_with_format(line, index, day, &date)?;
                }
                Kind::Text | Kind::Words | Kind::Time => {
                    // Longer text doesn't fit in a cell...
                    let text: String = text(column, value).chars().take(32_000).collect();
                    sheet.write_string(line, index, text)?;
                }
            }
        }
        if let Some(sum) = sum {
            let format = if column.kind == Kind::Money { &bold_money } else { &bold };
            sheet.write_number_with_format(last, index, float(&json!(sum.to_string()))?, format)?;
        } else if index == 0 {
            sheet.write_string_with_format(last, 0, "Total", &bold)?;
        }
    }

    book.save_to_buffer()
        .map_err(|error: XlsxError| laravel::Error::msg(error.to_string()))
}

fn float(value: &Value) -> laravel::Result<f64> {
    Ok(number(value)?.to_string().parse()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_csv_cell_cannot_run_as_a_formula() {
        let columns = [
            Column {
                key: "name",
                label: "Name",
                kind: Kind::Text,
                cost: false,
            },
            Column {
                key: "total",
                label: "Total",
                kind: Kind::Money,
                cost: false,
            },
        ];
        let rows = [json!({ "name": "=HYPERLINK(\"x\")", "total": "-5.00" })];

        assert_eq!(
            String::from_utf8(csv(&columns, &rows).unwrap()).unwrap(),
            "\u{feff}\"Name\",\"Total\"\r\n\"'=HYPERLINK(\"\"x\"\")\",-5.00\r\n"
        );
    }
}
