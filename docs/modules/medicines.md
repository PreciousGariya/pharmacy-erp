# Medicine catalogue

## Scope
Brand/generic, salt+strength, type, manufacturer, classifications, HSN, pack conversions, barcodes, import preview, reorder thresholds and alternatives for pharmacist review.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Duplicate SKU/barcode rejected; exact conversion and classification audit.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. 

## Implemented
Medicine master with salts, manufacturer, class, HSN, GST rate, packs with one barcode each, reorder level and status (`src/modules/medicines`).

Import (`import.rs`): a CSV file with one medicine per line, up to 2,000. `frontend/public/medicine-import-template.csv` has the columns; `pack_1` to `pack_5` and `salt_1` to `salt_5` are read. The preview lists every problem by line and column, with the same rules as the form plus SKUs and barcodes used twice, in the file or by the tenant. The import checks again and adds everything or nothing. It never changes an existing medicine. A medicine without a class arrives unclassified and can't be sold until a pharmacist sets the class. Every pack arrives as saleable. The file isn't kept; the audit trail has its hash and each medicine.

Not built: opening stock from a file (count it in under Stock); updating medicines from a file; categories; several barcodes for one pack; suggested alternatives.
