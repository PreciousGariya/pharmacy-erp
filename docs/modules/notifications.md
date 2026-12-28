# Notifications

## Scope
Expiry/low stock alerts, optional SMS and WhatsApp with preferences, retries and template audit.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Idempotent outbox, no sensitive content leakage.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md.

## Implemented
`src/modules/notifications` counts what needs attention for the home page: recalled, expired and expiring batches, medicines below their reorder level, prescriptions to check, licences and sign-offs that end.

Not built: SMS, WhatsApp and email. They need a provider, consent and approved templates.

Phase 09: the home page counts online orders that wait for an answer.
