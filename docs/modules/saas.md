# SaaS operations

## Scope
Provision tenant, subscriptions, flags, approved support access and metering.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Suspension does not lose data; subscription cannot bypass access rules.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md.

## Implemented
`src/modules/saas` (ADR-008). `platform:admin <email>` makes a platform administrator, who needs two-factor sign-in and works on the page "Service": plans, new tenants, suspension, counts. A plan limits active branches and members and which of hospital, wholesale and online orders may be started. Support access is a membership with an end date, given by the tenant.

Not built: prices, invoices and payment for plans.
