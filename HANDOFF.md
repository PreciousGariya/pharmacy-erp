# Current handoff
- **All phases are built. 00 to 05 and 07 to 09 are verified. Two are BLOCKED on people: Phase 06 needs a real compliance owner's sign-off, and Phase 10 needs an authorized provider and a measured accuracy.** Nothing is ready for real patients or money before the open decisions below are settled.
- Framework: Laravel for Rust, `laravel-rust` 0.7.0 (official, MIT, **beta**), on MySQL 8.4. Frontend: Vue 3 in `frontend/`.
- What works: access control; medicines, stock and approvals; purchasing; transfers; point of sale, prescriptions, returns; payments, cash shifts, customer and supplier accounts, a journal; compliance sign-offs, register, scans, expiry, recalls, disposal; reports and exports; hospital orders, ward stock and wholesale; plans and online orders; the assistant and the reorder forecast.
- **Not for real dispensing.** Until a branch is signed off and licensed, its receipts say they are trial receipts. No real payment provider or hospital system is connected: COCO HMIS was never compared with our contract.
- Module directories that `src/modules/mod.rs` doesn't declare are placeholders.
- Setup, demo accounts and commands: README.md.

## How to build on it
- Take `Tenancy` as a handler argument: it is the only source of a tenant or branch ID. Call `require` or `require_in`, filter by `tenant_id`, and return 404 for another tenant's record (ADR-002).
- Tenant-owned tables have composite `(tenant_id, x_id)` foreign keys.
- Record an audit event with `tenancy.event(...)` in the same transaction as the change.
- New pages: a route with a `permission` in `frontend/src/router.ts` and a menu link in `frontend/src/lib/nav.ts`. Use `PageHeader`, `ListState`, `ModalForm` and `StatusBadge` (docs/UI_UX_GUIDELINES.md, "Implemented").

- Stock changes only through `modules/inventory` (ADR-003): begin a posting with `lock_medicines`, then `receive`, `issue` or `relocate`. End each stock test with `reconcile`.
- A command that must happen once takes an `IdempotencyKey` and runs in `shared::idempotency::once`. In the frontend, make the key when the form opens and keep it until the command succeeds.
- Document numbers come from `shared::sequences::next`, amounts from `shared::money`.

- Money enters the books only through `accounting::post`, once per document, in its transaction (ADR-004).
- Files with patient or business data go through `shared::files`, which encrypts them.
- A new report is one variant of `reports::Report`: title, permissions, columns, query. Add it to the test that compares totals with the journal.

- The application's database account can't change or lock rows of `audit_events`, `stock_movements`, `journal_entries` and `journal_lines` (ADR-011). `cargo test` doesn't notice, the browser tests against staging do.

## Next task
Settle the open decisions. What can be built without them, in this order:
1. Put staging on a real server with a host name, a certificate and a mail server (docs/DEPLOYMENT.md, "Staging"). It needs the owner.
2. The other known gaps below.

## Open decisions for the owner
- Must users who manage access use two-factor sign-in? Today it is optional and the home page recommends it.
- ADR-003 "To confirm": what a printed expiry month means; whether a one-person shop may approve its own stock changes; one barcode per pack and one MRP per batch.
- Stock costs leave out GST, as if it is always claimed back. An accountant must confirm this.
- May medicines be offered online at all, and which (ADR-008)? Keep real shops closed until the compliance owner says so.
- May the assistant be used, with which provider, and may patient data go to it (ADR-009)? Until then leave `AI_PROVIDER` empty.
- ADR-004 to ADR-009 "To confirm", among them: who may give credit, how long a prescription stays valid, how long records are kept, whether the GST reports fit a return.
- ADR-010: how much data may be lost, how long a restore may take, how long backups are kept, and who holds the backup's private key and `APP_KEY`.
- Which payment provider to connect.
- Who validates tax and compliance rules; deployment topology; whether full accounting and SaaS subscriptions are in the first release.

## Known gaps
- Printing was only checked as PDF from Chrome, never on a real receipt printer.
- Invoices show one GST amount for each rate, without CGST, SGST or IGST, and there is no composition scheme: an accountant must say what is needed (docs/modules/settings.md).
- Not built: categories, requisitions, landed costs such as freight, rack and bin trees, temperature readings.
- Staging has only run on the development machine. Base images aren't scanned for vulnerabilities or pinned by digest. Backups aren't copied off the server or watched by anything: the operator must set that up (docs/DEPLOYMENT.md).
- A user who loses both phone and recovery codes needs an operator: set `users.two_factor` to NULL after checking who they are.
- The audit trail shows user IDs, not names.
- Tenants made before Phase 06 or 08 must add roles with `compliance.approve`, `ward.request` and `ward.issue` themselves.
- Not built: billing for plans, delivery of online orders, SMS, WhatsApp and email alerts, approval of a changed medicine class.

## Log
**2026-12-29 · Claude Code · Printable receipts, invoices and credit notes**
- Outcome: a sale prints as a receipt (80 or 58 mm) or an invoice (A4 or A5), a return as a credit note, and the point of sale prints with F4.
- Fixed: anything printed on wide paper, also reports and the register, was squeezed into the width of the hidden menu.
- Files: src/modules/sales/handlers.rs, frontend/src/{components/SalePaper.vue,lib/paper.ts,pages/SaleDetail.vue,pages/PointOfSale.vue,layouts/AppShell.vue,styles/app.css}, frontend/e2e/print.spec.ts and docs.
- Migrations: none.
- Results: see docs/PROGRESS.md.

