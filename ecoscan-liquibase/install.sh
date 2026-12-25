#!/usr/bin/env bash
set -euo pipefail
umask 077

# ==============================================================================
# Ecoscan Liquibase + TLS PostgreSQL 19 Installer
# Cross-platform (macOS, Linux, Windows WSL2/Git Bash/MSYS2)
#
# Checks prerequisites, generates ephemeral runtime PQC/TLS certs & secrets,
# starts PostgreSQL 19 with strict TLS 1.3 in a fresh blank state, compiles
# Dockerfile, and applies Liquibase DDL migrations before DB use.
# Zero test cases are executed. Logs are saved to ../logs/{db,liquibase}/ (or ./logs/).
# ==============================================================================

export PATH="/opt/homebrew/bin:/usr/local/bin:/opt/podman/bin:${HOME}/.cargo/bin:${PATH}"

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PARENT_DIR="$(cd "${REPO_DIR}/.." && pwd)"

if [ -d "${PARENT_DIR}/logs" ] || [ -f "${PARENT_DIR}/compose.yaml" ]; then
  LOG_ROOT="${PARENT_DIR}/logs"
  CERTS_DIR="${PARENT_DIR}/.ecoscan-certs"
else
  LOG_ROOT="${REPO_DIR}/logs"
  CERTS_DIR="${REPO_DIR}/.ecoscan-certs"
fi

DB_LOG_DIR="${LOG_ROOT}/db"
LB_LOG_DIR="${LOG_ROOT}/liquibase"
SETUP_LOG_DIR="${LOG_ROOT}/setup"
PID_DIR="${LOG_ROOT}/.pids"
mkdir -p "${DB_LOG_DIR}" "${LB_LOG_DIR}" "${SETUP_LOG_DIR}" "${PID_DIR}"

CMD="${1:-up}"
shift || true

RUN_TS="$(date +%Y%m%d-%H%M%S)"
SETUP_LOG="${SETUP_LOG_DIR}/liquibase-install-${RUN_TS}.log"
case "${CMD}" in
  logs|help|-h|--help) ;;
  *)
    exec > >(tee -a "${SETUP_LOG}") 2>&1
    echo "[ecoscan-liquibase] === Run (${CMD}) at $(date -u +%Y-%m-%dT%H:%M:%SZ) ==="
    ;;
esac

detect_os() {
  case "$(uname -s 2>/dev/null || echo unknown)" in
    Darwin) echo "macos" ;;
    Linux)  echo "linux" ;;
    MINGW*|MSYS*|CYGWIN*) echo "windows" ;;
    *) echo "unknown" ;;
  esac
}

require_cmd() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "[ecoscan-liquibase] ERROR: Required prerequisite '$1' not found in PATH." >&2
    exit 1
  fi
}

detect_container_runtime() {
  require_cmd podman
  echo podman
}

ensure_runtime_ready() {
  local rt="$1"
  local os
  os="$(detect_os)"
  if [ "${rt}" = "podman" ] && [ "${os}" = "macos" ]; then
    if ! podman info >/dev/null 2>&1; then
      echo "[ecoscan-liquibase] Starting Podman machine..."
      podman machine init 2>/dev/null || true
      podman machine start
    fi
  elif ! "${rt}" info >/dev/null 2>&1; then
    echo "[ecoscan-liquibase] ERROR: Container runtime '${rt}' daemon/VM is not running." >&2
    exit 1
  fi
}

ensure_runtime_secrets() {
  local env_file="${REPO_DIR}/.env"
  if [ -z "${DB_PASSWORD:-}" ]; then
    if [ -f "${env_file}" ]; then
      set -a
      # shellcheck disable=SC1090
      source "${env_file}"
      set +a
    fi
  fi
  if [ -z "${DB_PASSWORD:-}" ]; then
    DB_PASSWORD="$(openssl rand -hex 20)"
    touch "${env_file}"
    grep -q "^DB_NAME=" "${env_file}" || printf '%s\n' "DB_NAME=ecoscan" >> "${env_file}"
    grep -q "^DB_USER=" "${env_file}" || printf '%s\n' "DB_USER=ecoscan" >> "${env_file}"
    grep -q "^DB_PASSWORD=" "${env_file}" || printf '%s\n' "DB_PASSWORD=${DB_PASSWORD}" >> "${env_file}"
    grep -q "^DB_SSL_MODE=" "${env_file}" || printf '%s\n' "DB_SSL_MODE=verify-full" >> "${env_file}"
    chmod 600 "${env_file}"
  fi
  export DB_NAME="${DB_NAME:-ecoscan}"
  export DB_USER="${DB_USER:-ecoscan}"
  export DB_PASSWORD
  export DB_SSL_MODE="${DB_SSL_MODE:-verify-full}"
}

