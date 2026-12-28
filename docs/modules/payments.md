# Unified payments

## Scope
Cash, UPI, card, split, partial, credit, advance, gateway pending/captured/cancelled, refunds and allocations.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Idempotent verified webhook, amount/currency match, no over-allocation or fake success.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md.

## Implemented
`src/modules/payments` (ADR-004). Cash, UPI, card and bank transfers count at once: the person who takes them confirms them. `record` is the only way in, `allocate` the only way to settle a document, and both lock what they change. Refunds stop at what was paid for the returned goods. Cash needs an open shift of the person who handles it.

`gateway.rs` holds the online flow: a request makes a pending payment, and only a signed message with the same amount and currency captures it. Each message is stored and applied once.

Not built: a real provider, and with it a page to ask for an online payment; refunds and chargebacks through a provider; card terminals.
