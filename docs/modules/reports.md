# Analytics and exports

## Scope
Sales, procurement, stock valuation, expiry, variance, margins, outstanding, GST/HSN, compliance, ward consumption; report definitions and permission filters.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Totals reconcile source postings; export permission, pagination and performance.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md.

## Implemented
`src/modules/reports` (ADR-006): sales by day, sales and margin by medicine, invoices and credit notes, GST on sales and on purchases, goods received, stock value, expiring stock, stock differences, payments by day, customer and supplier dues, profit and loss, scheduled medicines, audit trail. Exports to CSV and Excel run on the queue.

Ward consumption came with Phase 08.

Not built: sending reports by email, a report builder.

Phase 10: the reorder forecast, which needs `inventory.view` only, and a question that finds a report (ADR-009).
