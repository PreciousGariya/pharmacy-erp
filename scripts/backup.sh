#!/usr/bin/env bash
# Writes one encrypted backup of the database and the private files: docs/DEPLOYMENT.md, "Backup and restore".
#
# BACKUP_DIR         where backups go, one folder each
# BACKUP_PUBLIC_KEY  file with the GPG public key to encrypt to. This machine never needs the private key.
# BACKUP_DATABASE    default: pharmacy
# BACKUP_STORAGE     default: storage/app/private
# BACKUP_KEEP_DAYS   deletes older backups after a good one. Without it, everything is kept.
# MYSQL_RUN          put before the MySQL programs, to run them in a container
#
# mysqldump takes its host, user and password from its own option file (~/.my.cnf).
set -euo pipefail
umask 077

: "${BACKUP_DIR:?set BACKUP_DIR}" "${BACKUP_PUBLIC_KEY:?set BACKUP_PUBLIC_KEY}"
database=${BACKUP_DATABASE:-pharmacy}
storage=${BACKUP_STORAGE:-storage/app/private}
read -ra run <<<"${MYSQL_RUN:-}"
[[ ${BACKUP_KEEP_DAYS:-1} =~ ^[1-9][0-9]*$ ]] || { echo "BACKUP_KEEP_DAYS must be a whole number from 1." >&2; exit 1; }
[[ -d $storage ]] || { echo "There is no folder $storage. Set BACKUP_STORAGE." >&2; exit 1; }

encrypt() { gpg --batch --yes --quiet --compress-algo none --recipient-file "$BACKUP_PUBLIC_KEY" --output "$1" --encrypt; }

mkdir -p "$BACKUP_DIR"
name=pharmacy-$(date -u +%Y%m%dT%H%M%SZ)
partial=$BACKUP_DIR/$name.partial
mkdir "$partial"
trap 'rm -rf "$partial"' EXIT

# The database first, so that every scan it names is already in the folder...
"${run[@]}" mysqldump --single-transaction --quick --set-gtid-purged=OFF --no-tablespaces --hex-blob "$database" |
    gzip | encrypt "$partial/database.sql.gz.gpg"
# tar gives 1 when a file came or went meanwhile, such as an export whose week ended...
{ tar -C "$storage" -cz . || [[ $? -eq 1 ]]; } | encrypt "$partial/files.tar.gz.gpg"
(cd "$partial" && sha256sum -- *.gpg >SHA256SUMS)

# In a container this runs as root, but the backup belongs to the owner of the folder...
[[ $EUID -ne 0 ]] || chown -R --reference="$BACKUP_DIR" "$partial"

# Only a finished backup gets its name...
mv "$partial" "$BACKUP_DIR/$name"
echo "$BACKUP_DIR/$name"

if [[ -n ${BACKUP_KEEP_DAYS:-} ]]; then
    find "$BACKUP_DIR" -mindepth 1 -maxdepth 1 -type d -name 'pharmacy-????????T??????Z' \
        -mmin "+$((BACKUP_KEEP_DAYS * 1440))" -exec rm -rf {} +
fi
