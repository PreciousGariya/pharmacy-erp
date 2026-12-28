# Transfers

## Scope
Request, approve, dispatch, in transit, partial receipt, variance and reconciliation.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Same transfer cannot be received twice; no destination stock before receipt.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. 

## Implemented
Request, approval, dispatch, receipts in parts, closing short (`src/modules/stock_transfers`).

Not built: Stock on the way is held in `transfer_lots`, not in a stock state.
