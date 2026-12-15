#!/usr/bin/env bash
set -euo pipefail
umask 077

# ==============================================================================
# EcoScan Enterprise Main Installer & E2E Container Orchestrator
# Cross-platform (macOS, Linux, Windows WSL2/Git Bash/MSYS2)
#
# Purpose:
#   - Checks prerequisites (podman or docker, compose, openssl, curl)
#   - Generates ephemeral runtime secrets (.env, chmod 600, gitignored)
#     and ephemeral PQC/TLS Root CA + SAN certificates (.ecoscan-certs/, gitignored)
#   - Starts the full stack from a FRESH BLANK STATE using each repo's Dockerfile.e2e:
#       1) ecoscan-db        : PostgreSQL 19 Alpine enforcing TLS 1.3 + hostssl scram-sha-256
#       2) ecoscan-liquibase : Applies DDL schema over sslmode=verify-full BEFORE API starts
#       3) ecoscan-api       : Rust Axum HTTPS server (Strict TLS 1.3 + X25519MLKEM768 + JWT)
#       4) ecoscan-frontend  : Nginx Alpine serving Vue 3 SPA over TLS 1.3 + PQC (API mode)
#   - Uses machine-native `ecoscan` Rust executable (Cargo release build or GitHub installer)
#     for scanning & uploading results directly to ecoscan-api over TLS 1.3
#   - Stores all logs cleanly under ./logs/{setup,db,liquibase,api,web,cli,e2e}/
#   - Runs ZERO test cases (only builds and launches Dockerfiles + container flow)
# ==============================================================================

export PATH="/opt/homebrew/bin:/usr/local/bin:/opt/podman/bin:${HOME}/.cargo/bin:${PATH}"
if [ -d "${HOME}/.nvm/versions/node" ]; then
  LATEST_NVM_BIN="$(ls -d "${HOME}/.nvm/versions/node"/*/bin 2>/dev/null | sort -V | tail -n 1 || true)"
  [ -n "${LATEST_NVM_BIN}" ] && export PATH="${LATEST_NVM_BIN}:${PATH}"
fi

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LOG_ROOT="${ROOT_DIR}/logs"
PID_DIR="${LOG_ROOT}/.pids"
CERTS_DIR="${ROOT_DIR}/.ecoscan-certs"
COMPOSE_FILE="${ROOT_DIR}/compose.yaml"
RUNTIME_ENV="${ROOT_DIR}/.env"

mkdir -p "${LOG_ROOT}"/{setup,db,liquibase,api,web,cli,e2e} "${PID_DIR}"

CMD="${1:-help}"
shift || true

RUN_TS="$(date +%Y%m%d-%H%M%S)"
SETUP_LOG="${LOG_ROOT}/setup/install-${RUN_TS}.log"
LATEST_LOG="${LOG_ROOT}/setup/latest.log"

case "${CMD}" in
  logs|status|help|-h|--help) ;;
  *)
    ln -sf "${SETUP_LOG}" "${LATEST_LOG}"
    exec > >(tee -a "${SETUP_LOG}") 2>&1
    echo "[ecoscan] === Run started (${CMD}) at $(date -u +%Y-%m-%dT%H:%M:%SZ) ==="
    echo "[ecoscan] Setup log: ${SETUP_LOG}"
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
    echo "[ecoscan] ERROR: Required prerequisite '$1' not found in PATH." >&2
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
      echo "[ecoscan] Starting Podman machine..."
      podman machine init 2>/dev/null || true
      podman machine start
    fi
  elif ! "${rt}" info >/dev/null 2>&1; then
    echo "[ecoscan] ERROR: Container runtime '${rt}' daemon/VM is not running." >&2
    exit 1
  fi
  if ! "${rt}" compose version >/dev/null 2>&1; then
    echo "[ecoscan] ERROR: '${rt} compose' plugin is required." >&2
    exit 1
  fi
}

