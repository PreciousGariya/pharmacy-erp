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
After Phase 0, document actual framework commands. Baseline Rust: cargo fmt --check, cargo clippy --all-targets -- -D warnings, cargo test, cargo build. Frontend after bootstrap: typecheck/lint/test/build documented from actual package scripts. Never claim verification without logs; ensure secrets never enter fixtures.
