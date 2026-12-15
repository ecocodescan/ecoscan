#!/usr/bin/env bash
set -euo pipefail
umask 077

# ==============================================================================
# EcoScan Enterprise API Standalone Installer (Isolated Blank DB + TLS + Liquibase)
# Cross-platform (macOS Apple Silicon/Intel, Linux, Windows WSL2/Git Bash/MSYS2)
#
# - Checks prerequisites (Podman, compose, openssl, curl)
# - Generates ephemeral runtime secrets & PQC/TLS Root CA certs (gitignored)
# - Always resets & starts an isolated PostgreSQL 19 DB in BLANK state with TLS 1.3
# - Applies Liquibase DDL migrations BEFORE starting ecoscan-api
# - Compiles & runs ecoscan-api/Dockerfile (Strict TLS 1.3 + X25519MLKEM768 + JWT)
# - Captures logs into ../logs/{db,liquibase,api}/ (or ./logs/)
# - Executes ZERO test cases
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
API_LOG_DIR="${LOG_ROOT}/api"
SETUP_LOG_DIR="${LOG_ROOT}/setup"
PID_DIR="${LOG_ROOT}/.pids"
mkdir -p "${DB_LOG_DIR}" "${LB_LOG_DIR}" "${API_LOG_DIR}" "${SETUP_LOG_DIR}" "${PID_DIR}"

CMD="${1:-up}"
shift || true

RUN_TS="$(date +%Y%m%d-%H%M%S)"
SETUP_LOG="${SETUP_LOG_DIR}/api-install-${RUN_TS}.log"
case "${CMD}" in
  logs|help|-h|--help) ;;
  *)
    exec > >(tee -a "${SETUP_LOG}") 2>&1
    echo "[ecoscan-api] === Run (${CMD}) at $(date -u +%Y-%m-%dT%H:%M:%SZ) ==="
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
    echo "[ecoscan-api] ERROR: Required prerequisite '$1' not found in PATH." >&2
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
      echo "[ecoscan-api] Starting Podman machine..."
      podman machine init 2>/dev/null || true
      podman machine start
    fi
  elif ! "${rt}" info >/dev/null 2>&1; then
    echo "[ecoscan-api] ERROR: Container runtime '${rt}' daemon/VM is not running." >&2
    exit 1
  fi
  if ! "${rt}" compose version >/dev/null 2>&1; then
    echo "[ecoscan-api] ERROR: '${rt} compose' plugin is required." >&2
    exit 1
  fi
}

ensure_ephemeral_env() {
  local env_file="${REPO_DIR}/.env"
  if [ -f "${env_file}" ]; then
    set -a
    # shellcheck disable=SC1090
    source "${env_file}"
    set +a
  fi

  POSTGRES_DB="${POSTGRES_DB:-ecoscan}"
  POSTGRES_USER="${POSTGRES_USER:-ecoscan}"
  POSTGRES_PASSWORD="${POSTGRES_PASSWORD:-$(openssl rand -hex 20)}"
  JWT_SECRET="${JWT_SECRET:-$(openssl rand -hex 32)}"
  ECOSCAN_INGEST_API_KEY="${ECOSCAN_INGEST_API_KEY:-$(openssl rand -hex 24)}"

  touch "${env_file}"
    grep -q "^POSTGRES_DB=" "${env_file}" || printf '%s\n' "POSTGRES_DB=${POSTGRES_DB}" >> "${env_file}"
    grep -q "^POSTGRES_USER=" "${env_file}" || printf '%s\n' "POSTGRES_USER=${POSTGRES_USER}" >> "${env_file}"
    grep -q "^POSTGRES_PASSWORD=" "${env_file}" || printf '%s\n' "POSTGRES_PASSWORD=${POSTGRES_PASSWORD}" >> "${env_file}"
    grep -q "^JWT_SECRET=" "${env_file}" || printf '%s\n' "JWT_SECRET=${JWT_SECRET}" >> "${env_file}"
    grep -q "^ECOSCAN_INGEST_API_KEY=" "${env_file}" || printf '%s\n' "ECOSCAN_INGEST_API_KEY=${ECOSCAN_INGEST_API_KEY}" >> "${env_file}"
  chmod 600 "${env_file}"

  export POSTGRES_DB POSTGRES_USER POSTGRES_PASSWORD JWT_SECRET ECOSCAN_INGEST_API_KEY
}

