# Architecture
## Proposed stack
Laravel for Rust 0.7 on Axum and Tokio (ADR-001), MySQL 8.4 through the framework's own query layer, Vue 3 + TypeScript + Tailwind + shadcn-vue, Pinia, database-backed sessions/cache/jobs with Redis only when measurements call for it, Nginx, Docker, structured logs, OpenAPI. Optional Python/FastAPI OCR/AI later; no initial microservices.
## Boundaries
Modular monolith. HTTP handlers validate/authenticate and call application use cases; domain services enforce invariants; repository adapters persist within transaction; integrations behind ports; DTOs distinct from persistence models. Dependency direction inbound adapter -> application -> domain <- infrastructure. Avoid generic repository abstraction unless useful.
## Tenancy
Proposed shared-schema tenant_id on owned tables with composite scoped FKs/unique indexes and mandatory query guard; platform tables separate. Validate in ADR against stronger DB-per-tenant option. Branch membership and warehouse scope explicit. Tenant context trusted from server session/API token; never trust client-only branch selection. Background jobs carry scoped IDs and reconstruct context. Tenant-specific exports/object keys/cache keys. Platform operator access explicit, temporary, audited.
## Posting pipeline
Request -> auth/RBAC -> request validation -> idempotency lookup -> transaction -> lock document and sorted stock/balance rows -> validate stock, prescription, rates, privileges -> insert posted rows + movement + accounting/payment records + outbox -> commit -> async print/notifications. Use database uniqueness to resolve retries. External network calls outside transaction. Gateway confirmation requires authenticated callback and amount/currency/order binding.
## Integrations
HMIS IDs mapped by tenant, hospital and external key; inbound/outbound events retry with idempotency. No clinical data beyond purpose. API errors clearly indicate unavailable integration. Payment adapters handle signature checks, replay prevention, refunds, reconciliation.
## Deployment boundary
One API service + worker + DB + optional Redis initially. Separate dev/staging/prod. Health/readiness, migrations controlled, encrypted secrets, storage and recovery rehearsal. Do not add containers that cannot actually start until official bootstrap is confirmed.
