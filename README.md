# Pharmacy ERP — Laravel Rust starter

Enterprise pharmacy management for Indian retail, hospital and wholesale pharmacies. Standalone first; optional COCO HMIS integration. Multi-tenant and multi-branch design.

## What is included
Architecture and implementation specifications, phased backlog, developer handoff, and a running Laravel for Rust application with a Vue frontend: sign-in with optional two-factor codes, tenants, branches, members, roles and an audit trail; medicines, batches and stock; purchases and transfers; point of sale, prescriptions and returns; payments, cash shifts and a journal; compliance gate, register, expiry and recalls; reports and exports. **Not for real dispensing**: nothing has passed a compliance review, receipts say they are trial receipts, and there is no production deployment. docs/PROGRESS.md says what is verified.

## Start here
1. Read [AGENTS.md](AGENTS.md), [HANDOFF.md](HANDOFF.md) and [docs/START_HERE.md](docs/START_HERE.md).
2. Read [ADR-001](docs/adr/001-framework-selection.md) for the framework, its version and its constraints.
3. Set up locally (needs Rust 1.99+, Docker and Node 24):

```shell
cp .env.example .env              # set DB_PASSWORD and DB_ROOT_PASSWORD (letters and digits only)
docker compose up -d --wait       # MySQL 8.4 on 127.0.0.1:3309
cargo run -- key:generate
cargo run -- migrate
cargo run -- db:seed               # demo data; sign in as admin@asha.example, demo-password-1
cargo run                         # http://127.0.0.1:8000/api/v1/version
cargo run -- queue:work           # makes report exports, in another terminal
cargo run -- schedule:work        # deletes old exports, in another terminal
cd frontend && npm ci && npm run dev   # http://localhost:5173, in another terminal
```

   A pharmacy without demo data: `cargo run -- tenant:create --help`. Emails, such as password links, go to the log.

   Container images and a staging that is laid out like production: `scripts/staging.sh`.
   Backup, restore and health checks: [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md).

4. Check a change: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and in `frontend/` `npm run build` and `npm run test:e2e`.

## Documents
- [Requirements](docs/REQUIREMENTS.md) · [Architecture](docs/ARCHITECTURE.md) · [Data model](docs/DATABASE_DESIGN.md)
- [Business rules](docs/BUSINESS_RULES.md) · [API specification](docs/API_SPECIFICATION.md)
- [Security and RBAC](docs/SECURITY_RBAC.md) · [UI/UX](docs/UI_UX_GUIDELINES.md)
- [Compliance](docs/COMPLIANCE.md) · [Testing](docs/TESTING.md) · [Deployment](docs/DEPLOYMENT.md)
- [Roadmap](docs/DEVELOPMENT_PLAN.md) · [Progress](docs/PROGRESS.md) · [Agent prompt](docs/START_HERE.md)
- Domain specifications in docs/modules/ and phase acceptance gates in docs/phases/.

All prices, rules and document formats are proposed specifications; validate Indian statutory requirements and configured tax/medicine classifications before real transactions. No real patient data or credentials are included.
