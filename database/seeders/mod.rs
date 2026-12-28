//! Synthetic data for local development and browser tests. Never run it on a shared database.
use laravel::db::seeder;
use laravel::model::update;

use crate::modules::rbac::{self, Assignment, Role};
use crate::modules::tenants::{NewTenant, TenantMode, provision};
use crate::modules::users::{self, User};

pub const DEMO_PASSWORD: &str = "demo-password-1";

/// One person per role, in the main branch.
const STAFF: [(&str, &str); 8] = [
    ("Branch manager", "manager"),
    ("Pharmacist", "pharmacist"),
    ("Cashier", "cashier"),
    ("Storekeeper", "keeper"),
    ("Purchase manager", "buyer"),
    ("Accountant", "accountant"),
    ("Compliance owner", "compliance"),
    ("Ward staff", "ward"),
];

/// Three unrelated tenants with their staff: `admin@asha.example`, `cashier@birch.example` and so on.
#[seeder(default)]
pub async fn database() -> laravel::Result<()> {
    if laravel::config().app.env.is_production() {
        laravel::abort!(403, "The demo data has a public password.");
    }

    for (slug, name, mode) in [
        ("asha", "Asha Medicals", TenantMode::Retail),
        ("birch", "Birch Pharmacy", TenantMode::Retail),
        ("cedar", "Cedar Hospital Pharmacy", TenantMode::Hospital),
    ] {
        let admin = format!("admin@{slug}.example");
        let (tenant, branch) = provision(NewTenant {
            name,
            slug,
            mode,
            timezone: "Asia/Kolkata",
            branch_code: "MAIN",
            branch_name: "Main branch",
            admin_name: "Demo Admin",
            admin_email: &admin,
            plan_id: None,
        })
        .await?;
        set_password(&admin).await?;

        for (role, name) in STAFF {
            let role = Role::query()
                .filter(Role::tenant_id.eq(tenant.id) & Role::name.eq(role))
                .first_or_fail()
                .await?;
            let email = format!("{name}@{slug}.example");
            let (user, _) = users::find_or_create(&format!("Demo {name}"), &email).await?;
            let member = users::add_member(tenant.id, &user, &format!("Demo {name}")).await?;
            let assignment = Assignment {
                role_id: role.id,
                branch_id: Some(branch.id),
            };
            rbac::assign(tenant.id, member.id, &[assignment]).await?;
            set_password(&email).await?;
        }
    }

    // Runs the service. They must turn on two-factor sign-in before the page opens...
    let operator = "operator@service.example";
    let (mut user, _) = users::find_or_create("Demo operator", operator).await?;
    update!(user { platform_admin: true }).await?;
    set_password(operator).await?;

    Ok(())
}

async fn set_password(email: &str) -> laravel::Result<()> {
    let mut user = User::query().filter(User::email.eq(email)).first_or_fail().await?;
    update!(user {
        password: DEMO_PASSWORD
    })
    .await?;

    Ok(())
}
