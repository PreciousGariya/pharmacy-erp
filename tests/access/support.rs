use app::modules::branches::{self, Branch};
use app::modules::rbac::{self, Assignment, Role};
use app::modules::tenants::{NewTenant, Tenant, TenantMode, provision};
use app::modules::users::{self, TenantMembership, User};

pub struct Fixture {
    pub tenant: Tenant,
    pub branch: Branch,
    pub admin: User,
}

/// A tenant with one branch and an administrator.
pub async fn tenant(slug: &str) -> laravel::Result<Fixture> {
    let email = format!("admin@{slug}.example");
    let (tenant, branch) = provision(NewTenant {
        name: slug,
        slug,
        mode: TenantMode::Retail,
        timezone: "Asia/Kolkata",
        branch_code: "MAIN",
        branch_name: "Main",
        admin_name: "Admin",
        admin_email: &email,
        plan_id: None,
    })
    .await?;
    let admin = User::query().filter(User::email.eq(&email)).first_or_fail().await?;

    Ok(Fixture { tenant, branch, admin })
}

impl Fixture {
    pub async fn role(&self, name: &str) -> laravel::Result<Role> {
        Role::query()
            .filter(Role::tenant_id.eq(self.tenant.id) & Role::name.eq(name))
            .first_or_fail()
            .await
    }

    pub async fn add_branch(&self, code: &str) -> laravel::Result<Branch> {
        branches::create(self.tenant.id, code, code, None).await
    }

    /// A new member with a role in one branch or, without one, in every branch.
    pub async fn member(&self, role: &str, branch: Option<&Branch>) -> laravel::Result<(User, TenantMembership)> {
        let user = User::factory().create().await?;
        let membership = users::add_member(self.tenant.id, &user, &user.name).await?;
        let assignment = Assignment {
            role_id: self.role(role).await?.id,
            branch_id: branch.map(|branch| branch.id),
        };
        rbac::assign(self.tenant.id, membership.id, &[assignment]).await?;

        Ok((user, membership))
    }

    pub async fn admin_membership(&self) -> laravel::Result<TenantMembership> {
        TenantMembership::query()
            .filter(TenantMembership::tenant_id.eq(self.tenant.id) & TenantMembership::user_id.eq(self.admin.id))
            .first_or_fail()
            .await
    }
}
