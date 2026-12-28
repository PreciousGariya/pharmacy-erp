# Phase 01 — Tenant Auth

Status: VERIFIED 2026-12-28 — evidence in docs/PROGRESS.md, design in docs/adr/002-tenancy-and-authorization.md

## Deliverables
Tenant/branch, user membership, login/logout, permissions, audit foundation and frontend shell.

## Sequence
1. Review requirements, current handoff and previous phase evidence.
2. Implement smallest complete vertical slice, migrations and domain use cases before real UI; do not duplicate services.
3. Add API, permissions, core UI, tests, audit and error handling.
4. Demonstrate real workflow with synthetic data, record commands/results, update HANDOFF and PROGRESS.

## Exit gate
Cross-tenant and unauthorized branch tests pass; accessible navigation and real session.

No unverified phase completion.
