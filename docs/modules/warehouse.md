# Warehouse locations

## Scope
Warehouse, rack, bin, storage class, cold-chain observations and location permissions.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Location scope and eligible stock enforced.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. 

## Implemented
Flat list of locations per branch with a storage kind (`src/modules/warehouse`).

Not built: Racks and bins as a tree; temperature readings; permissions per location.
