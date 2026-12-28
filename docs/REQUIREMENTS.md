# Product requirements
## Objective and personas
Standalone multi-tenant pharmacy ERP with stock accuracy, fast dispensing, traceable procurement and financial reconciliation. Retail pharmacist/cashier, store/purchase manager, accountant, branch/admin, auditor and platform administrator. Optional hospital and wholesale modes; no clinical diagnosis or automatic prescribing.

## Scope
| Area | Required capabilities |
|---|---|
| Organization | Tenant, branch, warehouse, location, counter, invoice sequence, licence and configurable tax context |
| Medicine Master | SKU, brand/generic, salt + strength, form, manufacturer, marketer, classification, prescription flag, HSN/tax rule, packaging, barcode, rack, storage/cold-chain, reorder points, discontinued status, validated import |
| Inventory | Batch, expiry, MFG, MRP, procurement cost, location, available/reserved/quarantined/damaged/expired, FEFO, recall, count and adjustments |
| Procurement | Supplier, requisition, PO, goods receipt, supplier invoices, bonus schemes, discounts, tax, cost allocation, payment and return |
| Sales | Keyboard POS, barcode, batch allocation, unit selection, hold/resume, estimate, discounts, credit, partial, split, cash/UPI/card, fiscal receipt, return/refund |
| Customer/patient | Optional walk-in, contact, authorized UHID, purchase history, credit terms, advance, ledger, privacy preferences |
| Prescription | Upload or HMIS reference, prescriber and pharmacist, prescribed vs dispensed quantity, validation, restricted stock and statutory register |
| Accounts | Unified payment transaction and allocations, refunds, customer/supplier ageing, register opening/closing, bank reconciliation, journals, P&L and trial balance |
| Operations | Stock transfers, approval, expiry return/disposal, recalls, reorder suggestions, warehouse and ward consumption |
| Reports | Branch/time and item filtering, drill-down, XLSX/CSV/PDF, asynchronous large reports, audit and financial reconciliation |
| SaaS | Tenant provisioning, configuration, subscription, feature flags, backup, support access auditing |
| Integrations | COCO HMIS, provider payment, WhatsApp/SMS, barcode scanners and printers; isolated adapters |
| Advanced | Supplier bill OCR, prescription OCR with pharmacist review, demand suggestions, natural-language reporting with verified RBAC |

## Release sequencing
Retail core requires safe prescription/expiry/recall checks **before live dispensing**, even if extended compliance UI is Phase 6. Phase 4 POS can be tested with synthetic fixtures but cannot go live before compliance, payments, access checks and applicable regulatory review pass. Phase 8 adds hospital, Phase 9 SaaS/cross-channel, Phase 10 optional AI.
## Non-functional targets (initial, verify with owner)
Desktop/tablet POS; keyboard and scanner-first. Starting targets p95 local medicine search <=300 ms and checkout <=1 s excluding external payment, measured at a defined workload. No negative stock or duplicate posting under concurrency. Accessibility, auditability, disaster recovery, data minimization, pagination and graceful errors. Target 99.9% service availability only after measured production design; no guarantee implied.
