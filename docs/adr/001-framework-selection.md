# ADR-001: Laravel Rust framework
Status: **accepted** — approved by the owner on 2026-12-28.

## Decision
Use **Laravel for Rust**, the first-party framework from the Laravel team.

| Item | Value |
|---|---|
| Crate / version | `laravel-rust` 0.7.0 (2026-12-26), locked in Cargo.lock |
| Source | https://github.com/laravel/rust-framework (tag v0.7.0) · template https://github.com/laravel/rust · docs https://laravel.com/rust/docs |
| License | MIT |
| Toolchain | Rust 1.99 or later, edition 2024. Verified on 1.101.0 |
| Built on | Axum and Tokio |
| Features enabled | `database-mysql`, and `minijinja` because the framework's emails are templates. `inertia` is off |

Why this one: it is the only framework published by Laravel itself, and the owner's sibling project `coco_rust` already uses the same crate (0.5). The many "Laravel-inspired" community crates are different products and were not evaluated further.

## Evidence (MySQL 8.4, local container, 2026-12-28)
Tests are in `tests/framework_smoke/`; they are fixtures, not product features.

| Capability | Proof |
|---|---|
| Migrations | 4 application migrations run by the real binary; `migrate:status` lists them as ran |
| Tenant-scoped foreign key | A composite `(tenant_id, batch_id)` key rejects a child row of another tenant |
| Non-negative stock | A check constraint rejects quantity -1 |
| Exact money | `DECIMAL(19,4)` value `123456789012345.6789` round-trips through `Decimal` unchanged |
| Rollback | A failed transaction leaves no row |
| Row locks | 8 concurrent sales of 1 unit: exactly 1 succeeds. With `lock_for_update` removed, all 8 succeed, so the test detects overselling |
| Session auth | Guest 401, wrong password 422, login, authorized read, logout, replayed cookie 401 |
| CSRF | State change without a token: 403 `token-mismatch` |
| Jobs | A job dispatched in a rolled-back transaction is never queued; a committed one runs through `queue:work` |
| HTTP | Real server answers `/up` and `/api/v1/version`, JSON 404 for unknown routes, exits 0 on SIGTERM |

## Consequences and constraints
- **Beta.** Upstream warns that releases before 1.0 may break APIs. 0.6 and 0.7 were both tagged on 2026-12-26 and both contain breaking changes. Upgrade deliberately: read upstream `docs/upgrade.md`, then run the full suite.
- **Migrations are forward-only.** There is no rollback command. MySQL also commits on every DDL statement, so a failed migration can be half applied. Rule: one table change per migration file; recovery is a new forward migration, or a restore from backup.
- **Login must be a `web`-group route.** With `stateful_api()`, `/api` routes get a session only once the browser holds the session cookie. Register `POST /api/v1/auth/login` in the web group; the URL in the API specification does not change. A route that issues the CSRF cookie is needed first.
- **After-commit callbacks are in memory**, and `dispatch` inside a transaction pushes the job only after commit. A crash between the two loses the job, so this is not a transactional outbox. The `outbox_events` table in DATABASE_DESIGN.md is still required for payments, stock events and integrations.
- **`/up` does not check the database.** A readiness check is still to be added (DEPLOYMENT.md).
- **`refresh_database` tests run in one rolled-back transaction**, so they cannot prove concurrency. Concurrency tests use a separate committed database (`tests/framework_smoke/support.rs`).
- The library must be named `app`. A few framework routes, such as the signed `/_workflow/resume`, are registered automatically.

## Choices made with it (safe defaults, reversible)
- MySQL 8.4 LTS, not 8.0, which reached end of life in April 2026.
- Sessions, cache and queue use the framework's database drivers. Redis is a Cargo feature to add when measurements call for it.
- The frontend stays a separate Vue 3 app in `frontend/` using the JSON API, as already specified. The official template's React + Inertia frontend was left out.
- Browser clients use a session cookie with CSRF. No cross-origin access is granted.

## Not yet verified
Load and latency targets, MySQL failover, backup and restore, release build and container image, CI on GitHub (workflow written, never run), and framework MFA, token and storage features. Each belongs to the phase that uses it.

## Alternatives
Plain Axum + SQLx: more mature parts, but auth, sessions, CSRF, jobs, migrations and test isolation would have to be assembled here, and it is not the framework the owner selected. It is the fallback if the beta status is unacceptable.
