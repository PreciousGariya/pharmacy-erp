#!/bin/sh
# Serves the API on port 8110 with the demo data in its own database, emptied on every start.
set -eu
cd "$(dirname "$0")/../.."

# CI sets DATABASE_URL instead of having a .env...
if [ -z "${DATABASE_URL:-}" ]; then
    . ./.env
fi
# Always pharmacy_e2e, whatever database .env names: migrate:fresh drops every table.
export DATABASE_URL="${DATABASE_URL%/*}/pharmacy_e2e"
export APP_ENV=local MAIL_MAILER=log LOG_CHANNEL=stderr BCRYPT_ROUNDS=4
# e2e/provider.mjs, never a real provider, whatever .env names...
export AI_PROVIDER=anthropic ANTHROPIC_BASE_URL=http://127.0.0.1:5184 ANTHROPIC_API_KEY=not-a-key

rm -rf frontend/node_modules/.e2e-sessions
cargo build --locked
target/debug/pharmacy-erp migrate:fresh --seed --force
# Makes the report exports. It ends with this script's process group...
target/debug/pharmacy-erp queue:work &
exec target/debug/pharmacy-erp serve --port 8110
