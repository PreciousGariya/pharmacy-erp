# Prescription dispensing

## Scope
Attach/reference prescription; prescriber, pharmacist, review, prescribed/dispensed qty, applicable restrictions; no automatic substitution.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Unauthorized or missing required prescription blocked, audit trace.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. 

## Implemented
Recording, verification by a pharmacist, and quantities left to dispense (`src/modules/prescriptions`). The poster of a sale with such a medicine needs `prescriptions.dispense`.

Scans of the original are encrypted files, and each viewing is audited. A branch's rules can limit the age of a prescription (ADR-005).

Not built: Returned goods don’t raise the quantity left.

Phase 10: a new record can be filled in from a scan (ADR-009). A person picks each medicine, the scan is attached, and a pharmacist still verifies it.
