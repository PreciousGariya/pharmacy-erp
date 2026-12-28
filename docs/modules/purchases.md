# Purchase procurement

## Scope
Requisition, PO, approval, GRN, matching invoice, trade/bonus schemes, landed costs and linked return/debit note.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
10+1 purchase, partial receipt, repeated posting safe; no stock duplication.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. 

## Implemented
Orders with approval, goods receipts with free goods, invoice matching, returns (`src/modules/purchases`).

Not built: Requisitions; freight and other landed costs; attachments.

Phase 10: a new receipt can be filled in from the supplier's invoice (ADR-009). The person chooses the pack of every line. The form now has a discount too.
