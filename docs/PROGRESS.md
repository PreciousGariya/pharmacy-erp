# Progress tracker
Status keys: NOT STARTED / IN PROGRESS / BLOCKED / VERIFIED.
| Phase | Scope | Status | Evidence |
|---|---|---|---|
| 00 | Framework & foundation | VERIFIED | ADR-001 approved 2026-12-28; results below |
| 01 | Tenant, auth, RBAC, UI shell | VERIFIED | Exit gate tests passed 2026-12-28; results below |
| 02 | Medicines, batches, stock | VERIFIED | Exit gate tests passed 2026-12-28; results below |
| 03 | Procurement & transfers | VERIFIED | Exit gate tests passed 2026-12-28; results below |
| 04 | POS, sales, returns | VERIFIED | Exit gate tests passed 2026-12-28; results below. No real dispensing before Phase 06 is signed off |
| 05 | Payments, ledger, accounting | VERIFIED | Exit gate tests passed 2026-12-28; results below. Online payments have only a sandbox |
| 06 | Expiry, compliance, prescriptions | BLOCKED | Built and tested 2026-12-28; results below. The exit gate needs the sign-off of a real compliance owner |
| 07 | Reports and analytics | VERIFIED | 2026-12-28; results below |
| 08 | Hospital integration | VERIFIED | 2026-12-28; results below. Tested with a synthetic hospital only, never with COCO HMIS |
| 09 | SaaS, catalogue, online ordering | VERIFIED | 2026-12-28; results below. WhatsApp and billing not built: neither was authorized |
| 10 | OCR, AI, forecasting | BLOCKED | Built and tested 2026-12-28 with a stand-in; results below. The exit gate needs the accuracy of a real model, and no provider is authorized |

## Work log
- Initial package: planning documentation and empty domain scaffolding only.
- 2026-12-28 | P00-1 framework validation and foundation | 00 | Framework & foundation | VERIFIED | ADR-001 approved 2026-12-28; results below |

  | Command | Result |
  |---|---|
  | `cargo fmt --check` | pass |
  | `cargo clippy --all-targets -- -D warnings` | pass, no warnings |
  | `cargo test` | 6 passed, 0 failed (2 API, 4 framework smoke) |
  | same, with `lock_for_update` removed | overselling test fails as it should (8 sold, 1 expected) |
  | `cargo audit` | no known vulnerabilities in 385 dependencies |
  | `migrate`, `migrate:status`, server, `queue:work --stop-when-empty` | pass on MySQL 8.4 |
  | README setup in a clean copy with a new database | pass, 6 tests |
  | First run of the auth smoke test | failed: login on an `api` route has no session; now a `web` route (ADR-001) |

- 2026-12-28 | P01 tenant, access, audit and frontend shell | 01 | VERIFIED | src/modules/{tenants,branches,users,rbac,audit,auth}, frontend/, tests/access, 8 migrations | results below | none; open decisions in HANDOFF.md | Phase 02, in HANDOFF.md

  | Command | Result |
  |---|---|
  | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | pass |
  | `cargo test --locked` | 20 passed, 0 failed (14 access, 2 API, 4 framework smoke) |
  | `npm run build` | pass |
  | `npm run test:e2e` | 9 passed, 0 failed, including axe checks on every page except "Forgot password" and "Page not found" |
  | `npm audit`, `cargo audit` (387 dependencies) | no known vulnerabilities |
  | `migrate`, `db:seed` on the development database, then sign-in through the browser | pass |
  | API started from environment variables only, as in CI | pass |
  | Failures on the way | emails failed without the `minijinja` feature; every request failed until the two-factor page was registered; browser tests first failed on their own locators and on a role name that already exists. All fixed. |

- 2026-12-28 | P02 medicines, batches, stock ledger and P03 purchases, transfers | 02, 03 | VERIFIED | src/modules/{medicines,batches,inventory,warehouse,suppliers,purchases,stock_transfers}, src/shared, 27 migrations, 10 pages, tests/pharmacy | results below | ADR-003 has three points to confirm | Phase 04

  | Command | Result |
  |---|---|
  | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | pass |
  | `cargo test --locked` | 35 passed, 0 failed (4 unit, 14 access, 2 API, 4 framework smoke, 11 pharmacy) |
  | `npm run test:e2e` (with `env -u DISPLAY`) | 12 passed, 0 failed, with axe checks |
  | `npm audit`, `cargo audit` (387 dependencies) | no known vulnerabilities |
  | `migrate` on the development database with Phase 01 data in it | pass, 27 migrations; each branch got its store location |
  | Gate 02: pack conversion, first expiry first, 8 buyers for 3 tablets, reconciliation | pass |
  | Gate 03: partial receipts, 10+1 landed cost 3.636364, posting twice, receiving a transfer twice | pass |
  | Failures on the way | Purchase and transfer pages made a new idempotency key after every failure, so a lost answer could have repeated a command; fixed, and a browser test now loses an answer on purpose. Chrome hung until `DISPLAY` was unset. Two browser tests shared one account; a badge was measured in mid-fade. |