**2026-12-29 · Claude Code · Clearer, easier UI**
- Outcome: grouped menu, "Jump to…" with Ctrl+K, a home page with real sales figures, shortcuts and a setup guide, one colour per status, clearer lists, forms and sign-in.
- Files: frontend/src, frontend/e2e/shell.spec.ts, scripts/staging.sh, tests/backup.sh and docs.
- Migrations: none.
- Results: see docs/PROGRESS.md.

**2026-12-29 · Claude Code · Opening stock import, company profile, CI fixes**
- Outcome: opening stock from a CSV file through the usual approval; company name, logo, address and tax numbers on receipts, copied into each sale.
- Fixed: without `DB_CONNECTION` the app used the framework's default connection, which lacks our transaction isolation. GitHub's first run found it. `mysql` is now the default in code.
- Files: src/shared/table.rs (CSV reading, now shared), src/modules/inventory/{opening,adjustments}.rs, src/modules/batches/mod.rs, src/modules/tenants/company.rs, src/config/database.rs, frontend/src/components/{FileImport,OpeningStockImport}.vue, frontend/src/pages/Company.vue and docs.
- Migrations: 2026_12_28_200000 and 200001 (company_logos, company_profiles).
- Results: see docs/PROGRESS.md.

**2026-12-28 · Claude Code · Container images and staging · verified on the development machine**
- Outcome: three images, a staging stack with Nginx, HTTPS, four database accounts and a backup service, and a test that checks it from outside.
- Files: Dockerfile, compose.staging.yaml, docker/, scripts/, tests/staging.sh, src/config/proxies.rs, ADR-011 and docs.
- Migrations: none.
- Results: see docs/PROGRESS.md.

**2026-12-28 · Claude Code · Backup, restore, readiness, medicine import · verified on made-up data**
- Outcome: encrypted backups, a restore that never overwrites, `data:check`, `/api/v1/ready`, and medicines from a CSV file with a preview.
- Files: scripts/, tests/backup.sh, src/console/check.rs, src/modules/medicines/import.rs, frontend/src/components/MedicineImport.vue, frontend/public/, ADR-010 and docs.
- Migrations: none.
- Results: see docs/PROGRESS.md.

**2026-12-28 · Claude Code · Phases 04 to 10 · 04, 05, 07 to 09 verified; 06 waits for its sign-off, 10 for a provider**
- Outcome: checkout, returns, money and books, compliance gate and recalls, reports and exports, hospital, wards and wholesale, plans and online orders, assistant and forecast.
- Files: src/modules/{sales,prescriptions,payments,accounting,customers,compliance,expiry,notifications,reports,hmis,wards,saas,catalogue,ai}/, src/console/, src/shared/files.rs, frontend/src/pages/, frontend/e2e/, tests/pharmacy/, ADR-004 to ADR-009 and docs.
- Migrations: 2026_12_28_130000 to 190001.
- Results, with failures: see docs/PROGRESS.md.

**2026-12-28 · Claude Code · Phases 02 and 03 · verified**
- Outcome: medicine master, batches, append-only stock ledger with approvals, purchasing from order to return, transfers between branches.
- Files: src/modules/{medicines,batches,inventory,warehouse,suppliers,purchases,stock_transfers}/, src/shared/, frontend/src/pages/, frontend/e2e/, tests/pharmacy/, ADR-003 and docs.
- Migrations: 2026_12_28_110000 to 110012, 2026_12_28_120000 to 120013.
- Results: see docs/PROGRESS.md.

**2026-12-28 · Claude Code · Phase 01 · verified**
- Outcome: multi-tenant access control, sessions, audit foundation and the Vue shell.
- Files: src/{app,errors,lib}.rs, src/routes/, src/modules/{tenants,branches,users,rbac,audit,auth}/, database/seeders/mod.rs, tests/access/, frontend/, .github/workflows/ci.yml, ADR-002 and docs.
- Migrations: 2026_12_28_100000 to 100007 (tenants, branches, tenant_memberships, roles, role_permissions, user_roles, audit_events, users.two_factor).
- Results: see docs/PROGRESS.md.

**2026-12-28 · Claude Code · Phase 00 · approved**
- Outcome: framework identified and validated, project moved to its official layout, smoke tests, CI workflow, local MySQL.
- Files: Cargo.toml, Cargo.lock, build.rs, compose.yaml, docker/, .env.example, .gitignore, .cargo/, .github/, src/{app,lib,main,testing}.rs, src/{config,models,routes}/, database/, tests/, docs. `migrations/` and `seeders/` moved under `database/`; placeholder READMEs in src/{config,database,middleware,routes} removed because the framework's layout replaces them.
- Migrations: users, sessions, cache, jobs (the framework's standard tables).
- Results: see docs/PROGRESS.md.

## Update after each task
Date / agent / phase / outcome / files / migrations / test commands and actual results / known issues / next task.
