use app::modules::accounting::{self, Account, Party};
use app::modules::inventory::{Bucket, reconcile};
use app::shared::signature::sign;
use app::testing::GATEWAY_SECRET;
use laravel::db;
use laravel::numeric::Decimal;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

use crate::purchases::received;
use crate::world::{World, id, only_id};

pub async fn account(world: &World, account: Account) -> laravel::Result<Decimal> {
    let tenant_id = world.tenant_id();
    let sum = db::query!(
        "SELECT COALESCE(SUM(debit - credit), 0) FROM journal_lines
         WHERE tenant_id = {tenant_id} AND account = {account}"
    )
    .scalar::<Decimal>()
    .await?;

    Ok(sum.unwrap())
}

pub async fn customer(world: &World, app: &Application, limit: &str) -> i64 {
    let created = app
        .post("/api/v1/customers")
        .acting_as(&world.accountant)
        .json(json!({ "name": "Regular", "phone": "99", "credit_limit": limit, "status": "active" }))
        .await;
    created.assert_created();

    id(&created)
}

/// Sells `strips` at 50.00 each. What isn't paid is on the customer's account.
pub async fn sell(
    world: &World,
    app: &Application,
    key: &str,
    strips: i64,
    paid: &str,
    customer_id: Option<i64>,
) -> laravel::Result<TestResponse> {
    let medicine_id = only_id("medicines").await?;
    let payments = if paid == "0" {
        json!([])
    } else {
        json!([{ "mode": "cash", "amount": paid }])
    };
    let body = json!({
        "items": [{ "medicine_id": medicine_id, "unit_id": world.unit(medicine_id, "strip").await?, "quantity": strips }],
        "expected_total": format!("{}.00", strips * 50), "customer_id": customer_id, "payments": payments,
    });

    Ok(world.send(app, &world.cashier, "/sales", key, body).await)
}

pub async fn give_back(world: &World, app: &Application, key: &str, sale: &TestResponse, quantity: i64) -> i64 {
    let line = json!({
        "sale_item_id": sale.json()["data"]["items"][0]["id"], "quantity": quantity, "bucket": "quarantine",
    });
    let path = format!("/sales/{}/returns", id(sale));
    let body = json!({ "reason": "unopened", "lines": [line] });
    let returned = world.send(app, &world.manager, &path, key, body).await;
    returned.assert_created();

    id(&returned)
}

