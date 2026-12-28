# Expiry and disposition

## Scope
Configurable alert windows, FEFO cutoff, supplier expiry return, quarantine, disposal and loss.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Expired/unknown/recall batches blocked; return/disposal traceable.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md.

## Implemented
`src/modules/expiry` lists stock that expires soon, has expired, was recalled or is damaged, with its supplier and cost. Sales skip it by date and status, so nobody has to move it first. It leaves as a return to the supplier or as a disposal with method, witness and certificate, approved by a second person.

Not built: alert windows of the tenant's own; the home page looks 90 days ahead.