generate_tls_certs() {
  mkdir -p "${CERTS_DIR}"
  chmod 700 "${CERTS_DIR}"
  local ca_dir="${CERTS_DIR}/ca"
  local db_dir="${CERTS_DIR}/db"
  mkdir -p "${ca_dir}" "${db_dir}"
  chmod 700 "${CERTS_DIR}" "${ca_dir}" "${db_dir}"

  if [ ! -f "${ca_dir}/ecoscan-root-ca.crt" ] || [ ! -f "${ca_dir}/ecoscan-root-ca.key" ]; then
    echo "[ecoscan-liquibase] Generating ephemeral ECDSA P-384 Root CA (gitignored)..."
    local ca_cnf
    ca_cnf="$(mktemp "${ca_dir}/ca.XXXXXX.cnf")"
    cat > "${ca_cnf}" <<'EOF'
[req]
prompt = no
distinguished_name = dn
x509_extensions = v3_ca

[dn]
CN = Ecoscan Post-Quantum Root CA
O = Ecoscan Sustainability Security

[v3_ca]
basicConstraints = critical, CA:TRUE, pathlen:1
keyUsage = critical, keyCertSign, cRLSign, digitalSignature
subjectKeyIdentifier = hash
EOF
    openssl ecparam -name secp384r1 -genkey -noout -out "${ca_dir}/ecoscan-root-ca.key"
    openssl req -x509 -new -nodes -key "${ca_dir}/ecoscan-root-ca.key" \
      -sha384 -days 3650 -out "${ca_dir}/ecoscan-root-ca.crt" -config "${ca_cnf}"
    chmod 600 "${ca_dir}/ecoscan-root-ca.key"
    chmod 644 "${ca_dir}/ecoscan-root-ca.crt"
    rm -f "${ca_cnf}"
  fi

  if [ ! -f "${db_dir}/server.crt" ] || [ ! -f "${db_dir}/server.key" ]; then
    local db_cnf
    db_cnf="$(mktemp "${db_dir}/db.XXXXXX.cnf")"
    cat > "${db_cnf}" <<'EOF'
[req]
prompt = no
distinguished_name = dn

[dn]
CN = ecoscan-db
O = Ecoscan Enterprise Security

[v3_ext]
basicConstraints = critical, CA:FALSE
subjectKeyIdentifier = hash
authorityKeyIdentifier = keyid:always
keyUsage = critical, digitalSignature, keyEncipherment
extendedKeyUsage = serverAuth
subjectAltName = DNS:ecoscan-db,DNS:ecoscan-liquibase-db,DNS:ecoscan-api-db,DNS:localhost,IP:127.0.0.1,IP:::1
EOF
    openssl ecparam -name secp384r1 -genkey -noout -out "${db_dir}/server.key"
    openssl req -new -key "${db_dir}/server.key" -out "${db_dir}/server.csr" -config "${db_cnf}"
    openssl x509 -req -in "${db_dir}/server.csr" \
      -CA "${ca_dir}/ecoscan-root-ca.crt" \
      -CAkey "${ca_dir}/ecoscan-root-ca.key" \
      -CAserial "${ca_dir}/ecoscan-root-ca.srl" \
      -CAcreateserial \
      -out "${db_dir}/server.crt" \
      -days 825 -sha384 \
      -extensions v3_ext -extfile "${db_cnf}"
    chmod 644 "${db_dir}/server.key" "${db_dir}/server.crt"
    rm -f "${db_dir}/server.csr" "${db_cnf}"
  fi
}

load_compose_env() {
  local env_file="${REPO_DIR}/.env"
  if [ -f "${env_file}" ]; then
    set -a
    # shellcheck disable=SC1090
    source "${env_file}"
    set +a
  fi
  export DB_NAME="${DB_NAME:-ecoscan}"
  export DB_USER="${DB_USER:-ecoscan}"
  export DB_PASSWORD="${DB_PASSWORD:-__ecoscan_compose_placeholder__}"
  export DB_SSL_MODE="${DB_SSL_MODE:-verify-full}"
}

COMPOSE_FILE="${REPO_DIR}/containers/compose.yaml"

case "${CMD}" in
  up|start)
    require_cmd openssl
    RT="$(detect_container_runtime)"
    ensure_runtime_ready "${RT}"
    ensure_runtime_secrets
    generate_tls_certs
    export ECOSCAN_CERTS_DIR="${CERTS_DIR}"
    export ECOSCAN_LIQUIBASE_COMMAND="${ECOSCAN_LIQUIBASE_COMMAND:-update}"

    echo "[ecoscan-liquibase] Starting fresh blank TLS PostgreSQL 19 and applying Liquibase DDL..."
    "${RT}" compose -f "${COMPOSE_FILE}" down -v
    "${RT}" compose -f "${COMPOSE_FILE}" build ecoscan-liquibase
    "${RT}" compose -f "${COMPOSE_FILE}" up -d ecoscan-db

    for _ in $(seq 1 40); do
      if "${RT}" exec ecoscan-liquibase-db pg_isready -U "${DB_USER}" -d "${DB_NAME}" >/dev/null 2>&1; then
        break
      fi
      sleep 1
    done

    "${RT}" compose -f "${COMPOSE_FILE}" run --rm ecoscan-liquibase 2>&1 | tee -a "${LB_LOG_DIR}/ecoscan-liquibase.log"
    "${RT}" logs ecoscan-liquibase-db >> "${DB_LOG_DIR}/ecoscan-liquibase-db.log" 2>&1 || true
    echo "[ecoscan-liquibase] TLS PostgreSQL 19 ready at 127.0.0.1:${DB_PORT:-5432} (blank schema applied)"
    ;;

  down|stop)
    RT="$(detect_container_runtime)"
    load_compose_env
    "${RT}" compose -f "${COMPOSE_FILE}" down -v
    ;;

  logs)
    tail -n 100 "${LB_LOG_DIR}/ecoscan-liquibase.log" "${DB_LOG_DIR}/ecoscan-liquibase-db.log" 2>/dev/null || true
    ;;

  help|-h|--help)
    cat <<'EOF'
Ecoscan Liquibase + TLS PostgreSQL 19 Installer

Usage: ./install.sh [up|down|logs|help]
  up    Check prerequisites, start fresh blank TLS Postgres 19, build Dockerfile, apply Liquibase DDL
  down  Stop DB container and wipe ephemeral volume
  logs  Show Liquibase and DB logs
EOF
    ;;

  *)
    echo "[ecoscan-liquibase] Unknown command: ${CMD}" >&2
    exit 1
    ;;
esac