generate_leaf_cert() {
  local name="$1"
  local cn="$2"
  local san="$3"
  local target_dir="${CERTS_DIR}/${name}"
  mkdir -p "${CERTS_DIR}"
  chmod 700 "${CERTS_DIR}"
  local ca_dir="${CERTS_DIR}/ca"
  mkdir -p "${target_dir}"

  if [ -f "${target_dir}/server.crt" ] && [ -f "${target_dir}/server.key" ] &&
     openssl x509 -in "${target_dir}/server.crt" -noout -text | grep 'Authority Key Identifier' >/dev/null &&
     openssl verify -CAfile "${ca_dir}/ecoscan-root-ca.crt" "${target_dir}/server.crt" >/dev/null 2>&1; then
    return 0
  fi
  for leaf in server.crt server.key fullchain.pem; do
    if [ -f "${target_dir}/$leaf" ]; then chmod 600 "${target_dir}/$leaf"; fi
  done

  local tmp_cnf
  tmp_cnf="$(mktemp "${target_dir}/openssl.XXXXXX.cnf")"
  cat > "${tmp_cnf}" <<EOF
[req]
prompt = no
distinguished_name = dn

[dn]
CN = ${cn}
O = EcoScan Enterprise Security

[v3_ext]
basicConstraints = critical, CA:FALSE
subjectKeyIdentifier = hash
authorityKeyIdentifier = keyid:always
keyUsage = critical, digitalSignature, keyEncipherment
extendedKeyUsage = serverAuth
subjectAltName = ${san}
EOF

  openssl ecparam -name secp384r1 -genkey -noout -out "${target_dir}/server.key"
  openssl req -new -key "${target_dir}/server.key" -out "${target_dir}/server.csr" -config "${tmp_cnf}"
  openssl x509 -req -in "${target_dir}/server.csr" \
    -CA "${ca_dir}/ecoscan-root-ca.crt" \
    -CAkey "${ca_dir}/ecoscan-root-ca.key" \
    -CAserial "${ca_dir}/ecoscan-root-ca.srl" \
    -CAcreateserial \
    -out "${target_dir}/server.crt" \
    -days 825 -sha384 \
    -extensions v3_ext -extfile "${tmp_cnf}"

  cat "${target_dir}/server.crt" "${ca_dir}/ecoscan-root-ca.crt" > "${target_dir}/fullchain.pem"
  chmod 444 "${target_dir}/server.key" "${target_dir}/server.crt" "${target_dir}/fullchain.pem"
  rm -f "${target_dir}/server.csr" "${tmp_cnf}"
}

generate_tls_certs() {
  mkdir -p "${CERTS_DIR}"
  chmod 700 "${CERTS_DIR}"
  local ca_dir="${CERTS_DIR}/ca"
  mkdir -p "${ca_dir}"
  chmod 700 "${CERTS_DIR}" "${ca_dir}"

  if [ ! -f "${ca_dir}/ecoscan-root-ca.crt" ] || [ ! -f "${ca_dir}/ecoscan-root-ca.key" ]; then
    echo "[ecoscan-api] Generating ephemeral Root CA certificates under ${CERTS_DIR}..."
    local ca_cnf
    ca_cnf="$(mktemp "${ca_dir}/ca.XXXXXX.cnf")"
    cat > "${ca_cnf}" <<'EOF'
[req]
prompt = no
distinguished_name = dn
x509_extensions = v3_ca

[dn]
CN = EcoScan Post-Quantum Root CA
O = EcoScan Sustainability Security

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

  generate_leaf_cert "db" "ecoscan-db" "DNS:ecoscan-db,DNS:ecoscan-api-db,DNS:localhost,IP:127.0.0.1,IP:::1"
  generate_leaf_cert "api" "ecoscan-api" "DNS:ecoscan-api,DNS:localhost,IP:127.0.0.1,IP:::1"
}

stop_log_collector() {
  local pid_file="${PID_DIR}/$1.pid"
  if [ -f "${pid_file}" ]; then
    local old_pid
    old_pid="$(cat "${pid_file}" 2>/dev/null || true)"
    if [ -n "${old_pid}" ] && kill -0 "${old_pid}" 2>/dev/null; then
      kill "${old_pid}" 2>/dev/null || true
    fi
    rm -f "${pid_file}"
  fi
}

start_log_collector() {
  local rt="$1"
  local container="$2"
  local outfile="$3"
  local key="$4"
  stop_log_collector "${key}"
  nohup "${rt}" logs -f "${container}" </dev/null >>"${outfile}" 2>&1 &
  echo "$!" > "${PID_DIR}/${key}.pid"
}

