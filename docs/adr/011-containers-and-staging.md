# ADR-011: Container images and staging
Status: accepted 2026-12-28, under the owner's instruction to continue without asking. Points under "To confirm" stay open.

## One Dockerfile, three images
- **app** holds the compiled program on Debian. The same image runs the API, the worker, the scheduler, the migrations and every console command, so they can't differ in version.
- **web** is Nginx with the built frontend. It ends HTTPS, serves the app and passes `/api/` and `/up` on. Everything stays on one origin (ADR-001).
- **backup** is the MySQL image with our scripts, so `mysqldump` always fits the server.

They contain no secret. `.dockerignore` lets in only what the build needs. The program runs as an ordinary user, on a read-only disk, without any Linux capabilities. It can write to its storage volume and `/tmp`.

## Staging is laid out like production
`compose.staging.yaml` starts MySQL, the API, a worker, a scheduler and Nginx. MySQL sits on a network without a way in or out. Migrations finish before the new API starts; if they fail, the old one keeps running.

`scripts/staging.sh` builds and starts it, and makes the secrets on the first run. They live in `.env.staging`, which git ignores.

## Four database accounts
| Account | May |
|---|---|
| root | create the others; used only while deploying |
| pharmacy_migrate | change the schema; used only by the migrations |
| pharmacy_app | read and write. On `audit_events`, `stock_movements`, `journal_entries` and `journal_lines` it may only add |
| pharmacy_backup | read |

So a hole in the application can't rewrite the audit trail, the stock ledger or the books. `docker/mysql/accounts.sh` gives these rights table by table after every migration. **A new append-only table must be added to its list.** MySQL also wants the UPDATE right for `SELECT … FOR UPDATE`, so the code can't lock rows of these tables. It doesn't need to: they never change.

## The client's address
Behind Nginx every request comes from Nginx. Without `TRUSTED_PROXIES` the whole pharmacy would share one sign-in limit, and the audit trail would hold one address. Nginx replaces whatever a client claims in `X-Forwarded-For`, and the API trusts nothing else. The API must never be reachable past the proxy.

## Considered
- **Kubernetes:** one pharmacy, or a few, fit on one server. The images would run there too.
- **A distroless image:** smaller, but without the shell that the health check uses.
- **Redis:** the database already holds sessions, cache and queue, and nothing measured asks for more.

## To confirm
- Where production runs, and whether MySQL is managed there or a container.
- The real host name and its certificate. Staging signs its own.
- A deploy interrupts the API for a few seconds. Is that acceptable during opening hours?
- Which mail server to use. Staging writes emails to the log.
