use laravel::prelude::*;
use laravel::time::civil::Date;
use serde_json::{Value, json};

use super::{MOST_ROWS, Period, Report, branches, scope, totals};
use crate::modules::audit;
use crate::modules::tenants::Tenancy;

/// The page shows this many rows. The totals cover all, and an export holds all.
const SHOWN: usize = 1000;

/// The reports this member may open in the selected branch.
pub async fn index(tenancy: Tenancy) -> Json<Value> {
    let data: Vec<_> = Report::VARIANTS
        .iter()
        .filter(|&&report| !branches(&tenancy, report, false, false).is_empty())
        .map(|&report| {
            json!({
                "key": report, "title": report.title(), "about": report.about(), "dates": report.dates(),
                "can_export": !branches(&tenancy, report, false, true).is_empty(),
            })
        })
        .collect();

    Json(json!({ "data": data }))
}

#[laravel::query]
pub struct Asked {
    from: Date,
    to: Date,
    /// Every branch in which the member may see the report.
    #[serde(default)]
    all_branches: bool,
}

pub async fn show(
    tenancy: Tenancy,
    Params(report): Params<Report>,
    Query(asked): Query<Asked>,
) -> laravel::Result<Json<Value>> {
    let period = Period {
        from: asked.from,
        to: asked.to,
    };
    let scope = scope(
        &tenancy,
        report,
        branches(&tenancy, report, asked.all_branches, false),
        period,
        false,
    )?;
    let mut rows = report.rows(&scope).await?;
    if rows.len() > MOST_ROWS {
        laravel::abort!(422, "This report is too long. Choose a shorter time.");
    }
    if report.holds_patient_data() {
        audit::record(tenancy.event("register.viewed").details(json!({
            "branches": scope.branches, "from": scope.from, "to": scope.to, "lines": rows.len(),
        })))
        .await?;
    }
    let columns = report.columns(scope.with_cost);
    let totals = totals(&columns, &rows)?;
    let count = rows.len();
    rows.truncate(SHOWN);

    Ok(Json(json!({
        "data": rows, "columns": columns, "totals": totals, "count": count, "branches": scope.branches.len(),
    })))
}
