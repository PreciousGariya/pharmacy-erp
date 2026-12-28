use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use super::wholesale;
use crate::modules::customers::{self, Customer, CustomerKind};
use crate::modules::hmis::{self, Encounter};
use crate::modules::inventory::{Lot, pick, saleable_lots};
use crate::modules::medicines::{self, Classification, Medicine, Unit};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{catalogue, compliance, prescriptions};
use crate::shared::money;

#[laravel::input]
#[derive(Clone, Serialize)]
pub struct CartItem {
    pub medicine_id: i64,
    pub unit_id: i64,
    /// Packs of the unit.
    #[validate(min_value(1), max_value(100_000))]
    pub quantity: i64,
    /// Sells this batch instead of the first to expire. A pharmacist must give the reason.
    pub batch_id: Option<i64>,
    #[validate(max_length(255))]
    pub batch_reason: Option<String>,
    pub discount_percent: Option<Decimal>,
}

/// The part of a line that comes from one batch in one location. It becomes one line of the sale.
#[derive(Clone, Debug, Serialize)]
pub struct Part {
    #[serde(flatten)]
    pub lot: Lot,
    /// Base units.
    pub quantity: i64,
    pub gross: Decimal,
    pub taxable: Decimal,
    pub tax: Decimal,
    pub total: Decimal,
}

#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub medicine_id: i64,
    pub medicine: String,
    #[serde(skip)]
    pub hsn_code: Option<String>,
    pub classification: Classification,
    pub base_unit: String,
    pub unit_name: String,
    pub unit_quantity: i64,
    /// Base units.
    pub quantity: i64,
    /// Base units that can be sold now, before this cart takes any.
    pub available: i64,
    pub needs_prescription: bool,
    pub discount_percent: Decimal,
    pub gst_rate: Decimal,
    pub batch_reason: Option<String>,
    pub total: Decimal,
    pub parts: Vec<Part>,
    /// Why this line can't be sold. A cart with a problem can't be checked out.
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Priced {
    pub lines: Vec<Line>,
    /// How the branch stands with its compliance owner.
    #[serde(skip)]
    pub standing: compliance::Standing,
    /// Set when the prescription is an order from a hospital.
    pub encounter: Option<Encounter>,
    /// The sum before discounts, with GST.
    pub gross: Decimal,
    pub discount: Decimal,
    pub taxable: Decimal,
    pub tax: Decimal,
    pub total: Decimal,
}

/// What a cart may use besides free stock.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Claims {
    pub hold_id: Option<i64>,
    pub prescription_id: Option<i64>,
    /// A wholesale customer has other prices and rules.
    pub customer_id: Option<i64>,
    /// An accepted online order, whose stock is reserved for this cart.
    pub online_order_id: Option<i64>,
}

