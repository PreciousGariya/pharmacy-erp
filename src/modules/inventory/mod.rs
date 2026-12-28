//! The stock ledger. Design: docs/adr/003-stock-ledger.md
//!
//! Every change of stock goes through this module, inside a transaction that began with
//! [`lock_medicines`]. It writes a movement, the balance and the cost together.
pub mod adjustments;
pub mod handlers;
pub mod opening;

use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Bucket {
    Saleable,
    Quarantine,
    Damaged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MovementKind {
    Opening,
    Adjustment,
    Move,
    Purchase,
    PurchaseReturn,
    TransferOut,
    TransferIn,
    Sale,
    SaleReturn,
    Disposal,
    WardIssue,
    WardReturn,
}

/// One place where stock of a batch lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub branch_id: i64,
    pub location_id: i64,
    pub batch_id: i64,
    pub bucket: Bucket,
}

/// The document line that moves stock. The database accepts each one once.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    pub tenant_id: i64,
    pub actor_user_id: i64,
    pub kind: MovementKind,
    pub reference_type: &'static str,
    pub reference_id: Option<i64>,
    pub line: i64,
    pub reason: Option<&'a str>,
}

/// Stock taken from one cost layer.
#[derive(Clone, Debug)]
pub struct Issued {
    pub movement_id: i64,
    pub cost_layer_id: i64,
    pub quantity: i64,
    pub unit_cost: Decimal,
}

/// Locks the stock of these medicines until the transaction ends. Always the first statement of a
/// posting: everyone locks in the same order, so postings wait for each other and never deadlock.
///
/// shortcut: a medicine is locked in all branches at once, lock per branch when sales queue on it.
pub async fn lock_medicines(tenant_id: i64, ids: &[i64]) -> laravel::Result<()> {
    let mut wanted = ids.to_vec();
    wanted.sort_unstable();
    wanted.dedup();
    if wanted.is_empty() {
        return Ok(());
    }

    let found = db::query!(
        "SELECT id FROM medicines WHERE tenant_id = {tenant_id} AND id IN ({...wanted}) ORDER BY id FOR UPDATE"
    )
    .select_as::<i64>()
    .await?;

    laravel::abort_unless(found.len() == wanted.len(), 404)
}

/// Locks the stock of the medicines these batches belong to.
pub async fn lock_batches(tenant_id: i64, batch_ids: &[i64]) -> laravel::Result<()> {
    if batch_ids.is_empty() {
        return Ok(());
    }
    let mut wanted = batch_ids.to_vec();
    wanted.sort_unstable();
    wanted.dedup();

    let batches = db::query!(
        "SELECT id, medicine_id FROM medicine_batches WHERE tenant_id = {tenant_id} AND id IN ({...wanted})"
    )
    .select_as::<(i64, i64)>()
    .await?;
    laravel::abort_unless(batches.len() == wanted.len(), 404)?;
    let medicines: Vec<_> = batches.into_iter().map(|(_, medicine_id)| medicine_id).collect();

    lock_medicines(tenant_id, &medicines).await
}

/// Adds stock with its cost as a new layer. Returns the layer's ID.
pub async fn receive(source: &Source<'_>, place: Place, quantity: i64, unit_cost: &Decimal) -> laravel::Result<i64> {
    positive(quantity)?;

    let (tenant_id, now) = (source.tenant_id, laravel::now());
    let reference_id = source.reference_id.or_abort(500)?;
    let layer_id: i64 = db::query!(
        "INSERT INTO cost_layers (tenant_id, branch_id, batch_id, quantity, remaining, unit_cost, reference_type,
             reference_id, created_at)
         VALUES ({tenant_id}, {place.branch_id}, {place.batch_id}, {quantity}, {quantity}, {unit_cost},
             {source.reference_type}, {reference_id}, {now})"
    )
    .insert_returning_id()
    .await?
    .or_abort(500)?;
    record(source, place, quantity, Some(layer_id), None).await?;

    Ok(layer_id)
}

