# Deployment plan
Dev/staging/prod separated. After framework verification, create reproducible Docker build pinned by version; runtime as non-root, no dev tools in runtime image, Nginx HTTPS, separate worker and API. MySQL least-privileged service users, Redis private network if chosen, protected storage, secret injection. No database exposed publicly.

CI: format/lint, dependency/security checks, unit/integration tests on synthetic MySQL, frontend checks, migration compatibility, build image, deploy staging, E2E, approval, controlled prod rollout. Before release take verified backup; migration compatibility and explicit rollback/recovery plan. Never assume destructive schema rollback is safe.
Observability: health/readiness endpoints, request ID, latency/error/queue metrics, slow queries, stock/ledger reconciliation, alerts and log redaction. Nightly backup policy with tested restore, encrypted off-host copies, retention according to approved rules; set RPO/RTO with owner. Document tenant-specific disaster recovery and incident contacts.

## Staging
The reasons are in ADR-011. Needs Docker and the repository, nothing else. **Made-up data only.**

```shell
scripts/staging.sh      # builds the images, starts or updates staging at https://localhost:8443
tests/staging.sh        # checks it from outside, and that a backup of it restores
```

The first run writes `.env.staging` with random secrets, and signs its own certificate, about which the browser warns. For another address, set these before the first run: `APP_URL=https://staging.example LISTEN=0.0.0.0 HTTPS_PORT=443 HTTP_PORT=80 scripts/staging.sh`. Then replace `cert.pem` and `key.pem` in `storage/staging/tls` with real ones and restart `web`.

Every other command goes through Compose:

```shell
alias staging='docker compose --env-file .env.staging -f compose.staging.yaml'
staging run --rm api db:seed        # demo people and tenants, password in README.md; never on a server others can reach
staging run --rm api data:check
staging logs --follow api worker    # emails are in here too, until MAIL_MAILER is set
staging down                        # stops it and keeps the data; `down --volumes` deletes the data for good
```

**Backup:** put the public key's path in `.env.staging` as `BACKUP_PUBLIC_KEY`, then run `staging run --rm backup` every night from cron. Backups land in `storage/staging/backups`.

**Restore:** run `scripts/restore.sh` as described below, copy the files into a new volume and give them to user 10001, as the end of `tests/staging.sh` does. Then set `DB_NAME` and `STORAGE_VOLUME` in `.env.staging` to the new names and run `scripts/staging.sh`. To go back, set the old names.

**Update:** run `scripts/staging.sh` again. Set `VERSION` in `.env.staging` to keep the previous images. Going back to an older version works only as long as it can use the newer schema, because migrations never undo themselves.

**Production** can use the same images and file with `APP_ENV=production`, after the open decisions in HANDOFF.md. The demo data and the pretend payment provider then refuse to work.

## Requirements from Phase 01
The staging stack meets the first two and the ones from Phases 06 and 07.
- Nginx serves `frontend/dist` with a fallback to `index.html`, and passes only `/api/` and `/up` to the API, on one origin. `/reset-password/*` and `/two-factor-challenge` must reach the Vue app.
- The API's MySQL user must not have UPDATE or DELETE on `audit_events`. Migrations run as a different user.
- Create a pharmacy with `pharmacy-erp tenant:create`, never with the demo seeder. The administrator sets a password through the "Forgot password?" page, so a real mailer must be configured first. `pharmacy-erp platform:admin <email>` makes someone a platform administrator, who can then add pharmacies in the browser after turning on two-factor sign-in; `--revoke` takes it away.
- Losing `APP_KEY` makes every stored two-factor secret, prescription scan and export unreadable. Back it up with the other secrets.

## Requirements from Phases 06 and 07
- Back up private storage (`storage/app/private`, or the S3 bucket that replaces it) together with the database and `APP_KEY`. A scan needs all three. Never serve the folder over HTTP.
- The API and the worker must share that storage.
- Run `pharmacy-erp queue:work` and `pharmacy-erp schedule:work` next to the API. Without the worker, exports stay pending. Without the scheduler, old export files aren't deleted.

## Backup and restore
The reasons are in ADR-010.

**Prepare once.** On a computer that isn't the server, make a key pair with `gpg --quick-generate-key`. Export the public key with `gpg --armor --export`, and copy only that file to the server. Keep the private key and `APP_KEY` in two safe places. Give the backup its own MySQL user, with its password in the option file `~/.my.cnf` of the account that runs it:

```sql
GRANT SELECT, SHOW VIEW, TRIGGER ON pharmacy.* TO 'pharmacy_backup'@'localhost';
```

**Every night**, from cron or a systemd timer, in the application's folder:

```shell
BACKUP_DIR=/var/backups/pharmacy BACKUP_PUBLIC_KEY=/etc/pharmacy/backup.asc scripts/backup.sh
```

It prints the new backup's folder, and ends with an error if anything failed: **make sure that somebody hears about it.** Then copy the folder to another place; the script doesn't do that. `BACKUP_KEEP_DAYS` deletes older backups, and is off until the retention is decided. The script's first lines list the other settings. It needs `mysqldump` 8.4, or `MYSQL_RUN` to run the one in a container. With files in S3 rather than on disk, back up the bucket by its own means.

**Restore**, on a computer with the private key and a MySQL user who may create a database:

1. `scripts/restore.sh <backup folder> pharmacy_restored <new folder>/storage/app/private`
2. In `<new folder>`, with `DATABASE_URL` naming the restored database and the old `APP_KEY`: `pharmacy-erp data:check`, then `pharmacy-erp migrate:status`.
3. Compare "the last recorded action" with the time of the failure. Sales after it exist on paper only and must be entered again.
4. Only then point the API, the worker and the scheduler at the restored database and folder. Before that, make sure that the old system can't write any more.
5. Give the API's MySQL user its rights on the new database: `docker/mysql/accounts.sh` does it, and staging runs it on every start.

If it stops halfway, start again with another database name and folder. **Rehearse this with real volumes before going live, and then every few months**: `tests/backup.sh` only proves it on made-up data.

After a restore, hospital messages and online payments from the lost hours may be missing. Ask those systems to send them again; the same message twice does no harm.

**Health checks:** `/up` for "is the process alive", `/api/v1/ready` for "may it get requests". `pharmacy-erp data:check` also suits a nightly check of the live data.

## Assistant (optional)
Leave `AI_PROVIDER` empty to keep it off. To use it: settle the contract and what may be sent (ADR-009), set `AI_PROVIDER` and that provider's key, run `pharmacy-erp ai:evaluate --cases <folder>` with `tests/fixtures/assistant` and judge the result, then let each tenant's administrator turn it on. A proxy in front of the server must wait 120 seconds for `/api/v1/assistant/`.
