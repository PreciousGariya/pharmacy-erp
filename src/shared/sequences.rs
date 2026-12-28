//! Document numbers without gaps: the number is taken in the transaction that posts the document.
use laravel::db;
use laravel::prelude::*;
use laravel::time::civil::Date;

/// The year a financial year begins in. It runs from April to March.
pub fn financial_year(date: Date) -> i32 {
    i32::from(date.year()) - i32::from(date.month() < 4)
}

/// Takes the branch's next number of a kind. Later postings of the branch wait until this one ends.
async fn count(tenant_id: i64, branch_id: i64, kind: &str, year: i32) -> laravel::Result<i64> {
    db::query!(
        "INSERT INTO document_sequences (tenant_id, branch_id, kind, financial_year, last_number)
         VALUES ({tenant_id}, {branch_id}, {kind}, {year}, 1)
         ON DUPLICATE KEY UPDATE last_number = last_number + 1"
    )
    .statement()
    .await?;

    db::query!(
        "SELECT last_number FROM document_sequences
         WHERE branch_id = {branch_id} AND kind = {kind} AND financial_year = {year} FOR UPDATE"
    )
    .scalar::<i64>()
    .await?
    .or_abort(500)
}

/// Such as `2627` for the year from April 2026.
fn year_code(year: i32) -> String {
    format!("{:02}{:02}", year % 100, (year + 1) % 100)
}

/// The branch's next number, such as `PO-MAIN-2627-0001`.
pub async fn next(tenant_id: i64, branch_id: i64, kind: &str, today: Date) -> laravel::Result<String> {
    let year = financial_year(today);
    let number = count(tenant_id, branch_id, kind, year).await?;
    let code = db::query!("SELECT code FROM branches WHERE tenant_id = {tenant_id} AND id = {branch_id}")
        .scalar::<String>()
        .await?
        .or_abort(404)?;

    Ok(format!("{kind}-{code}-{}-{number:04}", year_code(year)))
}

/// The branch's next customer document number, such as `MAIN-2627-00001`, or `MAINR-2627-00001` for a
/// return. It has at most 16 characters, a limit that a tax professional must confirm.
///
/// shortcut: 99,999 a year for each branch, after which posting fails; add a second prefix before that.
pub async fn invoice(tenant_id: i64, branch_id: i64, suffix: &str, today: Date) -> laravel::Result<String> {
    let year = financial_year(today);
    let prefix = db::query!("SELECT invoice_prefix FROM branches WHERE tenant_id = {tenant_id} AND id = {branch_id}")
        .scalar::<Option<String>>()
        .await?
        .flatten();
    let Some(prefix) = prefix else {
        laravel::abort!(
            409,
            "This branch has no invoice prefix. An administrator can set it under Branches."
        )
    };
    let number = count(tenant_id, branch_id, &format!("INV{suffix}"), year).await?;

    Ok(format!("{prefix}{suffix}-{}-{number:05}", year_code(year)))
}

#[cfg(test)]
mod tests {
    use laravel::time::civil::date;

    use super::financial_year;

    #[test]
    fn a_financial_year_begins_in_april() {
        assert_eq!(financial_year(date(2027, 3, 31)), 2026);
        assert_eq!(financial_year(date(2027, 4, 1)), 2027);
    }
}