- 2026-12-28 | P04 point of sale, sales, returns, prescriptions | 04 | VERIFIED | src/modules/{sales,prescriptions,payments}, branch billing fields, 10 migrations, 4 pages, tests/pharmacy/sales.rs, frontend/e2e/sale.spec.ts | results below | return time limit and prescription validity are the owner's | Phase 05

  | Command | Result |
  |---|---|
  | `cargo fmt`, `cargo clippy --locked --all-targets -- -D warnings` | pass |
  | `cargo test --test pharmacy` | 17 passed, 0 failed |
  | `npm run test:e2e` | 13 passed, 1 failed: a cashier's expected menu lacked the two new pages. Corrected, and that file then passed |
  | Gate 04: 6 checkouts at once for 2 strips make 2 sales; the same checkout sent twice sells once; returns stop at what was sold | pass |
  | Failure on the way | Returning half of a 100.00 sale credited 50.01, because price and tax were rounded apart. Fixed, with a test |

- 2026-12-28 | P05 payments, customer accounts, cash shifts, journal | 05 | VERIFIED | src/modules/{accounting,customers,payments}, journal postings in sales, purchases, inventory and transfers, src/config/gateway.rs, 9 migrations, 5 pages, tests/pharmacy/money.rs, frontend/e2e/money.spec.ts | results below | payment provider; ADR-004 "To confirm" | Phase 06

  | Command | Result |
  |---|---|
  | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | pass |
  | `cargo test --locked` | 47 passed, 0 failed (5 unit, 14 access, 2 API, 4 framework smoke, 22 pharmacy) |
  | `npm run test:e2e` | 14 passed, 1 failed: the new money test ran out of its 20 seconds at the last step. Its limit is now 45, and it passed on its own in 21. The 15 were not run together again |
  | `npm audit`, `cargo audit` (387 dependencies) | no known vulnerabilities |
  | `migrate` on the development database | pass, 9 migrations |
  | Gate 05: a pending payment, a wrong signature and a wrong amount pay nothing; the same message three times pays once; every document's entry balances, the stock account equals the cost layers within 5 paise, and a shift's difference is booked and accepted by someone else | pass |

- 2026-12-28 | P06 compliance gate, register, scans, expiry, recall, disposal | 06 | BLOCKED on the compliance owner's sign-off | src/modules/{compliance,expiry,notifications}, src/modules/prescriptions/scans.rs, disposal in inventory/adjustments.rs, 8 migrations, 5 pages, tests/pharmacy/compliance.rs, frontend/e2e/compliance.spec.ts | results below | a pharmacist, a tax professional and a legal owner must check docs/COMPLIANCE.md and sign on the Compliance page | Phase 07

  | Command | Result |
  |---|---|
  | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | pass |
  | `cargo test --locked` | 52 passed, 0 failed (5 unit, 14 access, 2 API, 4 framework smoke, 27 pharmacy) |
  | `npm run test:e2e` | 16 passed, 1 failed: an older test's label also matched the new "Patient's address" field. Corrected; the rerun of `sale.spec.ts` then failed on the bug below, and passed (2 of 2) once that was fixed |
  | `npm audit`, `cargo audit` (387 dependencies) | no known vulnerabilities |
  | `migrate` on the development database | pass, 8 migrations |
  | Gate 06, with synthetic rules: a signed-off branch refuses a class without rules, an old prescription, and one without address or scan; without a licence it sells nothing; a recall lists stock, receipts and buyers and can't end while a pack is left; scans are encrypted and closed to cashiers and other tenants; no patient data in the audit trail | pass |
  | Gate 06, compliance owner's sign-off | **open** |
  | Failures on the way | Point of sale (a Phase 04 bug): cash typed or medicines scanned while a held cart loaded or a sale was being posted were lost when the answer came. The page now locks until then, and the test delays the answer to prove it. A recalled batch far from its expiry could not be destroyed on any page; the page now lists recalled and damaged stock too. A button was read out with another name than it showed |

