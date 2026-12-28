#!/bin/bash
# Creates the database and its three accounts, and gives each only what it needs. Safe to repeat: it runs before the
# migrations, which need their account, and after them, because rights are given table by table.
set -euo pipefail

for name in DB_NAME DB_MIGRATE_PASSWORD DB_APP_PASSWORD DB_BACKUP_PASSWORD; do
    [[ ${!name} =~ ^[A-Za-z0-9_]+$ ]] || { echo "$name may only hold letters, digits and _." >&2; exit 1; }
done
root() { mysql -h mysql -u root "$@"; }

root <<SQL
CREATE DATABASE IF NOT EXISTS $DB_NAME;
CREATE USER IF NOT EXISTS pharmacy_migrate@'%', pharmacy_app@'%', pharmacy_backup@'%';
ALTER USER pharmacy_migrate@'%' IDENTIFIED BY '$DB_MIGRATE_PASSWORD',
    pharmacy_app@'%' IDENTIFIED BY '$DB_APP_PASSWORD', pharmacy_backup@'%' IDENTIFIED BY '$DB_BACKUP_PASSWORD';
GRANT ALL PRIVILEGES ON $DB_NAME.* TO pharmacy_migrate@'%';
GRANT SELECT, SHOW VIEW, TRIGGER ON $DB_NAME.* TO pharmacy_backup@'%';
GRANT SELECT ON $DB_NAME.* TO pharmacy_app@'%';
SQL

# The application can add to these, but never change or remove what is there...
root -N -e "SELECT CONCAT('GRANT INSERT',
        IF(table_name IN ('audit_events', 'stock_movements', 'journal_entries', 'journal_lines'), '', ', UPDATE, DELETE'),
        ' ON $DB_NAME.', table_name, ' TO pharmacy_app@\'%\';')
    FROM information_schema.tables WHERE table_schema = '$DB_NAME' AND table_name <> 'migrations'" | root
