# Public catalogue and orders

## Scope
Publishing, stock availability, order/pickup workflow, authorized restricted items, cancellation and fulfillment.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Cannot bypass pharmacy restrictions or stock reservation rules.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. No implementation exists yet.
