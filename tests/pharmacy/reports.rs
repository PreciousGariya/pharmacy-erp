use std::time::{Duration, Instant};

use app::modules::accounting::Account;
use app::modules::reports::{Report, exports};
use app::modules::users::User;
use laravel::numeric::Decimal;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{db, storage};

use crate::money::{account, customer, give_back, sell};
use crate::purchases::received;
use crate::support::tenant;
use crate::world::{World, id, only_id};

const YEAR: &str = "from=2026-01-01&to=2026-12-31";

async fn report(app: &Application, user: &User, path: &str) -> TestResponse {
    app.get(format!("/api/v1/reports/{path}")).acting_as(user).await
}

/// The total of a column.
fn total(report: &TestResponse, key: &str) -> Decimal {
    let body = report.json();
    let columns = body["columns"].as_array().unwrap();
    let index = columns.iter().position(|column| column["key"] == key).unwrap();

    body["totals"][index].as_str().unwrap().parse().unwrap()
}

/// A purchase with its invoice, two sales on account, a part payment, a return and a stock loss.
async fn trade(app: &Application, world: &World) -> laravel::Result<()> {
    world.open_drawers(app).await;
    let (receipt, batch) = received(app, world).await?;
    app.post("/api/v1/purchase-invoices")
        .acting_as(&world.buyer)
        .json(json!({
            "supplier_id": only_id("suppliers").await?, "invoice_no": "S-1", "invoiced_on": "2026-06-01",
            "total": "425.60", "receipt_ids": [receipt],
        }))
        .await
        .assert_created();
    let clinic = customer(world, app, "1000").await;
    sell(world, app, "one", 2, "30.00", Some(clinic))
        .await?
        .assert_created();
    let sale = sell(world, app, "two", 1, "0", Some(clinic)).await?;
    sale.assert_created();
    give_back(world, app, "back", &sale, 4).await;

    let loss = json!({
        "kind": "correction", "location_id": world.store(&world.asha.branch).await?, "reason": "=broken",
        "lines": [{ "batch_id": batch, "bucket": "saleable", "quantity": -3 }],
    });
    let loss = world
        .send(app, &world.keeper, "/inventory/adjustments", "loss", loss)
        .await;
    loss.assert_created();
    app.post(format!("/api/v1/inventory/adjustments/{}/decision", id(&loss)))
        .acting_as(&world.manager)
        .json(json!({ "approve": true }))
        .await
        .assert_no_content();

    Ok(())
}

