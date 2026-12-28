# Three images from one file: `app` (API, worker, scheduler, migrations), `web` (Nginx with the frontend) and `backup`.

FROM node:24-bookworm-slim AS frontend
WORKDIR /app
COPY frontend/package.json frontend/package-lock.json frontend/.npmrc ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

FROM rust:1.100.1-slim-trixie AS build
WORKDIR /app
# Fewer jobs leave room for whatever else runs on the machine...
ARG CARGO_BUILD_JOBS=4
COPY Cargo.toml Cargo.lock build.rs ./
COPY src src
COPY database database
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/app/target \
    CARGO_BUILD_JOBS=$CARGO_BUILD_JOBS cargo build --release --locked && cp target/release/pharmacy-erp /pharmacy-erp

FROM debian:trixie-slim AS app
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
RUN useradd --uid 10001 --no-create-home --shell /usr/sbin/nologin pharmacy \
    && install -d -o pharmacy -g pharmacy /app/storage/app/private
COPY --from=build /pharmacy-erp /usr/local/bin/pharmacy-erp
WORKDIR /app
USER 10001
ENV APP_ENV=production APP_DEBUG=false LOG_CHANNEL=stderr SERVER_HOST=0.0.0.0 SERVER_PORT=8000
EXPOSE 8000
ENTRYPOINT ["pharmacy-erp"]
CMD ["serve"]

FROM nginxinc/nginx-unprivileged:stable-alpine AS web
COPY docker/nginx/default.conf.template /etc/nginx/templates/
COPY docker/nginx/headers.conf /etc/nginx/headers.conf
COPY --from=frontend /app/dist /usr/share/nginx/html

FROM mysql:8.4 AS backup
COPY docker/mysql/backup.cnf /etc/mysql/conf.d/
COPY scripts/ /scripts/
WORKDIR /
ENV HOME=/tmp BACKUP_DIR=/backups BACKUP_STORAGE=/storage BACKUP_PUBLIC_KEY=/backup.asc
ENTRYPOINT ["/scripts/backup.sh"]
