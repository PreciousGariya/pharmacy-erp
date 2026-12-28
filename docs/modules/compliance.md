# Compliance registry

## Scope
Licences, verified schedule policy, required sale registers, retention, recall tracing and inspection export.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Compliance owner sign-off and tested mandatory fields before go-live.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md.

## Implemented
`src/modules/compliance` (ADR-005). Licences, seven sign-offs for each branch, rules for Schedule H, H1 and X, the register of what was dispensed, and recalls. The software holds no legal rule. Until a branch is signed off and licensed, its receipts say they are trial receipts.

Not built: a retention period (nothing is ever deleted), approval of a changed medicine class, register export to a file (Phase 07).

Phase 09: the rules of a class also say whether it may be ordered online. Without a signed-off rule it may not.
