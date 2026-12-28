# Branch and counter setup

## Scope
Branch, warehouse linkage, licence, invoice sequence, time zone and register.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Invalid branch context rejected; unique branch codes.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. Phase 01 part implemented: src/modules/branches/. Tax and licence profiles, counters and invoice sequences come with the phases that use them.
