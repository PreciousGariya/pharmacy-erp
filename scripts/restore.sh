#!/usr/bin/env bash
# Restores a backup into a new database and a new folder. It never writes over existing data.
#
#   scripts/restore.sh <backup folder> <new database> <new folder for the private files>
#
# Needs the GPG private key in the keyring, and MySQL's option file or MYSQL_RUN as scripts/backup.sh does.
set -euo pipefail
umask 077

[[ $# -eq 3 ]] || { sed -n '2,6s/^# \{0,1\}//p' "$0" >&2; exit 1; }
backup=$1 database=$2 storage=$3
read -ra run <<<"${MYSQL_RUN:-}"
[[ $database =~ ^[A-Za-z0-9_]+$ ]] || { echo "Use only letters, digits and _ in the database's name." >&2; exit 1; }

mysql() { "${run[@]}" mysql "$@"; }
decrypt() { gpg --batch --quiet --decrypt "$backup/$1"; }

tables=$(mysql -N -e "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = '$database'" </dev/null)
[[ $tables == 0 ]] || { echo "Database $database already holds tables. Name a new one." >&2; exit 1; }
if [[ -e $storage && -n $(ls -A "$storage") ]]; then
    echo "$storage isn't empty. Name a new folder." >&2
    exit 1
fi

# Read all of it before writing any of it. mysqldump ends a complete dump with this line...
(cd "$backup" && sha256sum --check --quiet SHA256SUMS)
decrypt files.tar.gz.gpg | tar -tz >/dev/null
[[ $(decrypt database.sql.gz.gpg | gunzip | tail -n 1) == "-- Dump completed"* ]] ||
    { echo "The database dump is incomplete." >&2; exit 1; }

mysql -e "CREATE DATABASE IF NOT EXISTS \`$database\`" </dev/null
decrypt database.sql.gz.gpg | gunzip | mysql "$database"
# Without fresh statistics MySQL picks plans that make some pages take minutes...
mysql -N -e "SELECT CONCAT('ANALYZE TABLE $database.\\\`', table_name, '\\\`;') FROM information_schema.tables
    WHERE table_schema = '$database'" </dev/null | mysql >/dev/null
# Nobody stays signed in, and old locks don't hold...
mysql "$database" -e "DELETE FROM sessions; DELETE FROM cache; DELETE FROM cache_locks" </dev/null
mkdir -p "$storage"
decrypt files.tar.gz.gpg | tar -C "$storage" -xz

echo "Restored into database $database and $storage. Now run \`pharmacy-erp data:check\` against them."