#[laravel::test]
async fn every_document_reaches_balanced_books(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    world.open_drawers(&app).await;
    let (receipt, batch) = received(&app, &world).await?;
    let supplier = only_id("suppliers").await?;
    assert_eq!(account(&world, Account::GoodsNotInvoiced).await?, "-380".parse()?);

    let invoice = app
        .post("/api/v1/purchase-invoices")
        .acting_as(&world.buyer)
        .json(json!({
            "supplier_id": supplier, "invoice_no": "INV-1", "invoiced_on": "2026-01-02", "total": "425.60",
            "receipt_ids": [receipt],
        }))
        .await;
    invoice.assert_created();
    assert_eq!(account(&world, Account::GoodsNotInvoiced).await?, "0".parse()?);
    let item = only_id("goods_receipt_items").await?;
    let store = world.store(&world.asha.branch).await?;
    let back = json!({
        "goods_receipt_id": receipt, "reason": "short dated",
        "lines": [{ "goods_receipt_item_id": item, "location_id": store, "bucket": "saleable", "quantity": 11 }],
    });
    world
        .send(&app, &world.buyer, "/purchase-returns", "back", back)
        .await
        .assert_created();

    // The supplier gets what is open on the invoice, not a rupee more...
    let pay = async |key: &str, amount: &str| {
        let body = json!({
            "direction": "out", "supplier_id": supplier,
            "tender": { "mode": "bank_transfer", "amount": amount, "reference": "NEFT-1" },
            "allocations": [{ "document": "purchase_invoice", "id": id(&invoice), "amount": amount }],
        });
        world.send(&app, &world.accountant, "/payments", key, body).await
    };
    pay("much", "383.05").await.assert_conflict();
    pay("exact", "383.04").await.assert_created();
    pay("again", "0.01").await.assert_conflict();
    assert_eq!(account(&world, Account::Payable).await?, "0".parse()?);

    // A sale partly on credit, then goods back, then money on account...
    let regular = customer(&world, &app, "100").await;
    let sale = sell(&world, &app, "credit", 2, "40.00", Some(regular)).await?;
    sale.assert_created();
    sell(&world, &app, "too-much", 1, "0", Some(regular))
        .await?
        .assert_conflict();
    sell(&world, &app, "stranger", 1, "0", None)
        .await?
        .assert_unprocessable();
    let returned = give_back(&world, &app, "half", &sale, 10).await;
    let refund = async |key: &str, return_id: i64, amount: &str| {
        let body = json!({ "mode": "cash", "amount": amount });
        world
            .send(
                &app,
                &world.accountant,
                &format!("/sale-returns/{return_id}/refunds"),
                key,
                body,
            )
            .await
    };
    // The customer still owes 10.00 on the sale, so there's nothing to give back...
    refund("early", returned, "1.00").await.assert_conflict();
    let money = async |key: &str, user, direction: &str, amount: &str, allocated: &str| {
        let body = json!({
            "direction": direction, "customer_id": regular, "tender": { "mode": "cash", "amount": amount },
            "allocations": if allocated == "0" { json!([]) } else {
                json!([{ "document": "sale", "id": id(&sale), "amount": allocated }])
            },
        });
        world.send(&app, user, "/payments", key, body).await
    };
    money("over", &world.cashier, "in", "30.00", "10.01")
        .await
        .assert_conflict();
    money("account", &world.cashier, "in", "30.00", "10.00")
        .await
        .assert_created();
    money("greedy", &world.accountant, "out", "20.01", "0")
        .await
        .assert_conflict();
    money("cashier", &world.cashier, "out", "5.00", "0")
        .await
        .assert_forbidden();
    assert_eq!(
        accounting::balance(world.tenant_id(), Party::Customer(regular)).await?,
        "-20".parse()?
    );

    // A cash sale returned in full: 50.00 back, once...
    let cash = sell(&world, &app, "cash", 1, "50.00", None).await?;
    let returned = give_back(&world, &app, "full", &cash, 10).await;
    refund("over", returned, "50.01").await.assert_conflict();
    refund("part", returned, "20.00").await.assert_created();
    refund("rest", returned, "30.00").await.assert_created();
    refund("more", returned, "0.01").await.assert_conflict();

    let lost = app
        .post("/api/v1/inventory/adjustments")
        .acting_as(&world.keeper)
        .json(json!({
            "kind": "correction", "location_id": store, "reason": "broken",
            "lines": [{ "batch_id": batch, "bucket": "saleable", "quantity": -5 }],
        }))
        .await;
    app.post(format!("/api/v1/inventory/adjustments/{}/decision", id(&lost)))
        .acting_as(&world.manager)
        .json(json!({ "approve": true }))
        .await
        .assert_no_content();

    // 110 came, 11 went back, 30 sold and 20 returned, 5 broke: 84 tablets at 3.454545...
    let tenant_id = world.tenant_id();
    assert_eq!(accounting::unbalanced(tenant_id).await?, Vec::<i64>::new());
    assert_eq!(reconcile(tenant_id).await?, []);
    let held = db::query!("SELECT SUM(remaining * unit_cost) FROM cost_layers WHERE tenant_id = {tenant_id}")
        .scalar::<Decimal>()
        .await?
        .unwrap();
    let drift = (account(&world, Account::Stock).await? - &held).abs();
    assert!(drift < "0.05".parse()?, "{drift} apart from {held}");
    assert_eq!(account(&world, Account::Cash).await?, "70".parse()?);
    let report = app
        .get("/api/v1/accounting/trial-balance?from=2026-01-01&to=2099-01-01")
        .acting_as(&world.accountant)
        .await;
    report.assert_ok().assert_json_path("unbalanced", json!([]));
    let sum = report.json()["data"]
        .as_array()
        .unwrap()
        .iter()
        .fold(Decimal::from(0), |sum, row| {
            sum + row["balance"].as_str().unwrap().parse::<Decimal>().unwrap()
        });
    assert_eq!(sum, Decimal::from(0));
    app.get("/api/v1/accounting/trial-balance?from=2026-01-01&to=2099-01-01")
        .acting_as(&world.cashier)
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn cash_belongs_to_a_shift_that_someone_else_accepts(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    received(&app, &world).await?;
    sell(&world, &app, "early", 1, "50.00", None).await?.assert_conflict();
    app.assert_database_count("sales", 0).await;

    world.open_drawers(&app).await;
    app.post("/api/v1/cash-shifts")
        .acting_as(&world.cashier)
        .json(json!({ "opening_cash": "0" }))
        .await
        .assert_conflict();
    sell(&world, &app, "sale", 1, "50.00", None).await?.assert_created();
    let shift = async |key: &str, kind: &str, amount: &str| {
        let body = json!({ "kind": kind, "amount": amount, "reason": "test" });
        world
            .send(&app, &world.cashier, "/cash-shifts/movements", key, body)
            .await
    };
    shift("drop", "to_bank", "150.01").await.assert_conflict();
    shift("drop", "to_bank", "120.00").await.assert_created();
    shift("tea", "expense", "10.00").await.assert_created();

    let close = async |counted: &str, notes: Value| {
        app.post("/api/v1/cash-shifts/close")
            .acting_as(&world.cashier)
            .json(json!({ "counted_cash": counted, "notes": notes }))
            .await
    };
    close("15.00", json!(null)).await.assert_unprocessable();
    let closed = close("15.00", json!("wrong change")).await;
    closed.assert_ok().assert_json_path("data.difference", json!("-5.0000"));
    close("15.00", json!("again")).await.assert_conflict();
    assert_eq!(account(&world, Account::CashDifferences).await?, "5".parse()?);

    let approve = async |user| {
        app.post(format!("/api/v1/cash-shifts/{}/approval", id(&closed)))
            .acting_as(user)
            .await
    };
    approve(&world.cashier).await.assert_forbidden();
    approve(&world.manager).await.assert_no_content();
    approve(&world.manager).await.assert_conflict();
    // The cashier sees their own shift, and an approver everyone's...
    for (user, shifts) in [(&world.cashier, 1), (&world.manager, 3)] {
        let list = app.get("/api/v1/cash-shifts").acting_as(user).await;
        assert_eq!(list.json()["data"].as_array().unwrap().len(), shifts);
    }

    Ok(())
}

#[laravel::test]
async fn an_online_payment_counts_once_its_provider_says_so(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    received(&app, &world).await?;
    let regular = customer(&world, &app, "100").await;
    let sale = sell(&world, &app, "sale", 1, "0", Some(regular)).await?;
    sale.assert_created();
    let open = async || {
        let list = app
            .get(format!("/api/v1/open-documents?customer_id={regular}"))
            .acting_as(&world.accountant)
            .await;
        list.json()["data"][0]["open"].clone()
    };
    let ask = async |key: &str| {
        let body = json!({ "customer_id": regular, "sale_id": id(&sale), "amount": "50.00" });
        let asked = world.send(&app, &world.cashier, "/payments/online", key, body).await;
        asked.assert_created();
        id(&asked)
    };
    let tell = async |secret: &str, event: &str, payment: i64, status: &str, amount: &str| {
        let body = json!({
            "event_id": event, "reference": format!("sandbox-{payment}"), "status": status, "amount": amount,
            "currency": "INR",
        })
        .to_string();
        app.post("/api/v1/payment-webhooks/sandbox")
            .header("x-signature", sign(secret, body.as_bytes()).unwrap())
            .header("content-type", "application/json")
            .body(body)
            .await
    };
    let status = async |payment: i64| {
        db::query!("SELECT status FROM payments WHERE id = {payment}")
            .scalar::<String>()
            .await
            .map(Option::unwrap)
    };

    let payment = ask("first").await;
    assert_eq!(open().await, "50.0000");
    assert_eq!(account(&world, Account::Bank).await?, "0".parse()?);

    // Neither a stranger nor a wrong amount pays it, and nobody can enter it by hand...
    tell("guess", "e1", payment, "captured", "50.00")
        .await
        .assert_unauthorized();
    tell(GATEWAY_SECRET, "e2", payment, "captured", "5.00")
        .await
        .assert_no_content();
    assert_eq!(status(payment).await?, "pending");
    let by_hand = json!({
        "direction": "in", "customer_id": regular, "allocations": [],
        "tender": { "mode": "online", "amount": "50.00", "reference": "x" },
    });
    world
        .send(&app, &world.cashier, "/payments", "hand", by_hand)
        .await
        .assert_unprocessable();
    assert_eq!(open().await, "50.0000");

    // The real message, three times, and a late failure...
    for event in ["e3", "e3", "e4"] {
        tell(GATEWAY_SECRET, event, payment, "captured", "50.00")
            .await
            .assert_no_content();
    }
    tell(GATEWAY_SECRET, "e5", payment, "failed", "50.00")
        .await
        .assert_no_content();
    assert_eq!(status(payment).await?, "captured");
    assert_eq!(open().await, json!(null));
    assert_eq!(account(&world, Account::Bank).await?, "50".parse()?);
    app.assert_database_count("payment_allocations", 1).await;
    assert_eq!(accounting::unbalanced(world.tenant_id()).await?, Vec::<i64>::new());

    app.post("/api/v1/payment-webhooks/other")
        .body("{}")
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn closed_books_stay_closed_and_entries_by_hand_are_reversed(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    app.travel_to("2026-12-28T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let entry = async |key: &str, date: &str, account: &str, credit: &str| {
        let body = json!({
            "date": date, "narration": "Rent",
            "lines": [{ "account": account, "debit": "500" }, { "account": "bank", "debit": credit }],
        });
        world.send(&app, &world.accountant, "/journal-entries", key, body).await
    };
    entry("uneven", "2026-12-01", "expenses", "-499")
        .await
        .assert_unprocessable();
    entry("control", "2026-12-01", "receivable", "-500")
        .await
        .assert_unprocessable();
    let rent = entry("rent", "2026-12-01", "expenses", "-500").await;
    rent.assert_created();
    for expected in [201, 409] {
        let reversed = app
            .post(format!("/api/v1/journal-entries/{}/reversal", id(&rent)))
            .acting_as(&world.accountant)
            .await;
        assert_eq!(reversed.status().as_u16(), expected);
    }
    assert_eq!(account(&world, Account::Expenses).await?, "0".parse()?);

    // Closing concerns every branch, so a role in one branch isn't enough...
    let close = async |user, through: Value| {
        app.put("/api/v1/accounting/closed-through")
            .acting_as(user)
            .json(json!({ "through": through, "reason": "November is filed" }))
            .await
    };
    close(&world.accountant, json!("2026-12-27")).await.assert_forbidden();
    let (head, _) = world.asha.member("Accountant", None).await?;
    close(&head, json!("2026-12-28")).await.assert_unprocessable();
    close(&head, json!("2026-12-27")).await.assert_no_content();
    entry("late", "2026-12-27", "expenses", "-500").await.assert_conflict();
    entry("today", "2026-12-28", "expenses", "-500").await.assert_created();
    close(&head, json!(null)).await.assert_no_content();
    entry("late", "2026-12-27", "expenses", "-500").await.assert_created();

    Ok(())
}

#[laravel::test]
async fn a_cashier_gives_no_credit_and_other_tenants_have_no_customers(app: Application) -> laravel::Result<()> {
    let (world, other) = (World::new("asha").await?, World::new("birch").await?);
    let regular = customer(&world, &app, "100").await;
    let body = |limit: &str| json!({ "name": "Regular", "credit_limit": limit, "status": "active" });
    let edit = async |user, limit: &str| {
        app.put(format!("/api/v1/customers/{regular}"))
            .acting_as(user)
            .json(body(limit))
            .await
    };
    edit(&world.cashier, "100").await.assert_no_content();
    edit(&world.cashier, "101").await.assert_forbidden();
    edit(&other.accountant, "100").await.assert_not_found();
    app.get(format!("/api/v1/customers/{regular}/ledger"))
        .acting_as(&other.accountant)
        .await
        .assert_not_found();
    let list = app.get("/api/v1/customers").acting_as(&other.accountant).await;
    list.assert_ok().assert_json_path("data", json!([]));

    received(&app, &other).await?;
    let medicine_id = db::query!("SELECT id FROM medicines").scalar::<i64>().await?.unwrap();
    let stolen = json!({
        "items": [{
            "medicine_id": medicine_id, "unit_id": other.unit(medicine_id, "strip").await?, "quantity": 1,
        }],
        "expected_total": "50.00", "customer_id": regular, "payments": [],
    });
    other
        .send(&app, &other.cashier, "/sales", "stolen", stolen)
        .await
        .assert_unprocessable();
    let batch = only_id("medicine_batches").await?;
    assert_eq!(other.on_hand(&other.asha.branch, batch, Bucket::Saleable).await?, 110);

    Ok(())
}
