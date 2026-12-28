//! Amounts round to 2 decimals, halves away from zero, once per document line (ADR-003).
use laravel::numeric::Decimal;
use laravel::validation::invalid;

pub fn zero() -> Decimal {
    Decimal::from(0)
}

/// The tax to add to an amount without tax.
pub fn tax_on(taxable: &Decimal, rate: &Decimal) -> Decimal {
    (taxable * rate / Decimal::from(100)).round(2)
}

/// Splits an amount that includes tax into its taxable part and the tax.
pub fn split_tax(total: &Decimal, rate: &Decimal) -> (Decimal, Decimal) {
    let taxable = (total * &Decimal::from(100) / (Decimal::from(100) + rate)).round(2);
    let tax = total - &taxable;

    (taxable, tax)
}

/// The price of `quantity` base units when `price` is for `price_quantity`. Rounds down, so a few
/// tablets of a strip never cost more than their share of its MRP.
pub fn price_of(price: &Decimal, price_quantity: i64, quantity: i64) -> Decimal {
    let exact = price * &Decimal::from(quantity) / Decimal::from(price_quantity);
    let rounded = exact.round(2);
    if rounded > exact {
        rounded - Decimal::from(1) / Decimal::from(100)
    } else {
        rounded
    }
}

/// The part of `amount` that belongs to `quantity` more units, after `before` of `whole`. All parts
/// together are exactly the amount.
pub fn share(amount: &Decimal, whole: i64, before: i64, quantity: i64) -> Decimal {
    let up_to = |count: i64| (amount * &Decimal::from(count) / Decimal::from(whole)).round(2);

    up_to(before + quantity) - up_to(before)
}

pub fn less_percent(amount: &Decimal, percent: &Decimal) -> Decimal {
    (amount * &(Decimal::from(100) - percent) / Decimal::from(100)).round(2)
}

/// Fails unless the amount is zero or more with at most `places` decimals.
pub fn check(amount: &Decimal, places: i64) -> laravel::Result<()> {
    if *amount < zero() || *amount != amount.round(places) || *amount >= Decimal::from(1_000_000_000_000_i64) {
        invalid!(amount => format!("An amount can't be negative or have more than {places} decimals."));
    }

    Ok(())
}

pub fn check_percent(percent: &Decimal) -> laravel::Result<()> {
    check(percent, 2)?;
    if *percent > Decimal::from(100) {
        invalid!(percent => "A percentage can't be above 100.");
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    #[test]
    fn tax_splits_add_up_to_the_total() {
        for (total, rate, taxable, tax) in [
            ("112", "12", "100", "12"),
            ("50", "12", "44.64", "5.36"),
            ("0.01", "18", "0.01", "0"),
            ("99.99", "0", "99.99", "0"),
        ] {
            assert_eq!(split_tax(&dec(total), &dec(rate)), (dec(taxable), dec(tax)), "{total}");
        }
        assert_eq!(price_of(&dec("50"), 15, 1), dec("3.33"));
        assert_eq!(price_of(&dec("50"), 15, 2), dec("6.66"));
        assert_eq!(price_of(&dec("49.50"), 10, 23), dec("113.85"));
        let shares: Vec<_> = (0..3).map(|before| share(&dec("10"), 3, before, 1)).collect();
        assert_eq!(shares, [dec("3.33"), dec("3.34"), dec("3.33")]);
        assert_eq!(tax_on(&dec("44.64"), &dec("12")), dec("5.36"));
        assert_eq!(less_percent(&dec("33.33"), &dec("10")), dec("30.00"));
    }
}
