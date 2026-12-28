# Roadmap and phase gates
Each phase has a separate implementation guide in phases/. No phase complete without acceptance evidence; safety checks appear early, before live sales, rather than being postponed solely to Phase 6.
| Phase | Deliverables | Dependency |
|---|---|---|
| 00 | Exact framework validation, ADR, build/test baseline | Owner confirms framework |
| 01 | Auth, tenant, branch, RBAC, admin shell | 00 |
| 02 | Medicine master, packaging, lot, stock ledger | 01 |
| 03 | Supplier, PO, GRN, purchase invoice, transfers | 02 |
| 04 | POS, sale, receipt, return; minimum safe payment posting | 02–03 |
| 05 | Unified payments, customer/supplier ledgers, accounting | 04 |
| 06 | Full compliance, prescriptions, expiry, recall workflows | 02–05 |
| 07 | Reports, exports, audit dashboards | 01–06 |
| 08 | COCO HMIS, hospital pharmacy, wholesale extension | 01–07 |
| 09 | SaaS provisioning, catalogue, online ordering | 01–07 |
| 10 | OCR, forecasting, Report GPT | 07 |
Retail go-live require phases 00–07, current compliance sign-off, restore rehearsal and pilot. Owner decides whether accounting, wholesale or SaaS release scopes can be staged; do not omit invariant or financial traceability. Update PROGRESS and HANDOFF on each task.
