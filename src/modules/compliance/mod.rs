//! The compliance gate: licences, sign-offs, rules for scheduled medicines, their register, and recalls.
//! Design: docs/adr/005-compliance-gate.md. This software knows no legal rule: people enter and sign them.
pub mod handlers;
pub mod recalls;

use laravel::db;
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::modules::batches::days_after;
use crate::modules::medicines::Classification;
use crate::modules::prescriptions::Paper;

/// What docs/COMPLIANCE.md asks a qualified person to check before real use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    /// Licences, pharmacists, prescriptions, registers and how long they are kept.
    Licensing,
    /// Which class each medicine has.
    Classification,
    /// GST, HSN codes, and what an invoice must show.
    Tax,
    /// MRP, schemes and loose sales.
    Pricing,
    Privacy,
    /// Cold chain, expiry, recall, disposal and returns.
    StockSafety,
    /// That the sign-offs themselves are complete.
    Register,
}

/// Whether a branch may sell for real.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Standing {
    /// Every area has a sign-off in effect.
    pub signed: bool,
    pub licensed: bool,
}

impl Standing {
    pub fn is_live(self) -> bool {
        self.signed && self.licensed
    }

    /// Fails with a 409 for a branch that works for real, but has no licence in force.
    pub fn check(self) -> laravel::Result<()> {
        if self.signed && !self.licensed {
            laravel::abort!(409, "This branch has no licence in force, so it can't sell.");
        }

        Ok(())
    }
}

pub async fn standing(tenant_id: i64, branch_id: i64, today: Date) -> laravel::Result<Standing> {
    let areas = db::query!(
        "SELECT DISTINCT area FROM compliance_signoffs
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND withdrawn_at IS NULL
           AND effective_from <= {today}"
    )
    .select_as::<Area>()
    .await?;
    let licence = db::query!(
        "SELECT id FROM licences
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND withdrawn_at IS NULL
           AND valid_from <= {today} AND (valid_until IS NULL OR valid_until >= {today}) LIMIT 1"
    )
    .scalar::<i64>()
    .await?;

    Ok(Standing {
        signed: Area::VARIANTS.iter().all(|area| areas.contains(area)),
        licensed: licence.is_some(),
    })
}

/// The rules of a branch for one class of medicines, from a date.
#[derive(Clone, Debug, Serialize, db::FromRow)]
pub struct Policy {
    pub id: i64,
    pub classification: Classification,
    pub allowed: bool,
    pub needs_registration: bool,
    pub needs_address: bool,
    pub needs_scan: bool,
    /// Whether a licensed buyer may get it wholesale, without a prescription.
    pub wholesale: bool,
    /// Whether it may be offered in the online shop. The customer still brings the prescription.
    pub online: bool,
    /// For how many days after its date a prescription may be dispensed. Any time without one.
    pub valid_days: Option<i32>,
    pub reference: String,
    pub effective_from: Date,
}

/// Every version of the branch's rules that has begun, the ones in effect first.
pub async fn policies(tenant_id: i64, branch_id: i64, today: Date) -> laravel::Result<Vec<Policy>> {
    db::query!(
        "SELECT id, classification, allowed, needs_registration, needs_address, needs_scan, wholesale, online, valid_days, reference,
             effective_from
         FROM schedule_policies
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND effective_from <= {today}
         ORDER BY effective_from DESC, id DESC"
    )
    .select_as::<Policy>()
    .await
}

/// Why the branch's rules forbid selling a medicine of this class on this prescription.
pub fn restriction(
    policies: &[Policy],
    class: Classification,
    is_live: bool,
    paper: Option<&Paper>,
    today: Date,
) -> laravel::Result<Option<String>> {
    if !class.is_scheduled() {
        return Ok(None);
    }
    let Some(policy) = policies.iter().find(|policy| policy.classification == class) else {
        return Ok(is_live.then(|| "The rules for this class aren’t set. See the compliance page.".to_owned()));
    };
    if !policy.allowed {
        return Ok(Some("This branch doesn’t sell medicines of this class.".to_owned()));
    }
    let Some(paper) = paper else {
        return Ok(None);
    };
    let expired = match policy.valid_days {
        Some(days) => days_after(paper.issued_on, days)? < today,
        None => false,
    };

    Ok([
        (expired, "The prescription is too old for this class."),
        (
            policy.needs_registration && !paper.has_registration,
            "The prescription lacks the prescriber’s registration number.",
        ),
        (
            policy.needs_address && !paper.has_address,
            "The prescription lacks the patient’s address.",
        ),
        (
            policy.needs_scan && !paper.has_scan,
            "Add a scan of the prescription first.",
        ),
    ]
    .into_iter()
    .find_map(|(missing, problem)| missing.then(|| problem.to_owned())))
}
