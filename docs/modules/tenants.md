# Tenant lifecycle

## Scope
Create tenant, mode, status and scoped configuration; suspension without data loss.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Cross-tenant denial and tenant-scoped jobs.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. Phase 01 part implemented: src/modules/tenants/ and ADR-002.

Phase 09: a platform administrator adds and suspends tenants on the page "Service". Suspension keeps all data.
