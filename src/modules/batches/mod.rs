//! Manufacturing batches: identity, expiry, prices and whether they may be sold.
pub mod handlers;

use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::modules::audit;
use crate::modules::tenants::Tenancy;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum BatchStatus {
    Active,
    /// Held back while someone checks it.
    Blocked,
    Recalled,
}

#[derive(Clone, Debug, Serialize, db::FromRow)]
pub struct Batch {
    pub id: i64,
    pub medicine_id: i64,
    pub batch_no: String,
    pub manufactured_on: Option<Date>,
    pub expiry_printed: String,
    pub expires_on: Date,
    /// For `price_quantity` base units, like `price`.
    pub mrp: Decimal,
    pub price: Decimal,
    pub price_quantity: i64,
    pub status: BatchStatus,
}

#[laravel::input]
#[derive(Clone, Debug, Serialize)]
pub struct BatchInput {
    #[transform(uppercase)]
    #[validate(required, max_length(50))]
    pub batch_no: String,
    pub manufactured_on: Option<Date>,
    /// As printed on the pack: MM/YYYY, MM/YY, DD/MM/YYYY or YYYY-MM-DD.
    #[validate(required, max_length(20))]
    pub expiry: String,
    pub mrp: Decimal,
    /// The selling price. The MRP without one.
    pub price: Option<Decimal>,
    /// The base units both prices are for, such as 10 for a strip.
    #[validate(min_value(1), max_value(1_000_000))]
    pub price_quantity: i64,
}

impl BatchInput {
    /// Checks the expiry and prices, and returns the last day the batch may be sold.
    pub fn check(&self) -> laravel::Result<Date> {
        let zero = Decimal::from(0);
        let price = self.price.as_ref().unwrap_or(&self.mrp);
        let Some(expires_on) = last_day(&self.expiry) else {
            invalid!(expiry => "Enter the expiry as printed, such as 08/2027 or 31/08/2027.")
        };
        if self.manufactured_on.is_some_and(|date| date > expires_on) {
            invalid!(expiry => "The batch expires before it was made.");
        }
        if self.mrp <= zero || *price < zero || self.mrp != self.mrp.round(2) || *price != price.round(2) {
            invalid!(mrp => "Enter prices above zero with at most 2 decimals.");
        }
        if self.mrp > Decimal::from(100_000_000) {
            invalid!(mrp => "This MRP is too large.");
        }
        if *price > self.mrp {
            invalid!(price => "The price can't be above the MRP.");
        }

        Ok(expires_on)
    }
}

impl Batch {
    /// Whether a pack with these values can be from this batch.
    pub fn agrees(&self, expires_on: Date, input: &BatchInput) -> bool {
        // Compares the two MRPs per base unit, without dividing...
        let same_mrp =
            &self.mrp * &Decimal::from(input.price_quantity) == &input.mrp * &Decimal::from(self.price_quantity);

        self.expires_on == expires_on && same_mrp
    }
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The last day a pack with this printed expiry may be sold. A month without a day counts to the
/// month's end: a default that a pharmacist must confirm (docs/adr/003-stock-ledger.md).
pub fn last_day(printed: &str) -> Option<Date> {
    let printed = printed.trim();
    for format in ["%Y-%m-%d", "%d/%m/%Y"] {
        if let Ok(date) = Date::strptime(format, printed) {
            return Some(date);
        }
    }

    let (month, year) = printed.split_once(['/', '-'])?;
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    // Excel turns 08/2027 into Aug-27...
    let month = match MONTHS.iter().position(|name| month.eq_ignore_ascii_case(name)) {
        Some(index) => index as i8 + 1,
        None if digits(month) => month.parse().ok()?,
        None => return None,
    };
    if !digits(year) {
        return None;
    }
    let year: i16 = match year.len() {
        2 => 2000 + year.parse::<i16>().ok()?,
        4 => year.parse().ok()?,
        _ => return None,
    };

    Date::new(year, month, 1).ok().map(|date| date.last_of_month())
}

/// Returns the batch with this number, or adds it. An existing batch must agree on expiry and prices:
/// different values on the pack mean a mistake or a different batch. Call it in a transaction.
pub async fn find_or_create(tenancy: &Tenancy, medicine_id: i64, input: &BatchInput) -> laravel::Result<i64> {
    let tenant_id = tenancy.tenant_id;
    let expires_on = input.check()?;

    let existing = db::query!(
        "SELECT * FROM medicine_batches
         WHERE tenant_id = {tenant_id} AND medicine_id = {medicine_id} AND batch_no = {input.batch_no} FOR UPDATE"
    )
    .select_one_as::<Batch>()
    .await?;
    if let Some(batch) = existing {
        if !batch.agrees(expires_on, input) {
            invalid!(batch_no => "This batch exists with another expiry or MRP. Check the pack.");
        }

        return Ok(batch.id);
    }

    let price = input.price.as_ref().unwrap_or(&input.mrp);
    let (status, now) = (BatchStatus::Active, laravel::now());
    let id = db::query!(
        "INSERT INTO medicine_batches (tenant_id, medicine_id, batch_no, manufactured_on, expiry_printed, expires_on,
             mrp, price, price_quantity, status, created_at, updated_at)
         VALUES ({tenant_id}, {medicine_id}, {input.batch_no}, {input.manufactured_on}, {input.expiry}, {expires_on},
             {input.mrp}, {price}, {input.price_quantity}, {status}, {now}, {now})"
    )
    .insert_returning_id()
    .await?
    .or_abort(500)?;
    audit::record(
        tenancy
            .event("batch.created")
            .target("batch", id)
            .details(json!({ "medicine_id": medicine_id, "batch": input })),
    )
    .await?;

    Ok(id)
}

/// The date `days` after `date`, for expiry windows.
pub fn days_after(date: Date, days: i32) -> laravel::Result<Date> {
    Ok(date.checked_add(days.days())?)
}

#[cfg(test)]
mod tests {
    use laravel::time::civil::date;

    use super::last_day;

    #[test]
    fn a_printed_month_lasts_to_its_end() {
        for (printed, expected) in [
            ("02/2028", Some(date(2028, 2, 29))),
            ("2/27", Some(date(2027, 2, 28))),
            ("12-2027", Some(date(2027, 12, 31))),
            ("15/08/2027", Some(date(2027, 8, 15))),
            ("2027-08-15", Some(date(2027, 8, 15))),
            ("Aug-27", Some(date(2027, 8, 31))),
            ("27-Aug", None),
            ("13/2027", None),
            ("08/202", None),
            ("soon", None),
            ("", None),
        ] {
            assert_eq!(last_day(printed), expected, "{printed}");
        }
    }
}
