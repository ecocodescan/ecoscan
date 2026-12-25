# Individual / Standalone multi-stage Alpine Dockerfile for Ecoscan Frontend Dashboard
# Serves realistic mock telemetry ONLY via Nginx TLS 1.3 + Post-Quantum X25519MLKEM768 (no backend required).
# No certificates or private keys are baked into the image; runtime certs are mounted or generated on boot.

FROM docker.io/library/node:26-alpine AS builder

WORKDIR /app

COPY package.json package-lock.json .nvmrc ./
RUN npm ci

COPY . .

ARG VITE_APP_NAME="Ecoscan Telemetry"
ARG VITE_DATA_MODE="mock"
ARG VITE_ENFORCE_HTTPS="true"
ARG VITE_API_BASE_URL="/"
ARG VITE_API_TIMEOUT_MS="15000"
ARG VITE_DEFAULT_PAGE_SIZE="10"
ARG VITE_ENABLE_MOCK_FALLBACK="true"

ENV VITE_APP_NAME=${VITE_APP_NAME} \
    VITE_DATA_MODE=${VITE_DATA_MODE} \
    VITE_ENFORCE_HTTPS=${VITE_ENFORCE_HTTPS} \
    VITE_API_BASE_URL=${VITE_API_BASE_URL} \
    VITE_API_TIMEOUT_MS=${VITE_API_TIMEOUT_MS} \
    VITE_DEFAULT_PAGE_SIZE=${VITE_DEFAULT_PAGE_SIZE} \
    VITE_ENABLE_MOCK_FALLBACK=${VITE_ENABLE_MOCK_FALLBACK}

RUN npm run build

FROM docker.io/library/nginx:alpine AS runtime

LABEL org.opencontainers.image.title="ecoscan-dashboard" \
      org.opencontainers.image.description="Ecoscan Botanical Telemetry standalone Vue 3 frontend serving realistic mock data over Nginx TLS 1.3 + PQC" \
      org.opencontainers.image.source="local/ecoscan-dashboard"

RUN apk add --no-cache ca-certificates curl openssl && \
    rm -f /etc/nginx/conf.d/default.conf && \
    sed -i 's|/run/nginx.pid|/tmp/nginx.pid|g' /etc/nginx/nginx.conf && \
    sed -i '/^user /d' /etc/nginx/nginx.conf && \
    mkdir -p /var/cache/nginx /var/log/nginx /etc/nginx/certs /etc/ecoscan-shared-certs /usr/share/nginx/html && \
    chown -R nginx:nginx /var/cache/nginx /var/log/nginx /etc/nginx/conf.d /etc/nginx/certs /etc/ecoscan-shared-certs /usr/share/nginx/html && \
    chmod -R g+rwX /var/cache/nginx /var/log/nginx /etc/nginx/conf.d /etc/nginx/certs /etc/ecoscan-shared-certs /usr/share/nginx/html

COPY --chown=nginx:nginx containers/app/nginx.conf /etc/nginx/conf.d/default.conf
COPY --chown=nginx:nginx containers/app/40-ecoscan-env.sh /docker-entrypoint.d/40-ecoscan-env.sh
COPY --chown=nginx:nginx --from=builder /app/dist /usr/share/nginx/html

RUN chmod +x /docker-entrypoint.d/40-ecoscan-env.sh

ENV VITE_DATA_MODE="mock" \
    VITE_ENABLE_MOCK_FALLBACK="true" \
    VITE_ENFORCE_HTTPS="true"

USER 101

EXPOSE 8080 8443

HEALTHCHECK --interval=5s --timeout=3s --retries=12 --start-period=3s \
  CMD curl --fail --silent --cacert /etc/nginx/certs/ecoscan-root-ca.crt https://127.0.0.1:8443/healthz >/dev/null || exit 1

CMD ["nginx", "-g", "daemon off;"]
