# Phase 08 — Hmis Hospital Wholesale

Status: VERIFIED 2026-12-28 with a synthetic hospital (results in ../PROGRESS.md). COCO HMIS itself was never connected.

## Deliverables
Secure external mapping and events; OPD/IPD, ward indent, issue/return/discharge posting; wholesale pricing/terms and pack sales.

## Sequence
1. Review requirements, current handoff and previous phase evidence.
2. Implement smallest complete vertical slice, migrations and domain use cases before real UI; do not duplicate services.
3. Add API, permissions, core UI, tests, audit and error handling.
4. Demonstrate real workflow with synthetic data, record commands/results, update HANDOFF and PROGRESS.

## Exit gate
Sandbox integration contract tests; repeat messages cannot double charge/issue; patient access scoped.

No unverified phase completion.
