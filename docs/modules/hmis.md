# Hospital integration

## Scope
COCO HMIS mapping, OPD/IPD orders, ward indent, issues/returns, discharge billing, secure events.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Duplicate event safe, patient scoped, no duplicate hospital charge.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. No implementation exists yet.