- 2026-12-28 | P07 report catalogue and exports | 07 | VERIFIED | src/modules/reports, src/console, src/shared/files.rs, 1 migration, Reports page, tests/pharmacy/reports.rs, frontend/e2e/reports.spec.ts, ADR-006 | results below | an accountant must check the GST reports before they are used for filing | Phase 08

  | Command | Result |
  |---|---|
  | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | pass |
  | `cargo test --locked` | 56 passed, 0 failed, 1 on request (6 unit, 14 access, 2 API, 4 framework smoke, 30 pharmacy) |
  | `cargo test --test pharmacy volume -- --ignored --nocapture` | pass in 43 s. Over 100,000 sales the slowest reports took 2.8 s (49,593 invoices), 2.0 s (customer dues) and 1.6 s (margins); the budget is 3 s |
  | `npm run test:e2e` | 18 passed. Two earlier runs failed in the new test only: it signed in as an accountant to whom another test gives two-factor sign-in |
  | `npm audit`, `cargo audit` (395 dependencies) | no known vulnerabilities |
  | `migrate` on the development database | pass, 1 migration |
  | Gate 07: 14 totals equal the journal; an auditor sees no cost; other branches and tenants stay out; exports need their own permission, belong to one person, are encrypted, and close when a permission goes or the week ends | pass |
  | Not measured | Purchase and audit reports over a large volume |
  | Found on the way | `storage/` wasn't ignored by git, although it holds uploaded scans. It is now |

- 2026-12-28 | P08 hospital messages, wards, wholesale | 08 | VERIFIED against a synthetic hospital | src/modules/{hmis,wards}, src/modules/sales/wholesale.rs, src/shared/signature.rs, 15 migrations, 3 pages, tests/pharmacy/{hospital,wholesale}.rs, frontend/e2e/hospital.spec.ts, ADR-007 | results below | nobody has compared the contract with the real COCO HMIS; an accountant must confirm how ward stock is taxed | Phase 09

  | Command | Result |
  |---|---|
  | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | pass |
  | `cargo test --locked` | 63 passed, 0 failed, 1 on request (6 unit, 14 access, 2 API, 4 framework smoke, 37 pharmacy) |
  | `npm run test:e2e` | 20 passed, 0 failed |
  | `npm audit`, `cargo audit` (395 dependencies) | no known vulnerabilities |
  | `migrate` on the development database | pass, 15 migrations |
  | Gate 08: the same message twice makes one order and one charge; a changed message under an old ID is refused; an inpatient can't pay at the counter too; nothing is dispensed after discharge; a connection reaches one branch; patients are closed to cashiers and other tenants | pass |
  | Found on the way | A refused message repeated the wrong value in its error, which could have been a patient's name. A test caught it; the error now names missing fields only. A customer of another tenant gave a 404 instead of the usual 422 |
  | Failures on the way | A table that refers to itself by a composite key can't be created in one step. Older browser tests assumed the only prescription in the tenant, and measured a button in mid-fade. All fixed |
  | Changed | Browser tests now run the production build, so they work next to a running `npm run dev` |

- 2026-12-28 | P09 plans, support access, online shop and orders | 09 | VERIFIED | src/modules/{saas,catalogue}, 9 migrations, 5 pages, tests/access/plans.rs, tests/pharmacy/online.rs, frontend/e2e/online.spec.ts, ADR-008 | results below | the compliance owner must allow online sale before a real shop opens; WhatsApp and billing not authorized | Phase 10

  | Command | Result |
  |---|---|
  | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | pass |
  | `cargo test --locked` | 68 passed, 0 failed, 1 on request (6 unit, 16 access, 2 API, 4 framework smoke, 40 pharmacy) |
  | `npm run test:e2e` | 22 passed, 0 failed |
  | `npm audit`, `cargo audit` (395 dependencies) | no known vulnerabilities |
  | `migrate` on the development database | pass, 9 migrations; existing tenants got the plan "Complete" |
  | Gate 09: a new tenant sees only its own records; a plan's limits hold; an uncollected order ends and frees its stock; an online order is sold only through the normal checkout and its checks | pass |
  | Failures on the way | The first full browser run failed 2 of 22: the tests signed in more than 30 times a minute from one address and met the server's limit. The limit stays; tests now reuse a sign-in |

