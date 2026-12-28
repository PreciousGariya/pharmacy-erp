use app::modules::branches::Branch;
use app::modules::inventory::{Bucket, MovementKind, Place, Source, lock_medicines, receive};
use app::modules::users::User;
use laravel::db;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

use crate::support::{Fixture, tenant};

/// A pharmacy with one person per job, all in the main branch.
pub struct World {
    pub asha: Fixture,
    pub manager: User,
    pub keeper: User,
    pub buyer: User,
    pub pharmacist: User,
    pub cashier: User,
    pub accountant: User,
}

impl World {
    pub async fn new(slug: &str) -> laravel::Result<Self> {
        let asha = tenant(slug).await?;
        let person = async |role: &str| -> laravel::Result<User> { Ok(asha.member(role, Some(&asha.branch)).await?.0) };

        Ok(Self {
            manager: person("Branch manager").await?,
            keeper: person("Storekeeper").await?,
            buyer: person("Purchase manager").await?,
            pharmacist: person("Pharmacist").await?,
            cashier: person("Cashier").await?,
            accountant: person("Accountant").await?,
            asha,
        })
    }

    pub fn tenant_id(&self) -> i64 {
        self.asha.tenant.id
    }

    pub async fn store(&self, branch: &Branch) -> laravel::Result<i64> {
        let id = db::query!("SELECT id FROM locations WHERE branch_id = {branch.id} AND code = 'STORE'")
            .scalar::<i64>()
            .await?;

        Ok(id.unwrap())
    }

    /// Adds an over-the-counter medicine counted in tablets, with strips of 10 and boxes of 100.
    pub async fn medicine(&self, app: &Application, sku: &str) -> i64 {
        self.add(app, medicine(sku)).await
    }

    pub async fn add(&self, app: &Application, medicine: Value) -> i64 {
        let created = app
            .post("/api/v1/medicines")
            .acting_as(&self.manager)
            .json(medicine)
            .await;
        created.assert_created();

        id(&created)
    }

    /// Adds a batch and returns its ID. Prices are for a strip of 10.
    pub async fn batch(&self, app: &Application, medicine_id: i64, batch_no: &str, expiry: &str) -> i64 {
        let created = app
            .post(format!("/api/v1/medicines/{medicine_id}/batches"))
            .acting_as(&self.keeper)
            .json(json!({ "batch": { "batch_no": batch_no, "expiry": expiry, "mrp": "50.00", "price_quantity": 10 } }))
            .await;
        created.assert_created();

        created.json()["data"]["id"].as_i64().unwrap()
    }

    /// Puts stock on the shelf of the main branch without the approval steps.
    pub async fn stock(&self, medicine_id: i64, batch_id: i64, bucket: Bucket, quantity: i64) -> laravel::Result<()> {
        let place = Place {
            branch_id: self.asha.branch.id,
            location_id: self.store(&self.asha.branch).await?,
            batch_id,
            bucket,
        };
        db::transaction(async |_| {
            lock_medicines(self.tenant_id(), &[medicine_id]).await?;
            let source = self.source(MovementKind::Opening, "test_stock", batch_id * 10 + bucket as i64);
            receive(&source, place, quantity, &"2.5".parse()?).await
        })
        .await?;

        Ok(())
    }

    pub fn source(&self, kind: MovementKind, reference_type: &'static str, id: i64) -> Source<'static> {
        Source {
            tenant_id: self.tenant_id(),
            actor_user_id: self.keeper.id,
            kind,
            reference_type,
            reference_id: Some(id),
            line: 0,
            reason: None,
        }
    }

    /// Opens a drawer with 100.00 for everyone who takes or gives cash.
    pub async fn open_drawers(&self, app: &Application) {
        for user in [&self.cashier, &self.pharmacist, &self.accountant] {
            app.post("/api/v1/cash-shifts")
                .acting_as(user)
                .json(json!({ "opening_cash": "100.00" }))
                .await
                .assert_created();
        }
    }

    /// Sends a command with a key, as the app does. The same key repeats the command.
    pub async fn send(&self, app: &Application, user: &User, path: &str, key: &str, body: Value) -> TestResponse {
        app.post(format!("/api/v1{path}"))
            .acting_as(user)
            .header("idempotency-key", format!("test-key-{key}"))
            .json(body)
            .await
    }

    pub async fn supplier(&self, app: &Application, name: &str) -> i64 {
        let created = app
            .post("/api/v1/suppliers")
            .acting_as(&self.buyer)
            .json(json!({ "name": name, "gstin": "27ABCDE1234F1Z5", "credit_days": 30, "status": "active" }))
            .await;
        created.assert_created();

        id(&created)
    }

    /// The unit of a medicine with this name.
    pub async fn unit(&self, medicine_id: i64, name: &str) -> laravel::Result<i64> {
        let id = db::query!("SELECT id FROM medicine_units WHERE medicine_id = {medicine_id} AND name = {name}")
            .scalar::<i64>()
            .await?;

        Ok(id.unwrap())
    }

    pub async fn on_hand(&self, branch: &Branch, batch_id: i64, bucket: Bucket) -> laravel::Result<i64> {
        let quantity = db::query!(
            "SELECT CAST(COALESCE(SUM(quantity), 0) AS SIGNED) FROM stock_balances
             WHERE branch_id = {branch.id} AND batch_id = {batch_id} AND bucket = {bucket}"
        )
        .scalar::<i64>()
        .await?;

        Ok(quantity.unwrap_or(0))
    }
}

pub fn medicine(sku: &str) -> Value {
    json!({
        "sku": sku, "name": format!("Brand {sku}"), "generic_name": "Paracetamol", "form": "tablet",
        "manufacturer": "Demo Pharma", "classification": "over_the_counter", "prescription_required": false,
        "hsn_code": "3004", "gst_rate": "12.00", "cold_chain": false, "reorder_level": 100, "status": "active",
        "units": [
            { "name": "tablet", "quantity": 1, "barcode": null, "saleable": true },
            { "name": "strip", "quantity": 10, "barcode": format!("890{sku}"), "saleable": true },
            { "name": "box", "quantity": 100, "barcode": null, "saleable": false },
        ],
        "composition": [{ "salt": "Paracetamol", "strength": "500 mg" }],
    })
}

pub fn id(response: &TestResponse) -> i64 {
    response.json()["data"]["id"].as_i64().unwrap()
}

/// The ID of the table's only row.
pub async fn only_id(table: &'static str) -> laravel::Result<i64> {
    Ok(db::table(table).value::<i64>("id").await?.unwrap())
}