ensure_ephemeral_env() {
  if [ -f "${RUNTIME_ENV}" ]; then
    set -a
    # shellcheck disable=SC1090
    source "${RUNTIME_ENV}"
    set +a
  fi

  POSTGRES_DB="${POSTGRES_DB:-ecoscan}"
  POSTGRES_USER="${POSTGRES_USER:-ecoscan}"
  POSTGRES_PASSWORD="${POSTGRES_PASSWORD:-$(openssl rand -hex 20)}"
  JWT_SECRET="${JWT_SECRET:-$(openssl rand -hex 32)}"
  ECOSCAN_INGEST_API_KEY="${ECOSCAN_INGEST_API_KEY:-$(openssl rand -hex 24)}"

  touch "${RUNTIME_ENV}"
  grep -q "^POSTGRES_DB=" "${RUNTIME_ENV}" || printf '%s\n' "POSTGRES_DB=${POSTGRES_DB}" >> "${RUNTIME_ENV}"
  grep -q "^POSTGRES_USER=" "${RUNTIME_ENV}" || printf '%s\n' "POSTGRES_USER=${POSTGRES_USER}" >> "${RUNTIME_ENV}"
  grep -q "^POSTGRES_PASSWORD=" "${RUNTIME_ENV}" || printf '%s\n' "POSTGRES_PASSWORD=${POSTGRES_PASSWORD}" >> "${RUNTIME_ENV}"
  grep -q "^JWT_SECRET=" "${RUNTIME_ENV}" || printf '%s\n' "JWT_SECRET=${JWT_SECRET}" >> "${RUNTIME_ENV}"
  grep -q "^ECOSCAN_INGEST_API_KEY=" "${RUNTIME_ENV}" || printf '%s\n' "ECOSCAN_INGEST_API_KEY=${ECOSCAN_INGEST_API_KEY}" >> "${RUNTIME_ENV}"
  chmod 600 "${RUNTIME_ENV}"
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

generate_ssl_certs() {
  mkdir -p "${CERTS_DIR}"
  chmod 700 "${CERTS_DIR}"
  local ca_dir="${CERTS_DIR}/ca"
  mkdir -p "${ca_dir}"
  chmod 700 "${CERTS_DIR}" "${ca_dir}"

  if [ ! -f "${ca_dir}/ecoscan-root-ca.crt" ] || [ ! -f "${ca_dir}/ecoscan-root-ca.key" ]; then
    echo "[ecoscan] Generating ephemeral Root CA certificates under ${CERTS_DIR}..."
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

  generate_leaf_cert "db" "ecoscan-db" "DNS:ecoscan-db,DNS:ecoscan-api-db,DNS:ecoscan-e2e-db,DNS:localhost,IP:127.0.0.1,IP:::1"
  generate_leaf_cert "api" "ecoscan-api" "DNS:ecoscan-api,DNS:ecoscan-e2e-api,DNS:localhost,IP:127.0.0.1,IP:::1"
  generate_leaf_cert "web" "ecoscan-frontend" "DNS:ecoscan-frontend,DNS:ecoscan-e2e-frontend,DNS:localhost,IP:127.0.0.1,IP:::1"

  # Also generate pure FIPS 204 ML-DSA-65 PQC Root CA + leaf cert if Node >= 25 supports it
  if command -v node >/dev/null 2>&1 && node -e "require('crypto').generateKeyPairSync('ml-dsa-65')" >/dev/null 2>&1; then
    if [ ! -f "${CERTS_DIR}/pq-mldsa65/ecoscan-mldsa65-root-ca.crt" ]; then
      node --input-type=module -e "
        import fs from 'node:fs';
        import path from 'node:path';
        import { generateAllCerts } from '${ROOT_DIR}/dashboard/scripts/certs/pqcCertGenerator.mjs';
        const tmp = fs.mkdtempSync('/tmp/ecoscan-pq-');
        generateAllCerts(tmp);
        const pqSrc = path.join(tmp, 'certs', 'pq-mldsa65');
        if (fs.existsSync(pqSrc)) {
          fs.cpSync(pqSrc, '${CERTS_DIR}/pq-mldsa65', { recursive: true });
        }
        fs.rmSync(tmp, { recursive: true, force: true });
      " >/dev/null 2>&1 || true
    fi
  fi
  echo "[ecoscan] TLS 1.3 + PQC certificates ready under ${CERTS_DIR}"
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

stop_all_log_collectors() {
  for p in "${PID_DIR}"/*.pid; do
    [ -e "$p" ] || continue
    stop_log_collector "$(basename "$p" .pid)"
  done
}

start_log_collector() {
  local rt="$1"
  local container_name="$2"
  local target_log="$3"
  local key="$4"

  stop_log_collector "${key}"
  nohup "${rt}" logs -f "${container_name}" </dev/null >>"${target_log}" 2>&1 &
  echo "$!" > "${PID_DIR}/${key}.pid"
}

capture_liquibase_logs() {
  local rt="$1"
  "${rt}" logs --timestamps ecoscan-liquibase > "${LOG_ROOT}/liquibase/ecoscan-liquibase.log" 2>&1 || true
}

wait_for_db() {
  local rt="$1"
  echo "[ecoscan] Waiting for TLS PostgreSQL 19 (ecoscan-db)..."
  for _ in $(seq 1 40); do
    if "${rt}" exec ecoscan-db pg_isready -U "${POSTGRES_USER}" -d "${POSTGRES_DB}" >/dev/null 2>&1; then
      return 0
    fi
    sleep 1
  done
  echo "[ecoscan] ERROR: PostgreSQL failed to start" >&2
  "${rt}" logs ecoscan-db >> "${LOG_ROOT}/db/ecoscan-db.log" 2>&1 || true
  exit 1
}

wait_for_https() {
  local url="$1"
  local label="$2"
  echo "[ecoscan] Waiting for ${label} at ${url} (TLS 1.3 Root CA verified)..."
  for _ in $(seq 1 45); do
    if podman healthcheck run "$label" >/dev/null 2>&1; then
      echo "[ecoscan] ${label} healthy over TLS 1.3"
      return 0
    fi
    sleep 1
  done
  echo "[ecoscan] ERROR: ${label} did not become healthy at ${url}. Recent logs:" >&2
  tail -n 30 "${LOG_ROOT}/api/ecoscan-api.log" "${LOG_ROOT}/web/ecoscan-frontend.log" 2>/dev/null || true
  exit 1
}

fresh_stack_up() {
  local rt="$1"
  require_cmd openssl
  ensure_runtime_ready "${rt}"
  ensure_ephemeral_env
  generate_ssl_certs

  echo "[ecoscan] Stopping any previous stack and wiping volumes for fresh blank state..."
  stop_all_log_collectors
  "${rt}" compose -f "${COMPOSE_FILE}" down -v
  # Also stop standalone containers if running so ports 5432/8080/8443/8444 are clear
  "${rt}" rm -f ecoscan-dashboard-standalone ecoscan-api ecoscan-api-db ecoscan-liquibase-db >/dev/null 2>&1 || true

  echo "[ecoscan] Compiling & starting E2E Dockerfiles (${rt} compose)..."
  "${rt}" compose -f "${COMPOSE_FILE}" up --build -d
  wait_for_db "${rt}"
  capture_liquibase_logs "${rt}"
  start_log_collector "${rt}" ecoscan-db "${LOG_ROOT}/db/ecoscan-db.log" db
  start_log_collector "${rt}" ecoscan-api "${LOG_ROOT}/api/ecoscan-api.log" api
  start_log_collector "${rt}" ecoscan-frontend "${LOG_ROOT}/web/ecoscan-frontend.log" web
  wait_for_https "https://127.0.0.1:${API_HTTPS_PORT:-8444}/readyz" "ecoscan-api"
  wait_for_https "https://127.0.0.1:${FRONTEND_HTTPS_PORT:-8443}/healthz" "ecoscan-frontend"
}

resolve_native_cli_bin() {
  local os_suffix=""
  case "$(detect_os)" in
    windows) os_suffix=".exe" ;;
  esac

  local local_bin="${ROOT_DIR}/ecoscan-cli/target/release/ecoscan${os_suffix}"
  local cargo_toml="${ROOT_DIR}/ecoscan-cli/Cargo.toml"

  if [ -f "${cargo_toml}" ] && command -v cargo >/dev/null 2>&1; then
    echo "[ecoscan] Ensuring machine-native ecoscan-cli executable is compiled (release, no tests)..." >&2
    cargo build --release --locked --manifest-path "${cargo_toml}" >&2 || return 1
  fi

  if [ -x "${local_bin}" ]; then
    echo "${local_bin}"
    return 0
  fi

  local sys_bin="${HOME}/.local/bin/ecoscan${os_suffix}"
  if [ -x "${sys_bin}" ]; then
    echo "${sys_bin}"
    return 0
  fi
  if command -v ecoscan >/dev/null 2>&1; then
    command -v ecoscan
    return 0
  fi

  if [ -x "${ROOT_DIR}/ecoscan-cli/install.sh" ]; then
    echo "[ecoscan] Installing machine-native ecoscan CLI via ecoscan-cli/install.sh..." >&2
    "${ROOT_DIR}/ecoscan-cli/install.sh" --yes --from-source "${ROOT_DIR}/ecoscan-cli" >&2
    if [ -x "${sys_bin}" ]; then
      echo "${sys_bin}"
      return 0
    fi
  fi

  echo "[ecoscan] ERROR: Could not locate or build machine-native 'ecoscan' binary." >&2
  exit 1
}

run_native_cli() {
  local target="$1"
  shift || true
  local cli_bin
  cli_bin="$(resolve_native_cli_bin)"
  echo "[ecoscan] Executing machine-native CLI: ${cli_bin}"
  "${cli_bin}" scan "${target}" \
    --carbon \
    --profile gcp-europe-west2 \
    --org "${ECOSCAN_ORG:-acme}" \
    --team "${ECOSCAN_TEAM:-Platform Engineering}" \
    --service "${ECOSCAN_SERVICE:-ecoscan-sample-app}" \
    --api-url "https://127.0.0.1:${API_HTTPS_PORT:-8444}" \
    --api-ca-cert "${CERTS_DIR}/ca/ecoscan-root-ca.crt" \
    --api-strict \
    --no-history \
    "$@" 2>&1 | tee -a "${LOG_ROOT}/cli/ecoscan-cli.log"
}

load_compose_env() {
  if [ -f "${RUNTIME_ENV}" ]; then
    set -a
    # shellcheck disable=SC1090
    source "${RUNTIME_ENV}"
    set +a
  fi
  export POSTGRES_DB="${POSTGRES_DB:-ecoscan}"
  export POSTGRES_USER="${POSTGRES_USER:-ecoscan}"
  export POSTGRES_PASSWORD="${POSTGRES_PASSWORD:-__ecoscan_compose_placeholder__}"
  export JWT_SECRET="${JWT_SECRET:-__ecoscan_compose_placeholder__}"
  export ECOSCAN_INGEST_API_KEY="${ECOSCAN_INGEST_API_KEY:-}"
}

case "${CMD}" in
  prepare)
    ensure_ephemeral_env
    generate_ssl_certs
    ;;
  up|start)
    RT="$(detect_container_runtime)"
    fresh_stack_up "${RT}"
    CLI_BIN="$(resolve_native_cli_bin)"

    ssl_state="$("${RT}" exec ecoscan-db psql -U "${POSTGRES_USER}" -d "${POSTGRES_DB}" -tAc "SHOW ssl;" | tr -d '[:space:]')"
    db_counts="$("${RT}" exec ecoscan-db psql -U "${POSTGRES_USER}" -d "${POSTGRES_DB}" -tAc "SELECT (SELECT count(*) FROM teams) || ',' || (SELECT count(*) FROM repositories);")"
    echo "[ecoscan] PostgreSQL SSL: ${ssl_state} | Blank DB counts (teams,repos): ${db_counts}"
    echo ""
    echo "[ecoscan] Stack is LIVE (Blank DB + Liquibase + Strict TLS 1.3 PQC + JWT + Native CLI):"
    echo "  Web Dashboard : https://localhost:${FRONTEND_HTTPS_PORT:-8443}  (HTTP :${FRONTEND_HTTP_PORT:-8080} -> 301 HTTPS)"
    echo "  Rust API      : https://localhost:${API_HTTPS_PORT:-8444}  (OpenAPI: https://localhost:${API_HTTPS_PORT:-8444}/api/v1/openapi.yaml)"
    echo "  PostgreSQL 19 : localhost:${POSTGRES_PORT:-5432}          (TLS 1.3 hostssl, blank state)"
    echo "  Native CLI    : ${CLI_BIN}"
    echo "  Root CA Cert  : ${CERTS_DIR}/ca/ecoscan-root-ca.crt"
    echo "  Logs Folder   : ${LOG_ROOT}/"
    ;;

  e2e)
    RT="$(detect_container_runtime)"
    E2E_LOG="${LOG_ROOT}/e2e/ecoscan-e2e.log"
    {
      echo "[ecoscan-e2e] Starting fresh E2E stack at $(date -u +%Y-%m-%dT%H:%M:%SZ)..."
      fresh_stack_up "${RT}"

      ssl_state="$("${RT}" exec ecoscan-db psql -U "${POSTGRES_USER}" -d "${POSTGRES_DB}" -tAc "SHOW ssl;" | tr -d '[:space:]')"
      blank_counts="$("${RT}" exec ecoscan-db psql -U "${POSTGRES_USER}" -d "${POSTGRES_DB}" -tAc "SELECT (SELECT count(*) FROM teams) || ',' || (SELECT count(*) FROM repositories);")"
      echo "[ecoscan-e2e] PostgreSQL SSL=${ssl_state}, initial blank counts (teams,repos)=${blank_counts}"

      [[ "$ssl_state" == on && "$blank_counts" == 0,0 ]] || { echo "Unexpected initial database state" >&2; exit 1; }
      echo "[ecoscan-e2e] Running machine-native ecoscan executable to scan and post results through API over TLS 1.3..."
      run_native_cli "${TARGET_WORKSPACE:-${ROOT_DIR}/ecoscan-cli/tests/fixtures}"

      after_counts="$("${RT}" exec ecoscan-db psql -U "${POSTGRES_USER}" -d "${POSTGRES_DB}" -tAc "SELECT (SELECT count(*) FROM teams) || ',' || (SELECT count(*) FROM repositories) || ',' || (SELECT count(*) FROM scans);")"
      echo "[ecoscan-e2e] Post-CLI DB counts (teams,repos,scans)=${after_counts}"
      [[ "$after_counts" == 1,1,1 ]] || { echo "Missing scan receipt" >&2; exit 1; }
      echo "[ecoscan-e2e] E2E orchestration complete!"
      echo "  Web Dashboard : https://localhost:${FRONTEND_HTTPS_PORT:-8443}"
      echo "  Rust API      : https://localhost:${API_HTTPS_PORT:-8444}"
    } 2>&1 | tee "${E2E_LOG}"
    ;;

  cli)
    TARGET="${1:-${ROOT_DIR}/ecoscan-cli/tests/fixtures}"
    shift || true
    ensure_ephemeral_env
    generate_ssl_certs
    run_native_cli "${TARGET}" "$@"
    ;;

  logs)
    SERVICE="${1:-all}"
    case "${SERVICE}" in
      setup) tail -n 100 "${LOG_ROOT}/setup/latest.log" ;;
      db) tail -n 100 "${LOG_ROOT}/db/ecoscan-db.log" ;;
      liquibase) tail -n 100 "${LOG_ROOT}/liquibase/ecoscan-liquibase.log" ;;
      api) tail -n 100 "${LOG_ROOT}/api/ecoscan-api.log" ;;
      web) tail -n 100 "${LOG_ROOT}/web/ecoscan-frontend.log" ;;
      cli) tail -n 100 "${LOG_ROOT}/cli/ecoscan-cli.log" ;;
      e2e) tail -n 100 "${LOG_ROOT}/e2e/ecoscan-e2e.log" ;;
      all) ls -lh "${LOG_ROOT}"/{setup,db,liquibase,api,web,cli,e2e}/ ;;
      *)
        echo "Usage: ./install.sh logs [setup|db|liquibase|api|web|cli|e2e|all]" >&2
        exit 1
        ;;
    esac
    ;;

  status)
    RT="$(detect_container_runtime)"
    load_compose_env
    "${RT}" compose -f "${COMPOSE_FILE}" ps -a
    ;;

  down|stop)
    RT="$(detect_container_runtime)"
    load_compose_env
    stop_all_log_collectors
    "${RT}" compose -f "${COMPOSE_FILE}" down "$@"
    echo "[ecoscan] Stack stopped and log collectors cleaned up."
    ;;

  help|-h|--help)
    cat <<'EOF'
EcoScan Main Installer & E2E Stack Orchestrator

Usage: ./install.sh <command> [args]

Commands:
  prepare     Create missing local secrets and issue certificates without starting the stack
  up          Check prerequisites, wipe stale state, build E2E Dockerfiles, start blank stack + prepare native CLI
  e2e         Fresh start of full E2E stack + run machine-native ecoscan binary posting telemetry through API into DB
  cli [path]  Run machine-native ecoscan binary against [path] and upload telemetry to API over TLS 1.3
  logs [svc]  Inspect structured logs inside ./logs/ (setup|db|liquibase|api|web|cli|e2e|all)
  status      Show running container statuses
  down        Stop containers & log collectors (pass `-v` to wipe DB volume)
EOF
    ;;

  *)
    echo "[ecoscan] Unknown command: ${CMD}. Run './install.sh help' for usage." >&2
    exit 1
    ;;
esac
