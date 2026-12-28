# ADR-006: Reports and exports
Status: accepted 2026-12-28, under the owner's instruction to continue without asking. Points under "To confirm" stay open.

## Decision
**One definition per report.** `modules/reports` holds a fixed catalogue: title, meaning, columns, permissions and one query. The page, the totals and the files all read from it. There is no report builder and no free query.

**Posted data only.** Sales, returns, invoices, payments and cost layers are read where they are posted; there are no summary tables to fall behind. A credit note counts on its own date, not on the date of the sale. The tests compare each total with its account in the journal.

**Scope.** A report covers the selected branch, or every branch in which the member holds all of its permissions. Cost columns are left out by the server unless the member has `finance.cost.view` in each of those branches. The register needs `prescriptions.view` too. The audit trail needs `audit.view` for the whole organization, because it isn't divided by branch.

**Exports.** They need `reports.export`, run on the queue, and check the person's permissions again when they are made and when they are downloaded. Files are encrypted with `APP_KEY`, belong to one person and are deleted after 7 days. Asking and downloading are audited. CSV text that begins like a formula gets an apostrophe. PDF is the browser's "Save as PDF", which prints every script correctly; it holds the rows the page shows, at most 1,000.

**Limits.** A period is at most 366 days and a report at most 50,000 rows. Over 100,000 sales, 200,000 sale lines and 300,000 journal lines each report must answer within 3 seconds in a debug build: `cargo test --test pharmacy volume -- --ignored --nocapture`.

**Dependency.** `rust_xlsxwriter` 0.107 (MIT or Apache-2.0) writes Excel files. Writing that format by hand isn't worth it.

## To confirm
- The GST reports list what was posted. Whether their layout fits a return, and the split into CGST, SGST and IGST, is for an accountant.
- Dues are counted in days since the invoice date, in steps of 30.