- 2026-12-28 | P10 document reading, report questions, reorder forecast | 10 | BLOCKED: built and tested, model accuracy never measured | src/modules/ai, src/modules/reports/forecast.rs, src/config/assistant.rs, 2 migrations, 1 page and 3 changed, tests/pharmacy/assistant.rs, tests/fixtures/assistant, frontend/e2e/{assistant.spec.ts,provider.mjs}, ADR-009 | results below | the owner must authorize a provider, then run `ai:evaluate` | the open decisions in HANDOFF.md

  | Command | Result |
  |---|---|
  | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | pass |
  | `cargo test --locked` | 79 passed, 0 failed, 1 on request (10 unit, 16 access, 2 API, 4 framework smoke, 47 pharmacy) |
  | `npm run test:e2e` | 23 passed, 0 failed |
  | `npm audit`, `cargo audit` (395 dependencies) | no known vulnerabilities |
  | `migrate` on the development database | pass, 2 migrations |
  | `ai:evaluate` | runs, but only against `frontend/e2e/provider.mjs`, which reads nothing. **No real model was ever asked, so its accuracy is unknown** |
  | Gate 10, forecast accuracy on made-up use | off by 10% on average for steady use, 28% for use that doubles in 100 days |
  | Gate 10, human review: nothing the model returns is saved; each medicine of a prescription is picked by a person; a prescription still waits for a pharmacist | pass |
  | Gate 10, permissions: a question can't reach a report outside the person's list, even when the model picks one; off by default, by tenant and by server | pass |
  | Found on the way | The low stock list subtracted received base units from ordered packs, so a partly received order looked almost not ordered. Fixed, with a test |
  | Failures on the way | Browser tests met the sign-in limit again; they now share one sign-in per person over the whole run. Two older tests assumed that they alone used their tenant. axe found a list with a wrong role and a button whose name differed from its text. All fixed |

- 2026-12-28 | Backup, restore, readiness | after 10 | VERIFIED on made-up data | scripts/{backup,restore}.sh, src/console/check.rs, src/routes/api.rs, tests/backup.sh, tests/api.rs, tests/pharmacy/compliance.rs, CI, ADR-010, no migration | results below | the owner decides RPO, RTO, retention and who holds the keys; rehearse with real volumes | medicine import
- 2026-12-28 | Medicine import | 02 gap | VERIFIED | src/modules/medicines/{import,handlers}.rs, frontend/src/components/MedicineImport.vue, Medicines page, template, tests/pharmacy/medicines.rs, frontend/e2e/import.spec.ts, dependency `csv`, no migration | results below | none | the open decisions in HANDOFF.md

  | Command | Result |
  |---|---|
  | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | pass |
  | `cargo test --locked` | 84 passed, 0 failed, 2 on request (10 unit, 16 access, 4 API, 4 framework smoke, 50 pharmacy) |
  | `npm run test:e2e` | 24 passed, 0 failed |
  | `tests/backup.sh` | pass: 80 tables and 5 files came back the same; backup 1 s, restore 4 s, for a tiny database. Refused: a damaged backup, a database with tables, a folder with files. A wrong `APP_KEY` was noticed |
  | A MySQL user with only SELECT, SHOW VIEW and TRIGGER | can make the dump |
  | `cargo test --test pharmacy largest_import -- --ignored --nocapture` | 2,000 medicines: preview 1 s, import 27 s (debug build) |
  | `npm audit`, `cargo audit` | no known vulnerabilities |
  | Not run | The CI workflow on GitHub; a restore of a large database; a copy to another place |
  | Found on the way | The CSV reader counts one line too few in files from Windows, so problems named the wrong line. Lines are now counted separately, and a test covers it |

- 2026-12-28 | Container images and staging | after 10 | VERIFIED on this machine, not on a server | Dockerfile, .dockerignore, compose.staging.yaml, docker/{nginx,mysql}, scripts/staging.sh, tests/staging.sh, src/config/proxies.rs, src/app.rs, src/console/check.rs, src/modules/accounting/handlers.rs, scripts/{backup,restore}.sh, CI, ADR-011, no migration | results below | a server, a host name and a mail server | the open decisions in HANDOFF.md

  | Command | Result |
  |---|---|
  | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | pass |
  | `cargo test --locked` | 86 passed, 0 failed, 2 on request (10 unit, 18 access, 4 API, 4 framework smoke, 50 pharmacy) |
  | `npm run test:e2e` | 24 passed. A run beside `cargo test` on a busy machine hit the 20 s limit in 4 tests; alone they pass |
  | `scripts/staging.sh` from nothing | pass: about 5 minutes the first time, 40 s with cached layers |
  | `E2E_URL=https://localhost:8443 npx playwright test` on fresh demo data | 23 passed, without the assistant's test |
  | `tests/staging.sh` after that | pass: HTTPS, redirect, headers, closed MySQL, no root, read-only disk, five forbidden statements refused, backup restored and checked by the image |
  | An update whose first step fails | exit 1, and the running API isn't touched |
  | `tests/backup.sh` | pass: 80 tables, 5 files |
  | `tests/backup.sh pharmacy_smoke_report_volume`, 1 million rows | every table came back the same; backup 3 s, restore 33 s. `data:check` then rightly complains, because that test data has sales without stock movements |
  | `npm audit`, `cargo audit` | no known vulnerabilities in the packages. The base images were not scanned |
  | Found on the way | Behind a proxy everybody shared one address, and with it one sign-in limit. A restored database had no statistics, and one query took over 8 minutes. The backup container couldn't read scans. Reversing a journal entry locked a row that the restricted account may not lock. All fixed; tests cover all but the statistics |
  | Not run | The CI workflow on GitHub; a real server, certificate or mail server; production mode |

