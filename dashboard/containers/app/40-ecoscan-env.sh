#!/bin/sh
set -eu

# Injects container environment variables into /tmp/env-config.js,
# loads or generates ephemeral TLS 1.3 + PQC certificates, and configures X25519MLKEM768.

TARGET_FILE="/tmp/env-config.js"

escape_js_string() {
  printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g; s/\r//g' | tr '\n' ' '
}

APP_NAME=$(escape_js_string "${VITE_APP_NAME:-EcoScan Telemetry}")
PROFILE=$(escape_js_string "${VITE_MOCK_PROFILE:-standard}")
DATA_MODE=$(escape_js_string "${VITE_DATA_MODE:-mock}")
API_BASE_URL=$(escape_js_string "${VITE_API_BASE_URL:-https://localhost:8444}")
API_TIMEOUT_MS=$(escape_js_string "${VITE_API_TIMEOUT_MS:-15000}")
DEFAULT_PAGE_SIZE=$(escape_js_string "${VITE_DEFAULT_PAGE_SIZE:-10}")
ENABLE_MOCK_FALLBACK=$(escape_js_string "${VITE_ENABLE_MOCK_FALLBACK:-true}")
ENFORCE_HTTPS=$(escape_js_string "${VITE_ENFORCE_HTTPS:-true}")

cat > "${TARGET_FILE}" <<EOF
window.__ECOSCAN_ENV__ = {
  VITE_APP_NAME: "${APP_NAME}",
  VITE_MOCK_PROFILE: "${PROFILE}",
  VITE_DATA_MODE: "${DATA_MODE}",
  VITE_API_BASE_URL: "${API_BASE_URL}",
  VITE_API_TIMEOUT_MS: "${API_TIMEOUT_MS}",
  VITE_DEFAULT_PAGE_SIZE: "${DEFAULT_PAGE_SIZE}",
  VITE_ENABLE_MOCK_FALLBACK: "${ENABLE_MOCK_FALLBACK}",
  VITE_ENFORCE_HTTPS: "${ENFORCE_HTTPS}"
};
EOF

# Load unified mounted SSL certs or generate ephemeral runtime certs (never baked into image)
if [ -f /etc/ecoscan-certs/web/server.crt ] && [ -f /etc/ecoscan-certs/web/server.key ]; then
  cp /etc/ecoscan-certs/web/server.crt /etc/nginx/certs/server.crt
  cp /etc/ecoscan-certs/web/server.key /etc/nginx/certs/server.key
  chmod 640 /etc/nginx/certs/server.key
fi
if [ -f /etc/ecoscan-certs/ca/ecoscan-root-ca.crt ]; then
  cp /etc/ecoscan-certs/ca/ecoscan-root-ca.crt /etc/nginx/certs/ecoscan-root-ca.crt
fi

if [ ! -f /etc/nginx/certs/server.crt ] || [ ! -f /etc/nginx/certs/server.key ]; then
  echo "[ecoscan-frontend] Generating ephemeral Root CA & TLS 1.3 leaf cert for standalone container..."
  TMP_CA_CNF="$(mktemp /tmp/ecoscan-ca.XXXXXX)"
  TMP_LEAF_CNF="$(mktemp /tmp/ecoscan-leaf.XXXXXX)"
  cat > "${TMP_CA_CNF}" <<'EOF'
[req]
prompt = no
distinguished_name = dn
x509_extensions = v3_ca
[dn]
CN = EcoScan Post-Quantum Root CA
O = EcoScan Botanical Telemetry
[v3_ca]
basicConstraints = critical, CA:TRUE, pathlen:1
keyUsage = critical, keyCertSign, cRLSign, digitalSignature
subjectKeyIdentifier = hash
EOF
  cat > "${TMP_LEAF_CNF}" <<'EOF'