/// Prices a cart and finds the stock for it, first expiry first. It changes nothing: a checkout calls
/// it again after locking the medicines, because stock and prices move in the meantime.
pub async fn price(
    tenancy: &Tenancy,
    branch_id: i64,
    items: &[CartItem],
    claims: Claims,
    today: Date,
) -> laravel::Result<Priced> {
    let tenant_id = tenancy.tenant_id;
    let ids: Vec<_> = items.iter().map(|item| item.medicine_id).collect();
    let medicines = medicines::find(tenant_id, &ids).await?;
    let units = medicines::units(tenant_id, &ids).await?;
    let held = claims.hold_id.map(|id| (super::holds::REFERENCE, id));
    let own = held.or(claims.online_order_id.map(|id| (catalogue::REFERENCE, id)));
    let mut lots = saleable_lots(tenant_id, branch_id, &ids, today, own).await?;
    let before = lots.clone();
    let (paper, mut prescribed) = match claims.prescription_id {
        Some(id) => {
            let (paper, items) = prescriptions::verified(tenant_id, branch_id, id, today).await?;
            (Some(paper), items)
        }
        None => (None, Vec::new()),
    };
    let encounter = match paper.and_then(|paper| paper.encounter_id) {
        Some(id) => Some(hmis::encounter(tenant_id, id).await?),
        None => None,
    };
    let buyer = match claims.customer_id {
        Some(id) => Some(customers::find(tenant_id, id).await?).filter(|buyer| buyer.kind == CustomerKind::Wholesale),
        None => None,
    };
    let tiers = match buyer {
        Some(_) => wholesale::prices(tenant_id, &ids).await?,
        None => Vec::new(),
    };
    let policies = compliance::policies(tenant_id, branch_id, today).await?;
    let standing = compliance::standing(tenant_id, branch_id, today).await?;
    let limit = db::query!("SELECT discount_limit FROM branches WHERE tenant_id = {tenant_id} AND id = {branch_id}")
        .scalar::<Decimal>()
        .await?
        .or_abort(404)?;

    let mut lines = Vec::new();
    for item in items {
        let medicine = medicines
            .iter()
            .find(|medicine| medicine.id == item.medicine_id)
            .or_abort(404)?;
        let unit = units
            .iter()
            .find(|unit| unit.id == item.unit_id && unit.medicine_id == medicine.id)
            .or_abort(404)?;
        let quantity = item.quantity * unit.quantity;
        let discount_percent = item.discount_percent.clone().unwrap_or_else(money::zero);
        money::check_percent(&discount_percent)?;

        let tier = tiers
            .iter()
            .find(|tier| tier.medicine_id == medicine.id && tier.min_quantity <= quantity);
        let policy = policies
            .iter()
            .find(|policy| policy.classification == medicine.classification);
        let waived = buyer.is_some() && policy.is_some_and(|policy| policy.allowed && policy.wholesale);
        // A hospital's order covers every medicine on it...
        let needs_prescription = encounter.is_some() || (prescriptions::needed(medicine) && !waived);
        let restricted = compliance::restriction(
            &policies,
            medicine.classification,
            standing.is_live(),
            paper.as_ref(),
            today,
        )?;
        let mut problem = blocked(medicine, unit, buyer.is_some())
            .or_else(|| buyer.as_ref().and_then(|buyer| wholesale_problem(buyer, tier, today)))
            .or(restricted)
            .or_else(|| override_problem(tenancy, branch_id, item))
            .or_else(|| {
                let allowed = discount_percent <= limit || tenancy.can_in(Permission::SalesDiscountOverride, branch_id);
                (!allowed).then(|| format!("You can give at most {}% discount.", limit.normalized()))
            });
        if waived && problem.is_none() && !tenancy.can_in(Permission::PrescriptionsDispense, branch_id) {
            problem = Some("Only a pharmacist can dispense this.".to_owned());
        }
        if needs_prescription && problem.is_none() {
            let left = prescribed.iter_mut().find(|given| given.medicine_id == medicine.id);
            problem = match left {
                _ if !tenancy.can_in(Permission::PrescriptionsDispense, branch_id) => {
                    Some("Only a pharmacist can dispense this.".to_owned())
                }
                Some(given) if given.quantity - given.dispensed >= quantity => {
                    // The next line of the same medicine gets what is left...
                    given.dispensed += quantity;
                    None
                }
                Some(given) => Some(format!(
                    "The prescription allows {} more.",
                    given.quantity - given.dispensed
                )),
                None if encounter.is_some() => Some("This isn’t on the hospital’s order.".to_owned()),
                None => Some("This needs a verified prescription.".to_owned()),
            };
        }

        let mut parts = Vec::new();
        if problem.is_none() {
            match pick(&mut lots, medicine.id, item.batch_id, quantity) {
                Some(picked)
                    if picked
                        .iter()
                        .any(|(lot, _)| tier.is_some_and(|tier| above_mrp(tier, lot))) =>
                {
                    problem = Some("The wholesale price is above the MRP.".to_owned());
                }
                Some(picked) => {
                    let rate = medicine.gst_rate.clone().unwrap_or_else(money::zero);
                    parts = picked
                        .into_iter()
                        .map(|(mut lot, quantity)| {
                            let mut gross = money::price_of(&lot.price, lot.price_quantity, quantity);
                            if let Some(tier) = tier {
                                gross = money::price_of(&tier.price, tier.price_quantity, quantity);
                                // Shown for the same pack as the MRP...
                                let (shown, own) =
                                    (Decimal::from(lot.price_quantity), Decimal::from(tier.price_quantity));
                                lot.price = (&tier.price * &shown / &own).round(4);
                            }
                            let total = money::less_percent(&gross, &discount_percent);
                            let (taxable, tax) = money::split_tax(&total, &rate);
                            Part {
                                lot,
                                quantity,
                                gross,
                                taxable,
                                tax,
                                total,
                            }
                        })
                        .collect();
                }
                None => problem = Some("There isn’t enough stock to sell.".to_owned()),
            }
        }

        lines.push(Line {
            medicine_id: medicine.id,
            medicine: medicine.name.clone(),
            hsn_code: medicine.hsn_code.clone(),
            classification: medicine.classification,
            base_unit: medicine.base_unit.clone(),
            unit_name: unit.name.clone(),
            unit_quantity: unit.quantity,
            quantity,
            available: before
                .iter()
                .filter(|lot| lot.medicine_id == medicine.id)
                .map(|lot| lot.available)
                .sum(),
            needs_prescription,
            discount_percent,
            gst_rate: medicine.gst_rate.clone().unwrap_or_else(money::zero),
            batch_reason: item.batch_id.and(item.batch_reason.clone()),
            total: sum(&parts, |part| &part.total),
            parts,
            problem,
        });
    }

    let parts: Vec<_> = lines.iter().flat_map(|line| line.parts.clone()).collect();
    let (gross, total) = (sum(&parts, |part| &part.gross), sum(&parts, |part| &part.total));

    Ok(Priced {
        discount: &gross - &total,
        gross,
        taxable: sum(&parts, |part| &part.taxable),
        tax: sum(&parts, |part| &part.tax),
        total,
        lines,
        standing,
        encounter,
    })
}

