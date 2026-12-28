# Phase 04 — Pos Sales

Status: VERIFIED 2026-12-28 (results in ../PROGRESS.md). Not for real dispensing before the compliance gate.

## Deliverables
Real keyboard POS, sale allocations, idempotent atomic checkout, minimum payment record, invoice, hold, returns; enforce expiry, recall and necessary prescription checks early.

## Sequence
1. Review requirements, current handoff and previous phase evidence.
2. Implement smallest complete vertical slice, migrations and domain use cases before real UI; do not duplicate services.
3. Add API, permissions, core UI, tests, audit and error handling.
4. Demonstrate real workflow with synthetic data, record commands/results, update HANDOFF and PROGRESS.

## Exit gate
End-to-end synthetic checkout, last unit race and return limits pass. No real dispensing until compliance gate.

No unverified phase completion.
