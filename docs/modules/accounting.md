# Financial ledger

## Scope
Receivable/payable, journals, cash shifts, expenses, statements, ageing, trial balance, P&L, close.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Balanced journals, ledger reconciliation, approval and locked periods.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md.

## Implemented
`src/modules/accounting` (ADR-004). One balanced entry for each posted document, customer and supplier ledgers, a trial balance for a branch, entries by hand with reversal, and days closed for the whole organization.

Not built: accounts of the tenant's own, bank reconciliation, financial years with closing entries. Ageing and profit and loss come with the reports in Phase 07.
