# ADR-002: Tenancy and authorization
Status: **accepted** — approved by the owner on 2026-12-28.

## Decision
**One shared MySQL schema.** Every tenant-owned table carries `tenant_id`, and every foreign key between tenant-owned tables includes it: `(tenant_id, branch_id) → branches (tenant_id, id)`. The database itself then refuses a row that mixes tenants, even if application code is wrong.

**One table grants access.** `user_roles` gives a membership a role either in one branch or, with `branch_id` NULL, in every branch of the tenant. A person can be manager in one branch and cashier in another. Having no role in a branch means having no access to it. This replaces the separate `branch_memberships` table in DATABASE_DESIGN.md, which could have disagreed with the roles.

**Context comes from the server.** Handlers get tenant data only through the `Tenancy` extractor. It reads the signed-in user, loads the active membership and grants from the database on every request, and ignores any client-sent tenant or branch header. The chosen tenant and branch live in the session and are validated on every request, so disabling a membership or suspending a tenant takes effect on the next request.

**Permissions are a Rust enum** (`rbac::Permission`), not a table. A key only means something when code checks it, so a table would be a second source of truth. `role_permissions` stores the key as text; an unknown key grants nothing.

**`users.manage` is the root of authority within a tenant.** Whoever holds it can assign any role, including to themselves, so it counts only when granted for the whole tenant. Changes to members and roles lock the tenant row and are refused if they would leave no active holder.

**Other tenants' records answer 404**, never 403, so their existence is not revealed. Email addresses are global identities, so adding a member gives the same answer whether or not the address already had an account, and the display name is stored per membership.

## Alternatives
- **One database per tenant:** stronger isolation and simple per-tenant restore, but migrations, connection pools and platform reporting multiply with each tenant, and the framework's migration command targets one database. Reconsider if a customer contract demands physical isolation. Because every row already carries `tenant_id`, a tenant can be exported later.
- **Row-level security:** MySQL has none.

## Consequences
- Restoring a single tenant from backup needs a scoped export and import. Not built yet.
- `audit_events` is append-only by code: nothing updates or deletes it. Production must also withhold UPDATE and DELETE on that table from the application's database user (DEPLOYMENT.md).
- Default role permissions follow SECURITY_RBAC.md and are a starting point for the owner to review, not a validated policy.
