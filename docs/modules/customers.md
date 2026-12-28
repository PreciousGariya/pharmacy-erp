# Customer and patient

## Scope
Optional walk-in, contact, UHID mapping, credit, advance and ledger; consent preferences.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Access scoped; avoid unnecessary personal data.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md.

## Implemented
`src/modules/customers`. Name, contact, GSTIN, credit limit, balance and ledger. A walk-in needs no record. Only an approver of payments changes a credit limit.

A customer is retail or wholesale. A wholesale one has a drug licence, its last day, and days to pay (ADR-007).

Not built: consent preferences, because nothing is sent to customers yet. Hospital patients aren't customers: their visits are in `src/modules/hmis`.