[req]
prompt = no
distinguished_name = dn
[dn]
CN = localhost
O = EcoScan Botanical Telemetry
[v3_ext]
basicConstraints = critical, CA:FALSE
subjectKeyIdentifier = hash
authorityKeyIdentifier = keyid:always
keyUsage = critical, digitalSignature, keyEncipherment
extendedKeyUsage = serverAuth
subjectAltName = DNS:localhost,DNS:ecoscan-frontend,DNS:ecoscan-e2e-frontend,IP:127.0.0.1,IP:::1
EOF
  openssl ecparam -name secp384r1 -genkey -noout -out /tmp/ca.key
  openssl req -x509 -new -nodes -key /tmp/ca.key -sha384 -days 3650 \
    -out /etc/nginx/certs/ecoscan-root-ca.crt -config "${TMP_CA_CNF}"
  openssl ecparam -name secp384r1 -genkey -noout -out /etc/nginx/certs/server.key
  openssl req -new -key /etc/nginx/certs/server.key -out /tmp/server.csr -config "${TMP_LEAF_CNF}"
  openssl x509 -req -in /tmp/server.csr -CA /etc/nginx/certs/ecoscan-root-ca.crt \
    -CAkey /tmp/ca.key -CAcreateserial -out /tmp/leaf.crt -days 365 -sha384 \
    -extensions v3_ext -extfile "${TMP_LEAF_CNF}"
  cat /tmp/leaf.crt /etc/nginx/certs/ecoscan-root-ca.crt > /etc/nginx/certs/server.crt
  chmod 640 /etc/nginx/certs/server.key
  chmod 644 /etc/nginx/certs/server.crt /etc/nginx/certs/ecoscan-root-ca.crt
  rm -f /tmp/ca.key /tmp/server.csr /tmp/leaf.crt /etc/nginx/certs/ecoscan-root-ca.srl "${TMP_CA_CNF}" "${TMP_LEAF_CNF}"
fi

SSL_PQC_CONF="/tmp/ssl-pqc.conf"
echo "ssl_conf_command Groups X25519MLKEM768;" > "$SSL_PQC_CONF"
# In Podman the API address changes when a container is replaced. Kubernetes uses a stable Service IP.
if [ -n "${KUBERNETES_SERVICE_HOST:-}" ]; then
  service_ip=$(getent hosts ecoscan-api | awk 'NR==1{print $1}')
  case "$service_ip" in *:*) service_ip="[$service_ip]" ;; esac
  [ -n "$service_ip" ] || exit 1
  echo "set \$ecoscan_upstream $service_ip:8443;" > /tmp/ecoscan-upstream.conf
else
  nameserver=$(awk '$1=="nameserver" {print $2; exit}' /etc/resolv.conf)
  case "$nameserver" in *:*) nameserver="[$nameserver]" ;; esac
  echo "resolver $nameserver valid=5s;" > /tmp/ecoscan-upstream.conf
  echo 'set $ecoscan_upstream ecoscan-api:8443;' >> /tmp/ecoscan-upstream.conf
fi

API_PROXY_CONF="/tmp/api-proxy.conf"
if [ -n "${ECOSCAN_API_PROXY_TARGET:-}" ]; then
  PROXY_VERIFY_BLOCK=""
  case "${ECOSCAN_API_PROXY_TARGET}" in
    https://*)
      if [ ! -s /etc/nginx/certs/ecoscan-root-ca.crt ]; then
        echo "Missing API trust root" >&2
        exit 1
      fi
        PROXY_VERIFY_BLOCK="  proxy_ssl_trusted_certificate /etc/nginx/certs/ecoscan-root-ca.crt;
  proxy_ssl_verify on;
  proxy_ssl_verify_depth 2;
  proxy_ssl_server_name on;
  proxy_ssl_conf_command Groups X25519MLKEM768;
  proxy_ssl_protocols TLSv1.3;"
      ;;
    *) echo "API proxy requires HTTPS" >&2; exit 1 ;;
  esac
  cat > "${API_PROXY_CONF}" <<EOF
location /api/ {
  proxy_pass ${ECOSCAN_API_PROXY_TARGET};
  proxy_http_version 1.1;
${PROXY_VERIFY_BLOCK}
  proxy_set_header Host \$host;
  proxy_set_header X-Real-IP \$remote_addr;
  proxy_set_header X-Forwarded-For \$proxy_add_x_forwarded_for;
  proxy_set_header X-Forwarded-Proto https;
}
location = /readyz {
  proxy_pass ${ECOSCAN_API_PROXY_TARGET}/readyz;
  proxy_http_version 1.1;
${PROXY_VERIFY_BLOCK}
}
EOF
else
  : > "${API_PROXY_CONF}"
fi

if [ -d /etc/ecoscan-shared-certs ] && [ -w /etc/ecoscan-shared-certs ]; then
  cp /etc/nginx/certs/ecoscan-root-ca.crt /etc/ecoscan-shared-certs/ecoscan-root-ca.crt
  cp /etc/nginx/certs/server.crt /etc/ecoscan-shared-certs/server.crt
  chmod 644 /etc/ecoscan-shared-certs/ecoscan-root-ca.crt /etc/ecoscan-shared-certs/server.crt