/// Takes stock out, oldest cost first. Fails with a 409 when the place holds less.
pub async fn issue(source: &Source<'_>, place: Place, quantity: i64) -> laravel::Result<Vec<Issued>> {
    positive(quantity)?;

    let tenant_id = source.tenant_id;
    let layers = db::query!(
        "SELECT id, remaining, unit_cost FROM cost_layers
         WHERE tenant_id = {tenant_id} AND branch_id = {place.branch_id} AND batch_id = {place.batch_id}
           AND remaining > 0
         ORDER BY id FOR UPDATE"
    )
    .select_as::<(i64, i64, Decimal)>()
    .await?;

    let (mut left, mut issued) = (quantity, Vec::new());
    for (cost_layer_id, remaining, unit_cost) in layers {
        if left == 0 {
            break;
        }
        let take = left.min(remaining);
        left -= take;
        db::query!("UPDATE cost_layers SET remaining = remaining - {take} WHERE id = {cost_layer_id}")
            .update()
            .await?;
        let movement_id = record(source, place, -take, Some(cost_layer_id), None).await?;
        issued.push(Issued {
            movement_id,
            cost_layer_id,
            quantity: take,
            unit_cost,
        });
    }
    if left > 0 {
        return Err(not_enough());
    }

    Ok(issued)
}

/// Puts returned goods back into the cost layers they were issued from, and returns what they had cost.
/// `sold` is the reference type, ID and line that issued them. Fails with a 409 for more than it issued.
pub async fn restore(
    source: &Source<'_>,
    place: Place,
    sold: (&str, i64, i64),
    quantity: i64,
) -> laravel::Result<Decimal> {
    positive(quantity)?;

    let (tenant_id, (kind, id, line)) = (source.tenant_id, sold);
    let issued = db::query!(
        "SELECT m.id, m.cost_layer_id, l.unit_cost,
             CAST(-m.quantity - COALESCE((SELECT SUM(r.quantity) FROM stock_movements r WHERE r.reversal_of = m.id), 0)
                 AS SIGNED)
         FROM stock_movements m
         JOIN cost_layers l ON l.id = m.cost_layer_id
         WHERE m.tenant_id = {tenant_id} AND m.reference_type = {kind} AND m.reference_id = {id}
           AND m.reference_line = {line} AND m.quantity < 0
         ORDER BY m.id"
    )
    .select_as::<(i64, i64, Decimal, i64)>()
    .await?;

    let (mut left, mut cost) = (quantity, Decimal::from(0));
    for (movement_id, cost_layer_id, unit_cost, open) in issued {
        let take = left.min(open);
        if take < 1 {
            continue;
        }
        left -= take;
        cost += &unit_cost * &Decimal::from(take);
        db::query!("UPDATE cost_layers SET remaining = remaining + {take} WHERE id = {cost_layer_id}")
            .update()
            .await?;
        record(source, place, take, Some(cost_layer_id), Some(movement_id)).await?;
    }
    if left > 0 {
        laravel::abort!(409, "This is more than was issued.");
    }

    Ok(cost.round(2))
}

/// Moves stock between locations or buckets of one branch. Its cost stays the same.
pub async fn relocate(source: &Source<'_>, from: Place, to: Place, quantity: i64) -> laravel::Result<()> {
    positive(quantity)?;
    if from.branch_id != to.branch_id || from.batch_id != to.batch_id {
        return Err(laravel::Error::msg("a move stays within one branch and batch"));
    }

    record(source, from, -quantity, None, None).await?;
    record(source, to, quantity, None, None).await?;

    Ok(())
}

/// Writes one movement and its balance. Returns the movement's ID.
async fn record(
    source: &Source<'_>,
    place: Place,
    quantity: i64,
    cost_layer_id: Option<i64>,
    reversal_of: Option<i64>,
) -> laravel::Result<i64> {
    let (tenant_id, now) = (source.tenant_id, laravel::now());

    if quantity > 0 {
        db::query!(
            "INSERT INTO stock_balances (tenant_id, branch_id, location_id, batch_id, bucket, quantity)
             VALUES ({tenant_id}, {place.branch_id}, {place.location_id}, {place.batch_id}, {place.bucket}, {quantity})
             ON DUPLICATE KEY UPDATE quantity = quantity + {quantity}"
        )
        .statement()
        .await?;
    } else {
        let updated = db::query!(
            "UPDATE stock_balances SET quantity = quantity + {quantity}
             WHERE tenant_id = {tenant_id} AND branch_id = {place.branch_id} AND location_id = {place.location_id}
               AND batch_id = {place.batch_id} AND bucket = {place.bucket} AND quantity + {quantity} >= 0"
        )
        .update()
        .await?;
        if updated == 0 {
            return Err(not_enough());
        }
    }

    db::query!(
        "INSERT INTO stock_movements (tenant_id, branch_id, location_id, batch_id, bucket, quantity, kind,
             cost_layer_id, reference_type, reference_id, reference_line, reversal_of, actor_user_id, reason, created_at)
         VALUES ({tenant_id}, {place.branch_id}, {place.location_id}, {place.batch_id}, {place.bucket}, {quantity},
             {source.kind}, {cost_layer_id}, {source.reference_type}, {source.reference_id}, {source.line},
             {reversal_of}, {source.actor_user_id}, {source.reason}, {now})"
    )
    .insert_returning_id()
    .await?
    .or_abort(500)
}

