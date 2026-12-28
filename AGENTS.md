# AGENTS.md — Pharmacy ERP
## Mission
Build a production-grade standalone pharmacy ERP using the owner's selected Laravel Rust framework, with modular monolith backend and Vue 3/TypeScript frontend. Support retail first, then hospital and wholesale features. Do not create a new or duplicate project when working inside an existing repository.

## Mandatory workflow
- Read README, HANDOFF, docs/PROGRESS, relevant module and phase files before any implementation. Inspect git status, existing code, framework versions, migrations and tests. Preserve uncommitted work.
- If Superpowers and Ponytail skills are installed, use their applicable workflows; do not pretend they are available.
- Start with Phase 0; verify the framework from its official source/version. Document choices in ADRs. Never assume PHP Laravel packages, Artisan commands or Eloquent are Rust-compatible.
- Make one coherent vertical slice at a time: migration, domain rules, persistence, API, authorization, frontend, tests, docs. Reuse conventions; no duplicate auth, payment, inventory or logging engines.
- Do not skip functionality by replacing it with static mock data or TODO-only screens. Mark unimplemented integrations clearly.
- After each task run available formatting, lint, build and targeted tests; record exact commands/results (including failures). Do not claim tests passed if not run.
- Update HANDOFF.md and docs/PROGRESS.md, plus relevant specifications and ADRs. State current phase, changed files, migrations, verified flows, open blockers, next actionable task.
- No destructive migrations, force push, production changes, secret commits or production data imports without explicit authorization. Use synthetic fixtures.
- If an actual business decision is missing, record a safe reversible default or ask; never invent a statutory rule or mark it validated.

## Non-negotiable technical rules
- Resolve tenant and branch from authenticated membership, not merely a client header. All reads, writes, reports, export jobs and storage paths scoped; deny by default. App/service identity separate from users.
- MySQL transactions and deterministic row locks for stock and payment posting; no overselling, negative saleable stock, payment duplication, cross-tenant data leakage. Test simultaneous checkout.
- Store money as DECIMAL / Rust Decimal; pack quantities in integer base units where possible, explicit rational conversion for packaging, no floats. Quantization/rounding policy defined in business rules.
- Stock movement is append-only; derived balances atomically maintained and reconciled. No direct stock editing. Batch and location dimensions required. FEFO eligible batches only.
- Posted financial documents immutable; correction via linked adjustment/reversal, no hard deletion. Preserve historical tax/rate and units snapshot.
- Idempotent commands, unique constraints and transactional outbox. External payments use pending/confirmed state; NEVER hold database locks during network calls.
- Typed statuses and state transitions, validated inputs, parameterized queries, safe errors, no production unwrap/panic paths. Secrets outside repo.
- No automated prescribing, diagnosis or silent substitution. Pharmacist verification for applicable dispensing; block expired, recalled and quarantined stock.
- UI must be functional, accessible, responsive and keyboard-friendly; POS performance over decorative motion.

## Definition of done
Acceptance criteria passed; scope/permissions enforced; errors tested; migration and rollback/recovery documented; no sensitive data in log; build and tests verified; docs and handoff updated. A phase is not complete merely because screens exist.
