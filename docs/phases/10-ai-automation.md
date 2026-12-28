# Phase 10 — Ai Automation

Status: BLOCKED 2026-12-28. Built and tested with a stand-in for the provider (results in ../PROGRESS.md). The gate asks for measured accuracy, and no real provider is authorized: run `ai:evaluate` once one is.

## Deliverables
OCR draft mapping, human approval, forecasts and read-only Report GPT using scoped queries.

## Sequence
1. Review requirements, current handoff and previous phase evidence.
2. Implement smallest complete vertical slice, migrations and domain use cases before real UI; do not duplicate services.
3. Add API, permissions, core UI, tests, audit and error handling.
4. Demonstrate real workflow with synthetic data, record commands/results, update HANDOFF and PROGRESS.

## Exit gate
Accuracy evaluated on synthetic/authorized data; human review and RBAC bypass tests; no auto dispensing.

No unverified phase completion.