fn positive(quantity: i64) -> laravel::Result<()> {
    if quantity < 1 {
        return Err(laravel::Error::msg("a posted quantity must be positive"));
    }

    Ok(())
}

fn not_enough() -> laravel::Error {
    laravel::abort_with(409, "There isn't enough stock.")
}

/// Stock that may be sold now, in the order to sell it.
#[derive(Clone, Debug, Serialize, db::FromRow)]
pub struct Lot {
    pub medicine_id: i64,
    pub batch_id: i64,
    pub location_id: i64,
    pub batch_no: String,
    pub expires_on: Date,
    pub mrp: Decimal,
    pub price: Decimal,
    pub price_quantity: i64,
    /// On hand, less what others have reserved.
    pub available: i64,
}

/// The saleable lots of these medicines in a branch: no expired, blocked, recalled or quarantined
/// stock, first expiry first. Reservations of `own` document count as available to it.
///
/// Call it after [`lock_medicines`]. It reads the latest committed rows, not the transaction's snapshot.
pub async fn saleable_lots(
    tenant_id: i64,
    branch_id: i64,
    medicine_ids: &[i64],
    today: Date,
    own: Option<(&str, i64)>,
) -> laravel::Result<Vec<Lot>> {
    if medicine_ids.is_empty() {
        return Ok(Vec::new());
    }

    let mut lots = db::query!(
        "SELECT b.medicine_id, b.id AS batch_id, s.location_id, b.batch_no, b.expires_on, b.mrp, b.price,
             b.price_quantity, s.quantity AS available
         FROM stock_balances s
         JOIN medicine_batches b ON b.id = s.batch_id
         JOIN locations l ON l.id = s.location_id
         WHERE s.tenant_id = {tenant_id} AND s.branch_id = {branch_id} AND s.bucket = 'saleable' AND s.quantity > 0
           AND b.medicine_id IN ({...medicine_ids}) AND b.status = 'active' AND b.expires_on >= {today}
           AND l.status = 'active'
         ORDER BY b.expires_on, b.id, s.location_id
         FOR SHARE"
    )
    .select_as::<Lot>()
    .await?;

    let now = laravel::now();
    let reserved = db::query!(
        "SELECT r.batch_id, r.location_id, r.quantity, r.reference_type, r.reference_id
         FROM stock_reservations r
         JOIN medicine_batches b ON b.id = r.batch_id
         WHERE r.tenant_id = {tenant_id} AND r.branch_id = {branch_id} AND r.expires_at > {now}
           AND b.medicine_id IN ({...medicine_ids})
         FOR SHARE"
    )
    .select_as::<(i64, i64, i64, String, i64)>()
    .await?;
    for (batch_id, location_id, quantity, kind, id) in reserved {
        if own == Some((kind.as_str(), id)) {
            continue;
        }
        if let Some(lot) = lots
            .iter_mut()
            .find(|lot| lot.batch_id == batch_id && lot.location_id == location_id)
        {
            lot.available -= quantity;
        }
    }
    lots.retain(|lot| lot.available > 0);

    Ok(lots)
}

/// Picks `quantity` of a medicine from `lots` in their order and takes it off them, so a second line
/// of the same medicine gets what is left. Returns `None`, changing nothing, when there isn't enough.
pub fn pick(lots: &mut [Lot], medicine_id: i64, batch_id: Option<i64>, quantity: i64) -> Option<Vec<(Lot, i64)>> {
    let eligible = |lot: &Lot| lot.medicine_id == medicine_id && batch_id.is_none_or(|id| id == lot.batch_id);
    let available: i64 = lots.iter().filter(|lot| eligible(lot)).map(|lot| lot.available).sum();
    if quantity < 1 || available < quantity {
        return None;
    }

    let (mut left, mut picked) = (quantity, Vec::new());
    for lot in lots.iter_mut().filter(|lot| eligible(lot)) {
        let take = left.min(lot.available);
        if take > 0 {
            picked.push((lot.clone(), take));
            lot.available -= take;
            left -= take;
        }
    }

    Some(picked)
}