#[laravel::test]
async fn every_total_equals_the_books(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-07-01T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let world = World::new("asha").await?;
    trade(&app, &world).await?;
    let zero = Decimal::from(0);

    for (key, column, account_of, sign) in [
        ("sales_by_day", "taxable", Account::Sales, -1),
        ("sales_by_day", "tax", Account::GstOutput, -1),
        ("sales_by_medicine", "taxable", Account::Sales, -1),
        ("sales_by_medicine", "cost", Account::CostOfGoods, 1),
        ("sales_documents", "tax", Account::GstOutput, -1),
        ("gst_on_sales", "taxable", Account::Sales, -1),
        ("gst_on_sales", "tax", Account::GstOutput, -1),
        ("gst_on_purchases", "tax", Account::GstInput, 1),
        ("stock_value", "value", Account::Stock, 1),
        ("stock_differences", "value", Account::StockDifferences, -1),
        ("customer_dues", "balance", Account::Receivable, 1),
        ("supplier_dues", "balance", Account::Payable, -1),
    ] {
        let shown = report(&app, &world.accountant, &format!("{key}?{YEAR}")).await;
        shown.assert_ok();
        let books = account(&world, account_of).await?;
        assert_ne!(books, zero, "{key} proves nothing");
        assert_eq!(total(&shown, column) * Decimal::from(sign), books, "{key}.{column}");
    }

    let day = report(&app, &world.accountant, &format!("sales_by_day?{YEAR}")).await;
    let result = report(&app, &world.accountant, &format!("profit_and_loss?{YEAR}")).await;
    let expected = total(&day, "taxable")
        - account(&world, Account::CostOfGoods).await?
        - account(&world, Account::StockDifferences).await?;
    assert_eq!(total(&result, "amount"), expected);
    let paid = report(&app, &world.accountant, &format!("payments_by_mode?{YEAR}")).await;
    assert_eq!(total(&paid, "net"), "30".parse()?);
    let received = report(&app, &world.accountant, &format!("purchases?{YEAR}")).await;
    assert_eq!(total(&received, "taxable"), "380".parse()?);

    // The books of another day hold nothing of it...
    let before = report(&app, &world.accountant, "sales_by_day?from=2026-06-01&to=2026-06-30").await;
    assert_eq!(before.json()["count"], 0);
    // Money older than 90 days moves to the last column...
    app.travel_to("2026-12-01T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let dues = report(&app, &world.accountant, &format!("customer_dues?{YEAR}")).await;
    assert_eq!(total(&dues, "older"), total(&dues, "balance"));
    let expiring = report(&app, &world.accountant, "expiring_stock?from=2026-01-01&to=2026-12-31").await;
    assert_eq!(expiring.json()["count"], 0);
    let expiring = report(&app, &world.accountant, "expiring_stock?from=2026-01-01&to=2031-01-01").await;
    assert_ne!(expiring.json()["count"], 0);

    Ok(())
}

#[laravel::test]
async fn a_report_shows_only_what_the_reader_may_see(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-07-01T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let world = World::new("asha").await?;
    trade(&app, &world).await?;
    let auditor = world.asha.member("Auditor", None).await?.0;
    let path = |key: &str| format!("{key}?{YEAR}");

    report(&app, &world.cashier, &path("sales_by_day"))
        .await
        .assert_forbidden();
    for key in [
        "gst_on_purchases",
        "purchases",
        "profit_and_loss",
        "customer_dues",
        "scheduled_medicines",
    ] {
        report(&app, &auditor, &path(key)).await.assert_forbidden();
    }
    report(&app, &world.manager, &path("audit_trail"))
        .await
        .assert_forbidden();
    report(&app, &auditor, &path("audit_trail")).await.assert_ok();
    report(&app, &auditor, &path("no_such_report")).await.assert_not_found();
    report(&app, &auditor, "sales_by_day?from=2024-01-01&to=2026-01-01")
        .await
        .assert_unprocessable();
    for key in ["sales_by_medicine", "stock_value"] {
        let costly = report(&app, &world.manager, &path(key)).await.json().to_string();
        let plain = report(&app, &auditor, &path(key)).await;
        plain.assert_ok();
        let plain = plain.json().to_string();
        for word in ["\"cost\"", "\"value\"", "margin"] {
            assert!(!plain.contains(word), "{key} shows {word}");
        }
        assert!(costly.contains("Cost"), "{key}");
    }

    // Another branch, and another tenant...
    let second = world.asha.add_branch("SECOND").await?;
    let there = world.asha.member("Branch manager", Some(&second)).await?.0;
    for path in [path("sales_by_day"), format!("sales_by_day?{YEAR}&all_branches=true")] {
        let shown = report(&app, &there, &path).await;
        shown.assert_ok();
        assert_eq!(
            (shown.json()["count"].as_i64(), shown.json()["branches"].as_i64()),
            (Some(0), Some(1))
        );
    }
    let both = report(&app, &auditor, &format!("sales_by_day?{YEAR}&all_branches=true")).await;
    assert_eq!(
        (both.json()["count"].as_i64(), both.json()["branches"].as_i64()),
        (Some(1), Some(2))
    );
    let birch = tenant("birch").await?;
    for key in ["sales_by_day", "stock_value", "sales_documents", "audit_trail"] {
        let shown = report(&app, &birch.admin, &path(key)).await;
        shown.assert_ok();
        assert!(!shown.json().to_string().contains("Brand"), "{key}");
        if key != "audit_trail" {
            assert_eq!(shown.json()["count"], 0, "{key}");
        }
    }

    Ok(())
}

async fn export(world: &World, app: &Application, user: &User, key: &str, name: &str, format: &str) -> TestResponse {
    let body = json!({ "from": "2026-01-01", "to": "2026-12-31", "all_branches": false, "format": format });

    world
        .send(app, user, &format!("/reports/{name}/exports"), key, body)
        .await
}

#[laravel::test]
async fn an_export_holds_the_report_for_its_owner_alone(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    app.travel_to("2026-07-01T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let world = World::new("asha").await?;
    trade(&app, &world).await?;

    export(&world, &app, &world.manager, "no", "stock_value", "csv")
        .await
        .assert_forbidden();
    let made = export(&world, &app, &world.accountant, "csv", "stock_differences", "csv").await;
    made.assert_created();
    let again = export(&world, &app, &world.accountant, "csv", "stock_differences", "csv").await;
    assert_eq!(id(&made), id(&again));
    app.assert_database_count("report_exports", 1).await;

    let listed = app.get("/api/v1/report-exports").acting_as(&world.accountant).await;
    listed.assert_json_path("data.0.status", json!("ready"));
    let file = format!("/api/v1/report-exports/{}", id(&made));
    let got = app.get(&file).acting_as(&world.accountant).await;
    got.assert_ok();
    let text = got.text();
    assert!(text.contains("\"'=broken\"") && text.contains(",-3,"), "{text}");
    assert!(text.contains("\"2026-07-01 11:30\""), "{text}");
    let path = format!("tenants/{}/exports/{}", world.tenant_id(), id(&made));
    assert!(!String::from_utf8_lossy(&storage::get(&path).await?).contains("broken"));

    let book = export(&world, &app, &world.accountant, "xlsx", "sales_by_day", "xlsx").await;
    let got = app
        .get(format!("/api/v1/report-exports/{}", id(&book)))
        .acting_as(&world.accountant)
        .await;
    got.assert_ok();
    assert!(got.bytes().starts_with(b"PK"));

    for user in [&world.manager, &tenant("birch").await?.admin] {
        app.get(&file).acting_as(user).await.assert_not_found();
    }
    app.assert_database_has(
        "audit_events",
        json!({ "action": "report.downloaded", "target_id": id(&made) }),
    )
    .await;

    // Without the permission, not even one's own file...
    db::query!("DELETE FROM role_permissions WHERE permission = 'finance.cost.view'")
        .delete()
        .await?;
    app.get(&file).acting_as(&world.accountant).await.assert_forbidden();

    app.travel_to("2026-07-08T06:00:01Z".parse::<laravel::time::Timestamp>()?);
    app.get(&file).acting_as(&world.accountant).await.assert_not_found();
    exports::prune().await?;
    assert!(!storage::exists(&path).await?);
    app.assert_database_missing("report_exports", json!({ "status": "ready" }))
        .await;

    Ok(())
}

fn volume_app() -> Application {
    app::testing::committed(app::testing::configure(), "report_volume").create()
}

/// No report may take longer over a year of 100,000 sales. It needs a minute, so it runs on request.
const BUDGET: Duration = Duration::from_secs(3);

#[laravel::test(app = volume_app)]
#[ignore = "run with: cargo test --test pharmacy volume -- --ignored --nocapture"]
async fn reports_over_a_large_volume_stay_in_their_budget(app: Application) -> laravel::Result<()> {
    app.command("migrate:fresh --force").await.assert_successful();
    let world = World::new("asha").await?;
    let (tenant_id, branch_id, user_id) = (world.tenant_id(), world.asha.branch.id, world.accountant.id);
    let store = world.store(&world.asha.branch).await?;
    db::query!("CREATE TABLE n (n INT PRIMARY KEY)").statement().await?;
    db::query!(
        "INSERT INTO n WITH d AS (SELECT 0 d UNION SELECT 1 UNION SELECT 2 UNION SELECT 3 UNION SELECT 4 UNION SELECT 5
             UNION SELECT 6 UNION SELECT 7 UNION SELECT 8 UNION SELECT 9)
         SELECT 1 + a.d + 10 * b.d + 100 * c.d + 1000 * e.d + 10000 * f.d FROM d a, d b, d c, d e, d f"
    )
    .statement()
    .await?;
    // Fresh tables, so row number and ID are the same...
    db::query!(
        "INSERT INTO medicines (id, tenant_id, sku, name, form, classification, prescription_required, cold_chain, status)
         SELECT n, {tenant_id}, n, CONCAT('Medicine ', n), 'tablet', 'over_the_counter', 0, 0, 'active' FROM n
         WHERE n <= 5000"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO medicine_units (tenant_id, medicine_id, name, quantity, saleable)
         SELECT {tenant_id}, n, 'tablet', 1, 1 FROM n WHERE n <= 5000"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO medicine_batches (id, tenant_id, medicine_id, batch_no, expiry_printed, expires_on, mrp, price,
             price_quantity, status)
         SELECT n, {tenant_id}, 1 + n % 5000, n, '12/2030', '2030-12-31', 5, 5, 1, 'active' FROM n WHERE n <= 20000"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO cost_layers (tenant_id, branch_id, batch_id, quantity, remaining, unit_cost, reference_type,
             reference_id, created_at)
         SELECT {tenant_id}, {branch_id}, n, 100, 50, 2.5, 'test', n, NOW() FROM n WHERE n <= 20000"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO customers (id, tenant_id, name, credit_limit, status)
         SELECT n, {tenant_id}, CONCAT('Customer ', n), 0, 'active' FROM n WHERE n <= 1000"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO sales (id, tenant_id, branch_id, customer_id, number, sold_on, seller, discount, taxable, tax, total,
             sold_by, created_at)
         SELECT n, {tenant_id}, {branch_id}, IF(n % 5, NULL, 1 + n % 1000), n, '2026-01-01' + INTERVAL n % 365 DAY, '{{}}',
             0, 100, 12, 112, {user_id}, NOW() FROM n"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO sale_items (tenant_id, sale_id, line, medicine_id, batch_id, location_id, medicine_name, hsn_code,
             classification, unit_name, unit_quantity, quantity, returned, mrp, price, price_quantity, discount_percent,
             gst_rate, taxable, tax, total, cost)
         SELECT {tenant_id}, n.n, l.n, 1 + (n.n * l.n) % 5000, 1 + n.n % 20000, {store}, 'Medicine', 3000 + n.n % 50,
             'over_the_counter', 'tablet', 1, 10, 0, 5, 5, 1, 0, 12, 50, 6, 56, 25
         FROM n JOIN n l ON l.n <= 2"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO payments (id, tenant_id, branch_id, direction, mode, status, amount, created_by)
         SELECT n, {tenant_id}, {branch_id}, 'in', IF(n % 2, 'cash', 'upi'), 'confirmed', 112, {user_id} FROM n"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO journal_entries (id, tenant_id, branch_id, entry_date, reference_type, reference_id, narration,
             created_at)
         SELECT n, {tenant_id}, {branch_id}, '2026-01-01' + INTERVAL n % 365 DAY, 'sale', n, 'Sale', NOW() FROM n
         UNION ALL
         SELECT 100000 + n, {tenant_id}, {branch_id}, '2026-01-01' + INTERVAL n % 365 DAY, 'payment', n, 'Payment', NOW()
         FROM n"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO journal_lines (tenant_id, journal_entry_id, customer_id, account, debit, credit)
         SELECT {tenant_id}, n, IF(n % 5, NULL, 1 + n % 1000), 'receivable', 112, 0 FROM n
         UNION ALL SELECT {tenant_id}, n, NULL, 'sales', 0, 100 FROM n
         UNION ALL SELECT {tenant_id}, n, NULL, 'gst_output', 0, 12 FROM n"
    )
    .statement()
    .await?;

    let mut slow = Vec::new();
    for report_key in Report::VARIANTS {
        let key = json!(report_key).as_str().unwrap().to_owned();
        let user = match report_key {
            Report::AuditTrail | Report::ScheduledMedicines => continue,
            _ => &world.accountant,
        };
        let dates = if *report_key == Report::SalesDocuments {
            // A year of invoices is more than one export takes...
            report(&app, user, &format!("{key}?{YEAR}"))
                .await
                .assert_unprocessable();
            "from=2026-01-01&to=2026-06-30"
        } else {
            YEAR
        };
        let begun = Instant::now();
        let shown = report(&app, user, &format!("{key}?{dates}")).await;
        let took = begun.elapsed();
        shown.assert_ok();
        println!("{key}: {} rows in {} ms", shown.json()["count"], took.as_millis());
        if took > BUDGET {
            slow.push(key);
        }
    }
    assert!(slow.is_empty(), "over budget: {slow:?}");

    Ok(())
}
