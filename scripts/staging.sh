#!/usr/bin/env bash
# Builds the images and starts or updates staging on this machine: docs/DEPLOYMENT.md, "Staging".
#
# The first run writes .env.staging with new random secrets, and a certificate that no browser trusts yet. Later runs
# keep both. Set APP_URL, LISTEN and the ports before the first run for anything but https://localhost:8443.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."

env=.env.staging
if [[ ! -e $env ]]; then
    state=$PWD/storage/staging
    {
        echo "APP_KEY=base64:$(openssl rand -base64 32)"
        for name in DB_ROOT_PASSWORD DB_MIGRATE_PASSWORD DB_APP_PASSWORD DB_BACKUP_PASSWORD GATEWAY_SANDBOX_SECRET; do
            echo "$name=$(openssl rand -hex 24)"
        done
        echo "APP_URL=${APP_URL:-https://localhost:8443}"
        echo "LISTEN=${LISTEN:-127.0.0.1}"
        echo "HTTPS_PORT=${HTTPS_PORT:-8443}"
        echo "HTTP_PORT=${HTTP_PORT:-8088}"
        echo "STATE_DIR=$state"
    } >$env.new
    mv $env.new $env
fi
value() { sed -n "s/^$1=//p" $env; }

state=$(value STATE_DIR)
mkdir -p "$state/tls" "$state/backups"
if [[ ! -e $state/tls/cert.pem ]]; then
    host=$(value APP_URL) host=${host#*://} host=${host%%:*}
    openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 365 -subj "/CN=$host" \
        -addext "subjectAltName=DNS:$host" -keyout "$state/tls/key.pem" -out "$state/tls/cert.pem" 2>/dev/null
fi
# Nginx runs as another user, and may read only this folder...
chmod 755 "$state/tls" && chmod 644 "$state/tls"/*.pem

# Compose prefers the shell's variables to the file's: after `. ./.env` staging would get development's secrets...
while IFS='=' read -r name _; do unset "$name"; done <$env

version=$(value VERSION)
for target in app web backup; do
    suffix=-$target
    docker build --target $target --tag "pharmacy-erp${suffix#-app}:${version:-staging}" .
done
docker compose --env-file $env -f compose.staging.yaml up --detach --wait --remove-orphans
echo "Staging runs at $(value APP_URL)"
