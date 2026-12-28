#!/usr/bin/env bash
# Backs up a synthetic database, restores it into another one, and checks what came back.
#
#   tests/backup.sh [source database, default pharmacy_e2e]
#
# Needs DATABASE_URL and APP_KEY (from .env if unset), and access to MySQL as scripts/backup.sh describes.
# It drops and recreates pharmacy_rehearsal, nothing else.
set -euo pipefail
cd "$(dirname "$0")/.."

[[ -n ${DATABASE_URL:-} && -n ${APP_KEY:-} ]] || . ./.env
source=${1:-pharmacy_e2e}
target=pharmacy_rehearsal
read -ra run <<<"${MYSQL_RUN:-}"
# `env` finds the program, never this function...
mysql() { "${run[@]}" env mysql -N "$@" </dev/null; }
fail() { echo "FAILED: $*" >&2; exit 1; }

work=$(mktemp -d)
export GNUPGHOME=$work/gnupg
trap 'gpgconf --kill gpg-agent || true; rm -rf "$work"' EXIT
mkdir -m 700 "$GNUPGHOME"
gpg --batch --quiet --passphrase '' --quick-generate-key backup@pharmacy.example default default never 2>/dev/null
gpg --armor --export >"$work/public.asc"

mysql -e "DROP DATABASE IF EXISTS $target"
# One backup that is due for deletion, and a folder that isn't a backup...
mkdir -p "$work/backups/pharmacy-20200101T000000Z" "$work/backups/keep-me"
touch -d '10 days ago' "$work"/backups/*
started=$SECONDS
backup=$(BACKUP_KEEP_DAYS=7 BACKUP_DIR=$work/backups BACKUP_PUBLIC_KEY=$work/public.asc BACKUP_DATABASE=$source scripts/backup.sh)
echo "Backup: $((SECONDS - started)) s, $(du -sh "$backup" | cut -f1)"

[[ $(ls "$work/backups" | sort | tr '\n' ' ') == "keep-me $(basename "$backup") " ]] || fail "wrong backups were deleted"

# A damaged backup is refused before anything is written...
cp -r "$backup" "$work/damaged"
truncate -s -100 "$work/damaged/database.sql.gz.gpg"
! scripts/restore.sh "$work/damaged" $target "$work/files" 2>/dev/null || fail "restored a damaged backup"
[[ $(mysql -e "SELECT COUNT(*) FROM information_schema.schemata WHERE schema_name = '$target'") == 0 ]] ||
    fail "a damaged backup made a database"

started=$SECONDS
app=$work/app
scripts/restore.sh "$backup" $target "$app/storage/app/private"
echo "Restore: $((SECONDS - started)) s"
! scripts/restore.sh "$backup" $target "$work/files" 2>/dev/null || fail "restored over an existing database"
! scripts/restore.sh "$backup" pharmacy_rehearsal_2 "$app/storage/app/private" 2>/dev/null || fail "restored over existing files"

# Every table holds the same rows, but for the ones that a restore empties...
diff -r storage/app/private "$app/storage/app/private" || fail "the files differ"
tables=$(mysql -e "SELECT table_name FROM information_schema.tables WHERE table_schema = '$source'
    AND table_name NOT IN ('sessions', 'cache', 'cache_locks') ORDER BY table_name")
checksums() { mysql "$1" -e "CHECKSUM TABLE $(paste -sd, <<<"$tables")" | sed "s/^$1\.//"; }
diff <(checksums "$source") <(checksums $target) || fail "the tables differ"
[[ $(mysql $target -e "SELECT COUNT(*) FROM sessions") == 0 ]] || fail "sessions came back"

cargo build --locked --quiet
program=$PWD/target/debug/pharmacy-erp
export DATABASE_URL="${DATABASE_URL%/*}/$target" APP_KEY
(cd "$app" && "$program" data:check) || fail "the restored data has problems"
wrong="base64:$(openssl rand -base64 32)"
! (cd "$app" && APP_KEY=$wrong "$program" data:check) >/dev/null 2>&1 || fail "a wrong key went unnoticed"

mysql -e "DROP DATABASE $target"
echo "PASSED: $(wc -l <<<"$tables") tables and $(find storage/app/private -type f | wc -l) files came back the same."
