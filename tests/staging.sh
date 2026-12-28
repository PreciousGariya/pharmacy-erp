#!/usr/bin/env bash
# Checks a staging that scripts/staging.sh has started: what is open, what is closed, and that a backup of it restores.
# It changes nothing in staging but for one backup, and deletes what it restored.
set -euo pipefail
cd "$(dirname "$0")/.."

compose() { docker compose --env-file .env.staging -f compose.staging.yaml "$@"; }
value() { sed -n "s/^$1=//p" .env.staging; }
fail() { echo "FAILED: $*" >&2; exit 1; }
url=$(value APP_URL) state=$(value STATE_DIR)
get() { curl --silent --show-error --cacert "$state/tls/cert.pem" --max-time 10 "$@"; }
status() { get --output /dev/null --write-out '%{http_code}' "$@"; }
sql() { compose exec -T -e MYSQL_PWD="$1" mysql mysql -N -u "$2" -e "$3" </dev/null; }

# The site
[[ $(status "$url/api/v1/ready") == 204 ]] || fail "the API isn't ready"
[[ $(status "$url/api/v1/me") == 401 ]] || fail "the API answers a stranger"
[[ $(get "$url/reset-password/x") == *'<div id="app">'* ]] || fail "the app doesn't open on its own addresses"
[[ $(status "$url/assets/missing.js") == 404 ]] || fail "a missing file isn't a 404"
[[ $(status "$url/storage/private/local/x") == 200 && $(get "$url/storage/private/local/x") == *'<div id="app">'* ]] ||
    fail "stored files are served"
[[ $(get --output /dev/null --write-out '%{redirect_url}' "http://localhost:$(value HTTP_PORT)/x") == "$url/x" ]] ||
    fail "plain HTTP doesn't lead to HTTPS"
[[ $(status --header 'Host: evil.example' "$url/api/v1/version") == 400 ]] || fail "another host name is accepted"
headers=$(get --head "$url/")
for header in strict-transport-security content-security-policy x-content-type-options; do
    grep -qi "^$header:" <<<"$headers" || fail "no $header"
done
get --output /dev/null --cookie-jar - "$url/api/v1/csrf-cookie" | grep -q $'\tTRUE\t.*session' || fail "the session cookie isn't Secure"

# The containers
[[ -z $(compose port mysql 3306 2>/dev/null | grep -v ':0$') ]] || fail "MySQL is open to the outside"
[[ $(compose exec -T api id -u) == 10001 ]] || fail "the API runs as root"
! compose exec -T api touch /app/x 2>/dev/null || fail "the API can change its own files"
for service in worker scheduler; do
    [[ -n $(compose ps --status running --quiet $service) ]] || fail "the $service doesn't run"
done

# The accounts: each statement must be refused, and it would match no row anyway
database=$(value DB_NAME) database=${database:-pharmacy}
for change in "UPDATE audit_events SET action = '' WHERE id = 0" "DELETE FROM audit_events WHERE id = 0" \
    "DELETE FROM stock_movements WHERE id = 0" "UPDATE journal_lines SET debit = 0 WHERE id = 0" "DROP TABLE cache"; do
    refused=$(sql "$(value DB_APP_PASSWORD)" pharmacy_app "USE $database; $change" 2>&1) && fail "allowed: $change"
    [[ $refused == *denied* ]] || fail "$refused"
done

# A backup made in staging, restored next to it and checked by the same image
work=$(mktemp -d)
export GNUPGHOME=$work/gnupg
restored=pharmacy_restore_test
volume=pharmacy-staging_restore_test
MYSQL_PWD=$(value DB_ROOT_PASSWORD)
export MYSQL_PWD MYSQL_RUN="docker compose --env-file .env.staging -f compose.staging.yaml exec -T -e MYSQL_PWD mysql"
clean() {
    $MYSQL_RUN mysql -e "DROP DATABASE IF EXISTS $restored" </dev/null || true
    docker volume rm --force $volume >/dev/null || true
    gpgconf --kill gpg-agent || true
    rm -rf "$work"
}
trap clean EXIT
mkdir -m 700 "$GNUPGHOME"
gpg --batch --quiet --passphrase '' --quick-generate-key backup@pharmacy.example default default never 2>/dev/null
gpg --armor --export >"$work/public.asc"
backup=$(BACKUP_PUBLIC_KEY=$work/public.asc compose run --rm backup | tail -n 1)
backup=$state/backups/${backup##*/}
scripts/restore.sh "$backup" $restored "$work/files" >/dev/null
rm -rf "$backup" # its key ends with this test

image=$(value VERSION) image=pharmacy-erp:${image:-staging}
docker run --rm --user 0 --volume "$work/files:/from:ro" --volume "$volume:/to" --entrypoint sh "$image" \
    -c 'mkdir -p /to/app/private && cp -r /from/. /to/app/private && chown -R 10001:10001 /to'
DB_NAME=$restored STORAGE_VOLUME=$volume compose run --rm --no-deps \
    -e DATABASE_URL="mysql://root:$MYSQL_PWD@mysql:3306/$restored" api data:check || fail "the restored data has problems"
echo "PASSED"