fi

# Generate dynamic deduplicated Nginx CORS allowlist map and reusable header snippets
CORS_DEFAULT="https://localhost:5173,https://localhost:4173,https://localhost:8443,https://127.0.0.1:5173,https://127.0.0.1:4173,https://127.0.0.1:8443,https://ecoscan-frontend:8443"
RAW_CORS_ORIGINS="${CORS_ALLOWED_ORIGINS:-${CORS_DEFAULT}}"
CLEAN_CORS_ORIGINS="$(printf '%s' "${RAW_CORS_ORIGINS}" | tr ',' '\n' | tr -d ' \t\r"'\'';' | grep -E '^https://([A-Za-z0-9.-]+|\[[0-9A-Fa-f:]+\])(:[0-9]{1,5})?$' | awk '!seen[$0]++' || true)"
if [ -z "${CLEAN_CORS_ORIGINS}" ]; then
  CLEAN_CORS_ORIGINS="$(printf '%s\n' 'https://localhost:5173' 'https://localhost:8443' 'https://127.0.0.1:8443')"
fi

{
  printf 'map $http_origin $ecoscan_cors_origin {\n'
  printf '  default "";\n'
  printf '%s\n' "${CLEAN_CORS_ORIGINS}" | while IFS= read -r origin; do
    [ -n "${origin}" ] && printf '  "%s" "%s";\n' "${origin}" "${origin}"
  done
  printf '}\n\n'
  printf 'map $http_origin $ecoscan_cors_creds {\n'
  printf '  default "";\n'
  printf '%s\n' "${CLEAN_CORS_ORIGINS}" | while IFS= read -r origin; do
    [ -n "${origin}" ] && printf '  "%s" "true";\n' "${origin}"
  done
  printf '}\n'
} > /tmp/00-ecoscan-cors.conf

cat > /tmp/ecoscan-security-headers.conf <<'EOF'
add_header Strict-Transport-Security "max-age=31536000; includeSubDomains; preload" always;
add_header X-Content-Type-Options "nosniff" always;
add_header X-Frame-Options "DENY" always;
add_header Referrer-Policy "strict-origin-when-cross-origin" always;
add_header Permissions-Policy "accelerometer=(), camera=(), geolocation=(), gyroscope=(), magnetometer=(), microphone=(), payment=(), usb=()" always;
add_header Content-Security-Policy "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; font-src 'self' https://fonts.gstatic.com data:; img-src 'self' data: https:; connect-src 'self' __API_ORIGIN__; object-src 'none'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'" always;
EOF

case "$API_BASE_URL" in
  /*) origin="" ;;
  https://*)
    origin=$(printf '%s' "$API_BASE_URL" | cut -d/ -f1-3)
    printf '%s' "$origin" | grep -Eq '^https://([A-Za-z0-9.-]+|\[[0-9A-Fa-f:]+\])(:[0-9]{1,5})?$' || exit 1 ;;
  *) echo "Use a relative path or HTTPS for the API" >&2; exit 1 ;;
esac
sed -i "s|__API_ORIGIN__|$origin|" /tmp/ecoscan-security-headers.conf

cat > /tmp/ecoscan-cors-headers.conf <<'EOF'
add_header Access-Control-Allow-Origin $ecoscan_cors_origin always;
add_header Access-Control-Allow-Credentials $ecoscan_cors_creds always;
add_header Access-Control-Expose-Headers "X-Request-Id, Content-Type" always;
add_header Vary "Origin" always;
EOF

cat > /tmp/ecoscan-cors-preflight.conf <<'EOF'
if ($request_method = OPTIONS) {
  add_header Access-Control-Allow-Origin $ecoscan_cors_origin always;
  add_header Access-Control-Allow-Credentials $ecoscan_cors_creds always;
  add_header Access-Control-Allow-Methods "GET, POST, PUT, DELETE, OPTIONS" always;
  add_header Access-Control-Allow-Headers "Accept, Authorization, Content-Type, Idempotency-Key, X-EcoScan-Api-Key, X-EcoScan-Org, X-Request-Id" always;
  add_header Access-Control-Max-Age 3600 always;
  add_header Vary "Origin" always;
  return 204;
}
EOF
