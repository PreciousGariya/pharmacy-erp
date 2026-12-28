# Stock ledger

## Scope
Buckets, balance projection, receipt/issue/reservation, FEFO, count, adjustment, valuation and history.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Concurrent sale last unit; ledger reconciles; no direct quantity edit.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. 

## Implemented
Ledger, balances, cost layers, reservations, first-expiry picking, opening stock, corrections, counts and moves (`src/modules/inventory`, ADR-003).

Not built: Valuation reports come in Phase 07.
