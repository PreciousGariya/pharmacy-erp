# Sale lifecycle

## Scope
Estimate/draft, atomic posting, invoice sequence, historical snapshots, return/reversal and quality disposition.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Quantity and refund limits; no hard deletion of posted docs.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. 

## Implemented
Pricing (`cart`), checkout, holds, receipt and returns (`src/modules/sales`). A cart line sold from two batches becomes two sale lines, each with its own price, tax and cost. The seller’s details are copied to the sale.

Not built: Cancelling is a return of everything. There is no time limit on returns: the owner must set one. The receipt says “Trial receipt, not a tax invoice” until compliance is signed off.

Phase 08: `src/modules/sales/wholesale.rs` holds wholesale prices by quantity. An invoice keeps its buyer's details and the day it is due.
