# Lot management

## Scope
Batch identity, MFG, expiry raw/normalized, MRP, status and receipt-level cost.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Invalid expiry or quarantined lot blocked; historical snapshot preserved.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. 

## Implemented
Batch number, expiry as printed and as a date, MRP, selling price, blocking and recall (`src/modules/batches`). Recalling a batch opens a recall that follows it to its buyers (ADR-005).
