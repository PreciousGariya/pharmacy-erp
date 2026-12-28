# Migrations
Rust files compiled into the binary; format and rules in ADR-001. Forward-only: never edit or rename one that has run on a shared database. One table change per file, because MySQL commits on every DDL statement. Follow docs/DATABASE_DESIGN.md.

`cargo run -- migrate` · `cargo run -- migrate:status` · `cargo run -- migrate:fresh` (drops every table; local only)
