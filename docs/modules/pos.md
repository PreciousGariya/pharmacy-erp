# Point of sale

## Scope
Fast scan, brand/salt search, unit/batch selector, hold, totals, discount, prescription and checkout.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Keyboard flow, double-submit protection, server recalculation and receipt.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. 

## Implemented
The point of sale page and its rules live in `src/modules/sales`; there is no separate `pos` module. Scan or search, packs, discount within the branch limit, holds for 30 minutes, prescription, split payment, change, F2/F4/F8/F9 (F4 prints the last receipt).

Not built: Choosing a batch works through the API but has no button yet. A cash shift belongs to a person; there are no separate counters.

Phase 08: a wholesale customer changes prices and packs, and a hospital's order opens as a cart (`/pos?order=RX-…`). What an inpatient gets goes on the hospital's account.

Phase 09: an accepted online order opens as a cart (`/pos?online=…`) and uses its own reservation.
