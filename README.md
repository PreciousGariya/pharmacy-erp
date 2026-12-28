# Pharmacy ERP — Laravel Rust starter

Enterprise pharmacy management for Indian retail, hospital and wholesale pharmacies. Standalone first; optional COCO HMIS integration. Multi-tenant and multi-branch design.

## What is included
Architecture and implementation specifications, phased backlog, developer handoff, domain directory skeleton, a dependency-free Rust bootstrap and a sample local environment. This is **not** an implemented Laravel Rust app, working frontend, migration set, or production deployment.

## Start here
1. Read [AGENTS.md](AGENTS.md), [HANDOFF.md](HANDOFF.md) and [docs/START_HERE.md](docs/START_HERE.md).
2. Identify the exact Laravel Rust framework repository/package and version used by the project owner. Do not silently substitute another framework. Validate capabilities in Phase 0.
3. Run `cargo check` and `cargo test` on a machine with Rust installed. The initial binary only prints bootstrap status; no database or HTTP endpoints exist.
4. Copy .env.example to .env for local setup only; create non-production credentials.
5. Adopt the framework's official project layout, record changes, and implement Phase 1 only once Phase 0 passes.

## Documents
- [Requirements](docs/REQUIREMENTS.md) · [Architecture](docs/ARCHITECTURE.md) · [Data model](docs/DATABASE_DESIGN.md)
- [Business rules](docs/BUSINESS_RULES.md) · [API specification](docs/API_SPECIFICATION.md)
- [Security and RBAC](docs/SECURITY_RBAC.md) · [UI/UX](docs/UI_UX_GUIDELINES.md)
- [Compliance](docs/COMPLIANCE.md) · [Testing](docs/TESTING.md) · [Deployment](docs/DEPLOYMENT.md)
- [Roadmap](docs/DEVELOPMENT_PLAN.md) · [Progress](docs/PROGRESS.md) · [Agent prompt](docs/START_HERE.md)
- Domain specifications in docs/modules/ and phase acceptance gates in docs/phases/.

All prices, rules and document formats are proposed specifications; validate Indian statutory requirements and configured tax/medicine classifications before real transactions. No real patient data or credentials are included.