load_compose_env() {
  local env_file="${REPO_DIR}/.env"
  if [ -f "${env_file}" ]; then
    set -a
    # shellcheck disable=SC1090
    source "${env_file}"
    set +a
  fi
  export POSTGRES_DB="${POSTGRES_DB:-ecoscan}"
  export POSTGRES_USER="${POSTGRES_USER:-ecoscan}"
  export POSTGRES_PASSWORD="${POSTGRES_PASSWORD:-__ecoscan_compose_placeholder__}"
  export JWT_SECRET="${JWT_SECRET:-__ecoscan_compose_placeholder__}"
  export ECOSCAN_INGEST_API_KEY="${ECOSCAN_INGEST_API_KEY:-}"
}

COMPOSE_FILE="${REPO_DIR}/containers/compose.yaml"

case "${CMD}" in
  up|start)
    require_cmd openssl
    RT="$(detect_container_runtime)"
    ensure_runtime_ready "${RT}"
    ensure_ephemeral_env
    generate_tls_certs
    export ECOSCAN_CERTS_DIR="${CERTS_DIR}"

    echo "[ecoscan-api] Resetting isolated PostgreSQL 19 to guarantee blank state..."
    stop_log_collector "api-db"
    stop_log_collector "api-standalone"
    "${RT}" compose -f "${COMPOSE_FILE}" down -v

    echo "[ecoscan-api] Building & starting TLS PostgreSQL 19 + Liquibase + ecoscan-api..."
    if [ -d "${PARENT_DIR}/ecoscan-liquibase" ]; then
      "${RT}" compose -f "${COMPOSE_FILE}" up --build -d
    else
      # Use a published or previously built migration image with no source checkout.
      "${RT}" compose -f "${COMPOSE_FILE}" build ecoscan-api
      "${RT}" compose -f "${COMPOSE_FILE}" up --no-build -d
    fi

    if "${RT}" ps -a --format '{{.Names}}' | grep -q '^ecoscan-api-liquibase$'; then
      "${RT}" logs --timestamps ecoscan-api-liquibase > "${LB_LOG_DIR}/ecoscan-liquibase.log" 2>&1 || true
    fi
    start_log_collector "${RT}" ecoscan-api-db "${DB_LOG_DIR}/ecoscan-api-db.log" "api-db"
    start_log_collector "${RT}" ecoscan-api "${API_LOG_DIR}/ecoscan-api.log" "api-standalone"

    local_port="${API_HTTPS_PORT:-8444}"
    echo "[ecoscan-api] Waiting for https://127.0.0.1:${local_port}/readyz (TLS 1.3 + PQC)..."
    for _ in $(seq 1 45); do
      if podman healthcheck run ecoscan-api >/dev/null 2>&1; then
        echo ""
        echo "[ecoscan-api] Backend is LIVE (blank isolated PostgreSQL 19 + TLS 1.3 PQC + JWT):"
        echo "  HTTPS API   : https://localhost:${local_port}"
        echo "  HTTP -> 301 : http://localhost:${API_HTTP_PORT:-8081}"
        echo "  PostgreSQL  : localhost:${POSTGRES_PORT:-5432} (TLS 1.3 hostssl, blank state)"
        echo "  Logs        : ${API_LOG_DIR}/ecoscan-api.log"
        exit 0
      fi
      sleep 1
    done
    echo "[ecoscan-api] ERROR: Backend failed readiness check. Check ${API_LOG_DIR}/ecoscan-api.log" >&2
    tail -n 30 "${API_LOG_DIR}/ecoscan-api.log" 2>/dev/null || true
    exit 1
    ;;

  down|stop)
    RT="$(detect_container_runtime)"
    load_compose_env
    stop_log_collector "api-db"
    stop_log_collector "api-standalone"
    "${RT}" compose -f "${COMPOSE_FILE}" down -v
    ;;

  logs)
    tail -n 100 "${API_LOG_DIR}/ecoscan-api.log" "${DB_LOG_DIR}/ecoscan-api-db.log" 2>/dev/null || true
    ;;

  help|-h|--help)
    cat <<'EOF'
EcoScan API Standalone Installer (Isolated Blank TLS DB + Liquibase + Rust HTTPS API)

Usage: ./install.sh [up|down|logs|help]
  up    Check prerequisites, start fresh blank TLS Postgres 19 + Liquibase, compile & run Dockerfile
  down  Stop containers and wipe isolated DB volume
  logs  Tail API and DB logs
EOF
    ;;

  *)
    echo "[ecoscan-api] Unknown command: ${CMD}" >&2
    exit 1
    ;;
esac
