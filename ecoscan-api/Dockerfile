# Individual / isolated multi-stage Alpine Dockerfile for EcoScan Enterprise API
# Serves Strict TLS 1.3 + Post-Quantum X25519MLKEM768 (:8443) + HTTP->HTTPS 301 (:8080)

FROM docker.io/library/rust:1-alpine AS builder

WORKDIR /app

RUN apk add --no-cache musl-dev cmake clang make perl

COPY Cargo.toml Cargo.lock ./
# Cache dependencies across source edits.
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --locked --release && cargo clean -p ecoscan-api --release
COPY src ./src

RUN cargo build --release --locked && \
    strip target/release/ecoscan-api

FROM docker.io/library/alpine:3.25 AS runtime

LABEL org.opencontainers.image.title="ecoscan-api" \
      org.opencontainers.image.description="EcoScan Rust API with native TLS or managed Render ingress" \
      org.opencontainers.image.source="local/ecoscan-api"

RUN apk add --no-cache ca-certificates curl tzdata && \
    addgroup -g 10001 ecoscan && \
    adduser -D -u 10001 -G ecoscan ecoscan && \
    mkdir -p /app /app/certs /etc/ecoscan-certs && \
    chown -R ecoscan:ecoscan /app /etc/ecoscan-certs

WORKDIR /app

COPY --from=builder --chown=ecoscan:ecoscan /app/target/release/ecoscan-api /usr/local/bin/ecoscan-api
COPY --chown=ecoscan:ecoscan openapi /app/openapi

ENV PORT="8443" \
    HTTP_REDIRECT_PORT="8080" \
    HTTPS_ENABLED="true" \
    TLS_STRICT_PQC="true" \
    TLS_AUTO_GENERATE="true" \
    TLS_CERT_PATH="/app/certs/server.crt" \
    TLS_KEY_PATH="/app/certs/server.key" \
    DB_SSL_MODE="verify-full" \
    RUN_MIGRATIONS="false" \
    SEED_DEMO_DATA="false" \
    AUTH_MODE="enforced" \
    LOG_FORMAT="gcp"

USER 10001

EXPOSE 8080 8443

HEALTHCHECK --interval=10s --timeout=3s --retries=10 --start-period=5s \
  CMD if [ "$RENDER_MANAGED_INGRESS" = true ]; then curl -fsS "http://127.0.0.1:$PORT/healthz"; else curl -fsS --cacert /etc/ecoscan-certs/ca/ecoscan-root-ca.crt "https://127.0.0.1:$PORT/readyz"; fi >/dev/null || exit 1

ENTRYPOINT ["/usr/local/bin/ecoscan-api"]
