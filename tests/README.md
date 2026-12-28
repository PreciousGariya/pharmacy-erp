# Tests
Run against the MySQL in compose.yaml: `cargo test`. Mandatory scenarios are in docs/TESTING.md.

- `#[laravel::test]` gives each test an isolated, rolled-back database copy.
- `framework_smoke/` is the Phase 00 gate. Its `support::committed` shows how to test concurrency, which needs real commits.
- `access/` is the Phase 01 gate: tenant and branch isolation, roles, members, sessions and two-factor sign-in.
- Browser tests are in `frontend/e2e/`.
