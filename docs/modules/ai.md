# Optional AI services

## Scope
Supplier invoice OCR into draft, prescription OCR with human verification, reorder forecasting, read-only RBAC-aware reporting.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
No automatic clinical approval, no direct write from AI, review and audit.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md.

## Implemented
`src/modules/ai` (ADR-009). The assistant copies a supplier's invoice or a prescription into a form, and finds the report that answers a question. It has no tools and saves nothing. It is off until the server's `AI_PROVIDER` names a provider and the tenant's administrator turns each job on, on the page "Assistant". `ai:evaluate` measures it on synthetic papers.

The reorder forecast is plain arithmetic in `src/modules/reports/forecast.rs`, shown as a report.

Not done: a measurement with a real model. The synthetic papers are typed, so they say nothing about handwriting. Not built: orders made from the forecast, answers in words, learning from corrections.
