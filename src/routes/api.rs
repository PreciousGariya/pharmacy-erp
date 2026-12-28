use laravel::auth::{Authenticate, RequirePassword};
use laravel::db;
use laravel::http::middleware::Throttle;
use laravel::prelude::*;
use serde_json::json;

use crate::modules::auth::two_factor;
use crate::modules::{
    accounting, ai, audit, auth, batches, branches, catalogue, compliance, customers, expiry, hmis, inventory,
    medicines, notifications, payments, prescriptions, purchases, rbac, reports, saas, sales, stock_transfers,
    suppliers, tenants, users, wards, warehouse,
};

pub fn routes(route: &mut Router) {
    route.get("/version", async || {
        Json(json!({ "version": env!("CARGO_PKG_VERSION") }))
    });

    // For load balancers: `/up` answers even while the database is away...
    route.get("/ready", ready);

    // The provider's signature stands in for a session...
    route
        .post("/payment-webhooks/{provider}", payments::gateway::webhook)
        .middleware(Throttle::per_minute(300).bucket("payment-webhooks"));

    // So does a hospital's...
    route
        .middleware(Throttle::per_minute(600).bucket("integrations"))
        .group(|route| {
            route.post("/integrations/hmis/events", hmis::service::receive);
            route.get("/integrations/hmis/feed", hmis::service::feed);
        });

    // Anyone may look at an open shop and ask it for goods...
    route
        .middleware(Throttle::per_minute(60).bucket("shops"))
        .group(|route| {
            route.get("/shops/{slug}", catalogue::shop::show);
            route.post("/shop-orders/status", catalogue::shop::status);
            route.post("/shop-orders/cancellation", catalogue::shop::cancel);
        });
    route
        .post("/shops/{slug}/orders", catalogue::shop::store)
        .middleware(Throttle::per_minute(5).bucket("shop-orders"));

    route.middleware(Authenticate).group(|route| {
        route.post("/auth/logout", auth::handlers::logout);
        route.get("/me", auth::handlers::me);
        route.put("/me/context", auth::handlers::choose_context);

        route
            .post("/auth/confirm-password", two_factor::confirm_password)
            .middleware(Throttle::per_minute(5).bucket("confirm-password"));
        route.middleware(RequirePassword::within(15.minutes())).group(|route| {
            route.get("/me/two-factor", two_factor::show);
            route.post("/me/two-factor", two_factor::enable);
            route.delete("/me/two-factor", two_factor::disable);
            route.post("/me/two-factor/confirm", two_factor::confirm);
            route.post("/me/two-factor/recovery-codes", two_factor::regenerate_recovery_codes);
        });

        route.get("/company", tenants::company::show);
        route.put("/company", tenants::company::update);
        route.post("/company/logo", tenants::company::store_logo);
        route.delete("/company/logo", tenants::company::remove_logo);
        route.get("/company/logos/{id}", tenants::company::logo);
        route.get("/branches", branches::handlers::index);
        route.post("/branches", branches::handlers::store);
        route.patch("/branches/{id}", branches::handlers::update);

        route.get("/members", users::handlers::index);
        route.post("/members", users::handlers::store);
        route.patch("/members/{id}", users::handlers::update);

        route.get("/roles", rbac::handlers::index);
        route.post("/roles", rbac::handlers::store);
        route.patch("/roles/{id}", rbac::handlers::update);

        route.get("/medicines", medicines::handlers::index);
        route.post("/medicines", medicines::handlers::store);
        route.post("/medicines/import-preview", medicines::import::preview);
        route.post("/medicines/imports", medicines::import::store);
        route.get("/medicines/{id}", medicines::handlers::show);
        route.put("/medicines/{id}", medicines::handlers::update);
        route.get("/medicines/{id}/batches", batches::handlers::index);
        route.post("/medicines/{id}/batches", batches::handlers::store);
        route.patch("/batches/{id}", batches::handlers::update);

        route.get("/locations", warehouse::handlers::index);
        route.post("/locations", warehouse::handlers::store);
        route.patch("/locations/{id}", warehouse::handlers::update);

        route.get("/inventory/balances", inventory::handlers::balances);
        route.get("/inventory/movements", inventory::handlers::movements);
        route.post("/inventory/moves", inventory::handlers::move_stock);
        route.get("/inventory/reconciliation", inventory::handlers::reconciliation);
        route.get("/inventory/adjustments", inventory::adjustments::index);
        route.post("/inventory/adjustments", inventory::adjustments::store);
        route.get("/inventory/adjustments/{id}/lines", inventory::adjustments::show_lines);
        route.post("/inventory/opening-stock/import-preview", inventory::opening::preview);
        route.post("/inventory/opening-stock/imports", inventory::opening::store);
        route.post("/inventory/adjustments/{id}/decision", inventory::adjustments::decide);

        route.get("/suppliers", suppliers::handlers::index);
        route.post("/suppliers", suppliers::handlers::store);
        route.put("/suppliers/{id}", suppliers::handlers::update);

        route.get("/purchase-orders", purchases::orders::index);
        route.post("/purchase-orders", purchases::orders::store);
        route.post("/purchase-orders/{id}/decision", purchases::orders::decide);
        route.get("/goods-receipts", purchases::receipts::index);
        route.post("/goods-receipts", purchases::receipts::store);
        route.post("/goods-receipts/{id}/decision", purchases::receipts::decide);
        route.get("/purchase-invoices", purchases::invoices::index);
        route.post("/purchase-invoices", purchases::invoices::store);
        route.get("/purchase-returns", purchases::returns::index);
        route.post("/purchase-returns", purchases::returns::store);

        route.get("/transfers", stock_transfers::handlers::index);
        route.get("/transfers/senders", stock_transfers::handlers::senders);
        route.post("/transfers", stock_transfers::handlers::store);
        route.post("/transfers/{id}/decision", stock_transfers::handlers::decide);
        route.post("/transfers/{id}/dispatch", stock_transfers::handlers::dispatch);
        route.post("/transfers/{id}/receipts", stock_transfers::handlers::receive_goods);
        route.post("/transfers/{id}/close", stock_transfers::handlers::close_short);

        route.get("/prescriptions", prescriptions::handlers::index);
        route.post("/prescriptions", prescriptions::handlers::store);
        route.post("/prescriptions/{id}/decision", prescriptions::handlers::decide);

        route.post("/prescriptions/{id}/scans", prescriptions::scans::store);
        route.get("/prescription-scans/{id}", prescriptions::scans::show);

        route.get("/compliance", compliance::handlers::show);
        route.post("/compliance/licences", compliance::handlers::store_licence);
        route.post(
            "/compliance/licences/{id}/withdrawal",
            compliance::handlers::withdraw_licence,
        );
        route.post("/compliance/signoffs", compliance::handlers::store_signoff);
        route.post(
            "/compliance/signoffs/{id}/withdrawal",
            compliance::handlers::withdraw_signoff,
        );
        route.post("/compliance/policies", compliance::handlers::store_policy);
        route.get("/compliance/register", compliance::handlers::register);
        route.get("/recalls", compliance::recalls::index);
        route.get("/recalls/{id}", compliance::recalls::show);
        route.post("/recalls/{id}/actions", compliance::recalls::store_action);
        route.post("/recalls/{id}/close", compliance::recalls::close);
        route.get("/expiry", expiry::index);
        route.get("/low-stock", notifications::low_stock);
        route.get("/alerts", notifications::alerts);

        route.post("/sales/quote", sales::checkout::quote);
        route.get("/sales", sales::handlers::index);
        route.post("/sales", sales::checkout::store);
        route.get("/sales/{id}", sales::handlers::show);
        route.post("/sales/{id}/returns", sales::returns::store);
        route.get("/held-sales", sales::holds::index);
        route.post("/held-sales", sales::holds::store);
        route.delete("/held-sales/{id}", sales::holds::destroy);

        route.get("/customers", customers::handlers::index);
        route.post("/customers", customers::handlers::store);
        route.put("/customers/{id}", customers::handlers::update);
        route.get("/customers/{id}/ledger", customers::handlers::ledger);
        route.get("/suppliers/{id}/ledger", suppliers::handlers::ledger);

        route.get("/payments", payments::handlers::index);
        route.post("/payments", payments::handlers::store);
        route.post("/payments/online", payments::gateway::request);
        route.post("/payments/{id}/allocations", payments::handlers::store_allocation);
        route.get("/open-documents", payments::handlers::open_documents);
        route.post("/sale-returns/{id}/refunds", payments::handlers::refund);
        route.get("/cash-shifts", payments::shifts::index);
        route.post("/cash-shifts", payments::shifts::open);
        route.post("/cash-shifts/movements", payments::shifts::store_movement);
        route.post("/cash-shifts/close", payments::shifts::close);
        route.post("/cash-shifts/{id}/approval", payments::shifts::approve);

        route.get("/integrations", hmis::handlers::index);
        route.post("/integrations", hmis::handlers::store);
        route.post("/integrations/{id}/secret", hmis::handlers::renew_secret);
        route.post("/integrations/{id}/revocation", hmis::handlers::revoke);
        route.get("/integrations/{id}/medicines", hmis::handlers::mappings);
        route.put("/integrations/{id}/medicines", hmis::handlers::map);
        route.get("/encounters", hmis::handlers::encounters);
        route.get("/wards", wards::handlers::wards);
        route.post("/wards", wards::handlers::store_ward);
        route.put("/wards/{id}", wards::handlers::update_ward);
        route.get("/ward-requests", wards::handlers::index);
        route.post("/ward-requests", wards::handlers::store);
        route.post("/ward-requests/{id}/decision", wards::handlers::decide);
        route.post("/ward-requests/{id}/returns", wards::handlers::take_back);
        route.get("/medicines/{id}/wholesale-prices", sales::wholesale::show);
        route.put("/medicines/{id}/wholesale-prices", sales::wholesale::replace);

        route.get("/reports", reports::handlers::index);
        route.get("/reports/{report}", reports::handlers::show);
        route.post("/reports/{report}/exports", reports::exports::store);
        route.get("/report-exports", reports::exports::index);
        route.get("/report-exports/{id}", reports::exports::download);

        route.get("/journal-entries", accounting::handlers::index);
        route.post("/journal-entries", accounting::handlers::store);
        route.post("/journal-entries/{id}/reversal", accounting::handlers::reverse);
        route.get("/accounting/trial-balance", accounting::handlers::trial_balance);
        route.put("/accounting/closed-through", accounting::handlers::close);

        route.get("/online-shop", catalogue::handlers::show);
        route.put("/online-shop", catalogue::handlers::update);
        route.put("/online-shop/medicines/{id}", catalogue::handlers::publish);
        route.get("/online-orders", catalogue::handlers::orders);
        route.post("/online-orders/{id}/decision", catalogue::handlers::decide);

        route.get("/assistant", ai::show);
        route.put("/assistant", ai::update);
        route
            .middleware(Throttle::per_minute(10).bucket("assistant"))
            .group(|route| {
                route.post("/assistant/invoice-readings", ai::documents::invoice);
                route.post("/assistant/prescription-readings", ai::documents::prescription);
                route.post("/assistant/report-questions", ai::questions::ask);
            });

        route.get("/platform/plans", saas::handlers::plans);
        route.post("/platform/plans", saas::handlers::store_plan);
        route.put("/platform/plans/{id}", saas::handlers::update_plan);
        route.get("/platform/tenants", saas::handlers::tenants);
        route.post("/platform/tenants", saas::handlers::store_tenant);
        route.put("/platform/tenants/{id}", saas::handlers::update_tenant);

        route.get("/audit-events", audit::handlers::index);
    });
}

async fn ready() -> laravel::Result<StatusCode> {
    match laravel::task::timeout(2.seconds(), db::query!("SELECT 1").scalar::<i64>()).await {
        Ok(Ok(_)) => Ok(StatusCode::NO_CONTENT),
        _ => laravel::abort!(503, "The database can't be reached."),
    }
}
