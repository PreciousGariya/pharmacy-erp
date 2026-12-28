# Test strategy
Unit tests for conversion, Decimal rounding, discounts, FEFO, state machines and payment allocation. Integration tests against isolated MySQL with actual constraints and transactions. E2E browser tests for authorized roles, POS, purchase, return and reports; accessibility and printer review.
## Blocking scenarios
- Two cashiers attempt last tablet; exactly one succeeds, stock nonnegative; consistent invoice/payment/movement counts.
- Repeated checkout, GRN, transfer receipt and webhook idempotent; changed payload with same key fails.
- Purchase 10+1 received quantity and landed cost; no duplication when supplier invoice posts.
- FEFO skips expired/recall/quarantine; lot eligibility rechecked during checkout; unauthorized price override fails.
- 2 strips + 3 tablets gives 23; return may not exceed original allocation; quarantine disposition blocks sale.
- Split payment, partial credit, advance allocation, failed/pending gateway and verified refund; balancing and no over-refund.
- Cross-tenant branch/document/report/attachment access denied; stale membership revoked; unprivileged cost field inaccessible.
- Prescription requirement, pharmacist role, register/audit controls tested before dispensing.
- Dispatch creates in-transit bucket; receiving exactly once, partial/variance recorded.
- Stock ledger reconciles balance, journal balanced, invoices totals match exports. Shift close variance recorded.
- Restore backup in clean environment and check integrity; migration against previous test schema. Load test realistic catalogue, simultaneous cashiers and report exports.
## Commands
Rust, with the MySQL from compose.yaml running: cargo fmt --check, cargo clippy --all-targets -- -D warnings, cargo test, cargo audit. Default tests roll back in one transaction; anything about concurrency or a worker needs a committed database (see tests/README.md). Frontend, in `frontend/`: npm run build (includes the type check), npm audit, npm run test:e2e (needs Chrome; starts its own API and the `pharmacy_e2e` database, with axe accessibility checks). On a machine whose remote desktop session has gone away, headless Chrome hangs on its first page: run the browser tests with `env -u DISPLAY`. Never claim verification without logs; ensure secrets never enter fixtures.

## Staging
`tests/staging.sh` checks a running staging from outside, then backs it up and restores the copy beside it. Run it when staging holds some scans: an empty one hides problems. `E2E_URL=https://localhost:8443 npm run test:e2e` runs the browser tests against staging with its Nginx, its headers and its restricted database account, on a database that holds only the fresh demo data. The assistant's test is left out there, because staging has no provider. `cargo test` runs with full rights, so only this shows that a query needs more than the application may do.

## Backup
`tests/backup.sh` backs up `pharmacy_e2e`, restores it into `pharmacy_rehearsal` and compares every table and file. `tests/backup.sh <database>` takes another one. Run the browser tests first, so that there is something to restore, and don't run it beside them. With the MySQL in compose.yaml:

    set -a; . ./.env; set +a
    MYSQL_PWD=$DB_ROOT_PASSWORD MYSQL_RUN="docker compose exec -T -e MYSQL_PWD mysql" tests/backup.sh

`cargo test --test pharmacy largest_import -- --ignored --nocapture` measures the largest medicine import.

## Assistant
No test reaches a real provider: Rust tests use the framework's fakes and an address where nothing listens, browser tests use `frontend/e2e/provider.mjs`. `ai:evaluate` is the only thing that asks a real one. `frontend/e2e/make-assistant-fixtures.mjs` draws its papers.

## Browser tests
`as()` shares one sign-in per person over the whole run, because the server allows 30 a minute from one address. Use `signIn()` for someone who changes branch or signs out. Tests also share the tenants, so find records by name.