/// Keeps picked stock for a document until `expires_at`. An expired reservation holds nothing.
pub async fn reserve(
    tenant_id: i64,
    branch_id: i64,
    reference: (&str, i64),
    picked: &[(Lot, i64)],
    expires_at: Timestamp,
) -> laravel::Result<()> {
    let (kind, id) = reference;
    for (lot, quantity) in picked {
        db::query!(
            "INSERT INTO stock_reservations (tenant_id, branch_id, location_id, batch_id, quantity, reference_type,
                 reference_id, expires_at)
             VALUES ({tenant_id}, {branch_id}, {lot.location_id}, {lot.batch_id}, {quantity}, {kind}, {id}, {expires_at})"
        )
        .insert()
        .await?;
    }

    Ok(())
}

pub async fn release(tenant_id: i64, reference: (&str, i64)) -> laravel::Result<()> {
    let (kind, id) = reference;
    db::query!(
        "DELETE FROM stock_reservations
         WHERE tenant_id = {tenant_id} AND reference_type = {kind} AND reference_id = {id}"
    )
    .delete()
    .await?;

    Ok(())
}

/// A batch in a branch whose balance, movements and cost layers disagree. There should never be one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, db::FromRow)]
pub struct Mismatch {
    pub branch_id: i64,
    pub batch_id: i64,
    pub balance: i64,
    pub movements: i64,
    pub cost_layers: i64,
}

/// Adds up the ledger again and compares it with the balances and the cost layers.
pub async fn reconcile(tenant_id: i64) -> laravel::Result<Vec<Mismatch>> {
    db::query!(
        "SELECT branch_id, batch_id, CAST(SUM(balance) AS SIGNED) AS balance,
             CAST(SUM(movements) AS SIGNED) AS movements, CAST(SUM(layers) AS SIGNED) AS cost_layers
         FROM (
             SELECT branch_id, batch_id, quantity AS balance, 0 AS movements, 0 AS layers
             FROM stock_balances WHERE tenant_id = {tenant_id}
             UNION ALL
             SELECT branch_id, batch_id, 0, quantity, 0 FROM stock_movements WHERE tenant_id = {tenant_id}
             UNION ALL
             SELECT branch_id, batch_id, 0, 0, remaining FROM cost_layers WHERE tenant_id = {tenant_id}
         ) AS ledger
         GROUP BY branch_id, batch_id
         HAVING balance <> movements OR balance <> cost_layers"
    )
    .select_as::<Mismatch>()
    .await
}

#[cfg(test)]
mod tests {
    use laravel::time::civil::date;

    use super::*;

    fn lot(batch_id: i64, available: i64) -> Lot {
        Lot {
            medicine_id: 1,
            batch_id,
            location_id: 1,
            batch_no: batch_id.to_string(),
            expires_on: date(2027, 1, 1),
            mrp: Decimal::from(10),
            price: Decimal::from(10),
            price_quantity: 1,
            available,
        }
    }

    #[test]
    fn picking_follows_the_order_and_never_takes_more_than_there_is() {
        let mut lots = vec![lot(7, 5), lot(3, 10)];
        let quantities = |picked: Vec<(Lot, i64)>| {
            picked
                .iter()
                .map(|(lot, take)| (lot.batch_id, *take))
                .collect::<Vec<_>>()
        };

        assert!(pick(&mut lots, 1, None, 16).is_none());
        assert_eq!(quantities(pick(&mut lots, 1, None, 8).unwrap()), [(7, 5), (3, 3)]);
        // The next line of the same medicine gets the rest...
        assert_eq!(quantities(pick(&mut lots, 1, None, 7).unwrap()), [(3, 7)]);
        assert!(pick(&mut lots, 1, None, 1).is_none());
        assert!(pick(&mut [lot(7, 5)], 1, Some(3), 1).is_none());
        assert!(pick(&mut [lot(7, 5)], 1, None, 0).is_none());
    }
}
