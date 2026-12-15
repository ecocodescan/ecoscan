#!/bin/sh
set -eu

# PostgreSQL 19 SSL/TLS 1.3 entrypoint requiring encrypted `hostssl` connections for all TCP clients.
CERT_SRC_DIR="/etc/postgresql/certs-src"
PG_CERT_DIR="/tmp/pg-certs"
HBA_FILE="/tmp/pg_hba.conf"

cat > "${HBA_FILE}" <<'EOF'
# Local UNIX domain socket allowed inside container solely for pg_isready healthchecks
local   all             all                                     trust
# Enforce TLS 1.3 + SCRAM-SHA-256 for every TCP/IP client (reject plaintext hostnossl)
hostssl all             all             0.0.0.0/0               scram-sha-256
hostssl all             all             ::/0                    scram-sha-256
EOF
chmod 644 "${HBA_FILE}"

if [ -f "${CERT_SRC_DIR}/db/server.crt" ] && [ -f "${CERT_SRC_DIR}/db/server.key" ] && [ -f "${CERT_SRC_DIR}/ca/ecoscan-root-ca.crt" ]; then
  SRC_CRT="${CERT_SRC_DIR}/db/server.crt"
  SRC_KEY="${CERT_SRC_DIR}/db/server.key"
  SRC_CA="${CERT_SRC_DIR}/ca/ecoscan-root-ca.crt"
elif [ -f "${CERT_SRC_DIR}/db.crt" ] && [ -f "${CERT_SRC_DIR}/db.key" ] && [ -f "${CERT_SRC_DIR}/ecoscan-root-ca.crt" ]; then
  SRC_CRT="${CERT_SRC_DIR}/db.crt"
  SRC_KEY="${CERT_SRC_DIR}/db.key"
  SRC_CA="${CERT_SRC_DIR}/ecoscan-root-ca.crt"
else
  echo "[ecoscan-db] ERROR: TLS certificates not found under ${CERT_SRC_DIR}; refusing to start unencrypted DB" >&2
  exit 1
fi

mkdir -p "${PG_CERT_DIR}"
cp "${SRC_CRT}" "${PG_CERT_DIR}/server.crt"
cp "${SRC_KEY}" "${PG_CERT_DIR}/server.key"
cp "${SRC_CA}" "${PG_CERT_DIR}/ecoscan-root-ca.crt"
chown -R postgres:postgres "${PG_CERT_DIR}" "${HBA_FILE}"
chmod 600 "${PG_CERT_DIR}/server.key"
chmod 644 "${PG_CERT_DIR}/server.crt" "${PG_CERT_DIR}/ecoscan-root-ca.crt"

echo "[ecoscan-db] Enforcing TLS 1.3 + hostssl scram-sha-256 on PostgreSQL 19 (blank state)"
exec /usr/local/bin/docker-entrypoint.sh postgres \
  -c ssl_groups=X25519MLKEM768 \
  -c ssl=on \
  -c ssl_cert_file="${PG_CERT_DIR}/server.crt" \
  -c ssl_key_file="${PG_CERT_DIR}/server.key" \
  -c ssl_ca_file="${PG_CERT_DIR}/ecoscan-root-ca.crt" \
  -c ssl_min_protocol_version=TLSv1.3 \
  -c password_encryption=scram-sha-256 \
  -c hba_file="${HBA_FILE}"
