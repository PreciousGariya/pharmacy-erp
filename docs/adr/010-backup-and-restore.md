# ADR-010: Backup, restore and readiness
Status: accepted 2026-12-28, under the owner's instruction to continue without asking. Points under "To confirm" stay open.

## One backup holds the database and the private files
A prescription scan needs its database row, its file and `APP_KEY`. `scripts/backup.sh` takes the first two together. It dumps the database in one consistent snapshot while people keep working, then packs `storage/app/private`. In this order every scan in the dump already has its file.

`APP_KEY` is **not** in the backup. Keep it with the other secrets, in a place that survives the loss of the server. Without it, scans, exports and two-factor sign-in are lost even when the restore succeeds.

## Encrypted to a key the server doesn't have
Both parts are encrypted with GPG to a public key. The private key stays off the server, so someone who breaks into it can't read old backups. Nothing is written to disk unencrypted. A backup gets its final name only when it's complete.

## A restore never overwrites
`scripts/restore.sh` wants a new database and an empty folder, and refuses anything else. It reads the whole backup before it writes. Going live again means pointing the application at the restored data, so a mistake during a restore can't destroy what is left of the old data. It empties sessions and the cache: everybody signs in again. It also refreshes MySQL's table statistics: without them one query over the restored million rows ran for more than 8 minutes instead of 2 seconds.

## Proof, not hope
`pharmacy-erp data:check` changes nothing. It adds up the stock ledger, checks that every journal entry balances, opens every scan and compares its hash, and decrypts the two-factor secrets, which shows that `APP_KEY` is the right one. It says when the last action was recorded, which tells how old the data is. It is of use on a running system too.

`tests/backup.sh` rehearses all of it on made-up data and compares every table and file. CI runs it.

## Readiness
`GET /api/v1/ready` answers 204 when the database answers within 2 seconds, and 503 otherwise. `/up` only says that the process runs.

## Considered
- **Copying MySQL's data folder:** faster for a large database, but it needs the same MySQL version and access to the server's disk.
- **A backup per tenant:** the tables are shared. Bringing back one tenant means restoring everything beside the live system and moving that tenant's records by hand. There is no tool for that.
- **A backup button in the app:** the web server would need rights to read everything, and a way to give it all away.

## To confirm
- **How much may be lost (RPO).** A nightly backup can lose a day of sales. MySQL's binary log can bring that down to minutes, but it must be copied off the server all the time, and that isn't set up.
- **How long a restore may take (RTO).** A database with 1 million rows (316 MB, of which 100,000 sales) took 33 seconds on the development machine, and its backup 3 seconds. Finding people, keys and a server takes longer.
- **How long backups are kept.** Nothing is deleted unless `BACKUP_KEEP_DAYS` is set. The compliance owner must weigh record keeping against deleting patient data.
- Who holds the private key and `APP_KEY`, and who is called at night.
