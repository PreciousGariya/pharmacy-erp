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

Opening stock from a file (`opening.rs`): one batch per line, up to 2,000, into one location. `frontend/public/opening-stock-template.csv` has the columns.
- A medicine is found by SKU or barcode. Quantity, cost, MRP and price are for the `pack` in the line; a barcode names its own pack. A medicine with several packs and neither is a problem, never a guess. `loose` adds base units from an opened pack.
- The cost is without GST, as everywhere (an accountant must confirm this).
- The preview lists every problem by line and column. The import checks again, adds missing batches and submits one adjustment, or does nothing. Someone else approves it, and only then is there stock.
- A batch that already has opening stock in that location and state is refused, unless that submission was rejected: the same file sent twice can't double the stock.
- An expiry that Excel rewrote as `Aug-27` is read as 08/2027.

Not built: opening balances of customers and suppliers. Valuation reports are in Phase 07.
