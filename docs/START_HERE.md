# Initial prompt for Codex / development agent

Read AGENTS.md, HANDOFF.md, docs/REQUIREMENTS.md, docs/ARCHITECTURE.md, docs/DEVELOPMENT_PLAN.md and docs/phases/00-foundation.md. Inspect the current directory and existing repository before modifying anything. Use Superpowers and Ponytail if installed and applicable.

First identify the exact Laravel Rust framework and validate the project's dependencies and runtime locally. Do not replace it with PHP Laravel, a different Rust framework, or another language without approval. Produce ADR-001 and a short concrete implementation plan. Establish reproducible setup, migration/test conventions, CI checks and local test databases. Only proceed into Phase 1 once the chosen framework is confirmed and the Phase 0 gate is met.

Implement sequentially by phase and vertical slice. Prioritize robust tenant scoping, batch inventory, stock ledger, FEFO, atomic POS, and payments over visual-only mocks. Reuse shared services. Update docs/PROGRESS.md and HANDOFF.md after every task, including exact verification evidence and unresolved blockers. Do not mark any phase done until acceptance tests pass. Never use production credentials or real patient records during development.