fn sum(parts: &[Part], amount: impl Fn(&Part) -> &Decimal) -> Decimal {
    parts.iter().fold(money::zero(), |sum, part| sum + amount(part))
}

/// Why this buyer can't get this medicine wholesale.
fn wholesale_problem(buyer: &Customer, tier: Option<&wholesale::Price>, today: Date) -> Option<String> {
    let licensed = buyer.drug_licence.is_some() && buyer.licence_valid_until.is_some_and(|until| until >= today);
    if !licensed {
        return Some("The buyer’s drug licence is missing or has ended.".to_owned());
    }

    tier.is_none()
        .then(|| "There’s no wholesale price for this quantity.".to_owned())
}

fn above_mrp(tier: &wholesale::Price, lot: &Lot) -> bool {
    &tier.price * &Decimal::from(lot.price_quantity) > &lot.mrp * &Decimal::from(tier.price_quantity)
}

fn blocked(medicine: &Medicine, unit: &Unit, is_wholesale: bool) -> Option<String> {
    let reason = if medicine.classification == Classification::Unclassified {
        "A pharmacist must set the class of this medicine first."
    } else if medicine.gst_rate.is_none() {
        "This medicine has no GST rate."
    } else if is_wholesale && unit.quantity == 1 {
        "Wholesale sells whole packs."
    } else if !unit.saleable && !is_wholesale {
        "This pack isn’t sold."
    } else {
        return None;
    };

    Some(reason.to_owned())
}

/// Another batch than the first to expire is a pharmacist's decision, with a reason.
fn override_problem(tenancy: &Tenancy, branch_id: i64, item: &CartItem) -> Option<String> {
    item.batch_id?;
    if !tenancy.can_in(Permission::PrescriptionsDispense, branch_id) {
        return Some("Only a pharmacist can choose the batch.".to_owned());
    }
    let reasoned = item
        .batch_reason
        .as_ref()
        .is_some_and(|reason| !reason.trim().is_empty());

    (!reasoned).then(|| "Give the reason for choosing the batch.".to_owned())
}