- 2026-12-29 | Opening stock import, company profile, CI fixes | after 10 | VERIFIED on this machine | src/shared/table.rs, src/modules/inventory/{opening,adjustments}.rs, src/modules/batches, src/modules/tenants/company.rs, src/config/database.rs, FileImport.vue, OpeningStockImport.vue, Company.vue, 2 migrations | results below | what an invoice must show, from an accountant | a clearer, easier UI

  | Command | Result |
  |---|---|
  | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | pass |
  | `cargo test --locked` | 90 passed, 0 failed, 3 on request (10 unit, 19 access, 4 API, 4 framework smoke, 53 pharmacy) |
  | `npm run test:e2e` | 26 passed, 0 failed |
  | `tests/backup.sh`, `npm audit` | pass, with the new tables and the logo; no known vulnerabilities |
  | `cargo test --test pharmacy largest_opening -- --ignored --nocapture` | 2,000 batches: preview 1 s, submission 13 s, approval 7 s (debug build) |
  | First CI runs on GitHub (52356663923, 52356926104) | **failed**: one API test, and up to 3 browser tests. The API test found a real fault: without `DB_CONNECTION` the app ran on the framework's default connection, without READ COMMITTED. Reproduced with an empty `DB_CONNECTION`, fixed in code. The browser tests ran out of their 20 s on a slow machine; they now get 90 s in CI |
  | CI on GitHub for this commit (52360752706) | pass: both jobs, the second one on the staging images |

- 2026-12-29 | Clearer, easier UI | after 10 | VERIFIED on this machine | frontend/src/{lib/nav.ts,lib/toast.ts,layouts,pages/Home.vue}, CommandPalette, SalesTrend, SetupGuide, StatusBadge, shared components, tests/backup.sh, scripts/staging.sh, no migration | results below | the owner's opinion on the look | see HANDOFF.md

  | Command | Result |
  |---|---|
  | `npm run test:e2e` | first run 28 of 29: a new test failed on its own locator. After the fix, 29 of 29 passed in one run, axe checks included |
  | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `npm run check`, `npm run build` | pass |
  | `cargo test` | not run again: no Rust code changed |
  | Looked at in Chrome | sign-in, home as administrator and manager, medicines, stock, corrections, company, point of sale; home and stock at 390 px |
  | `scripts/staging.sh`, `tests/staging.sh` | pass, after a repair: staging had been created from a shell with development's variables, which Docker Compose prefers to `.env.staging`. The script now drops them first |
  | `tests/backup.sh` | pass: 82 tables and 7 files. Without a local `mysql` and without `MYSQL_RUN` its helper called itself until it crashed; it now stops with a message |
  | Not run | Browser tests against staging on this machine (CI does that); browsers other than Chrome; a screen reader |

- 2026-12-29 | Printable receipts, invoices and credit notes | after 10 | VERIFIED as PDF from Chrome | src/modules/sales/handlers.rs, SalePaper.vue, lib/paper.ts, SaleDetail.vue, PointOfSale.vue, AppShell.vue, no migration | results below | an accountant's confirmation of fields and titles; a real receipt printer | see HANDOFF.md

  | Command | Result |
  |---|---|
  | `cargo fmt`, `cargo clippy --locked --all-targets -- -D warnings`, `npm run check` | pass |
  | `cargo test --locked` | 90 passed, 0 failed, 3 on request |
  | `npm run test:e2e` | 31 passed, 0 failed. The run before had 1 failure: the new test used a cash shift that belongs to another test |
  | PDFs of 50 lines and of a return | one page on 80 and 58 mm rolls, 3 pages on A4, 6 on A5, 1 for the credit note. The first PDFs were squeezed into the width of the hidden menu; fixed for every page that prints |
  | `scripts/staging.sh`, `tests/staging.sh` | pass |
  | Not run | A real receipt printer; browsers other than Chrome; the paper with a wide logo or a very long address |

## Per-task entry
Date | Task ID | Phase | Status | Files | Tests and result | Blockers | Next task
