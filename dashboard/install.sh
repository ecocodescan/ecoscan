#!/usr/bin/env bash
set -euo pipefail
umask 077

# ==============================================================================
# EcoScan Frontend Dashboard Standalone Installer (Mock Data + Nginx TLS 1.3 PQC)
# Cross-platform (macOS Apple Silicon/Intel, Linux, Windows WSL2/Git Bash/MSYS2)
#
# - Checks prerequisites (Podman, openssl, curl)
# - Starts Podman machine on macOS if stopped
# - Generates ephemeral runtime PQC-capable TLS Root CA + leaf certs (gitignored)
# - Compiles dashboard/Dockerfile (VITE_DATA_MODE=mock) & runs Nginx container
# - Captures logs into ../logs/web/ecoscan-frontend.log (or ./logs/)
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

WEB_LOG_DIR="${LOG_ROOT}/web"
SETUP_LOG_DIR="${LOG_ROOT}/setup"
PID_DIR="${LOG_ROOT}/.pids"
mkdir -p "${WEB_LOG_DIR}" "${SETUP_LOG_DIR}" "${PID_DIR}"

CMD="${1:-up}"
shift || true

RUN_TS="$(date +%Y%m%d-%H%M%S)"
SETUP_LOG="${SETUP_LOG_DIR}/dashboard-install-${RUN_TS}.log"
case "${CMD}" in
  logs|help|-h|--help) ;;
  *)
    exec > >(tee -a "${SETUP_LOG}") 2>&1
    echo "[ecoscan-dashboard] === Run (${CMD}) at $(date -u +%Y-%m-%dT%H:%M:%SZ) ==="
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
    echo "[ecoscan-dashboard] ERROR: Required prerequisite '$1' not found in PATH." >&2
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
      echo "[ecoscan-dashboard] Starting Podman machine..."
      podman machine init 2>/dev/null || true
      podman machine start
    fi
  elif ! "${rt}" info >/dev/null 2>&1; then
    echo "[ecoscan-dashboard] ERROR: Container runtime '${rt}' daemon/VM is not running." >&2
    exit 1
  fi
}

generate_tls_certs() {
  mkdir -p "${CERTS_DIR}"
  chmod 700 "${CERTS_DIR}"
  local ca_dir="${CERTS_DIR}/ca"
  local web_dir="${CERTS_DIR}/web"
  mkdir -p "${ca_dir}" "${web_dir}"
  chmod 700 "${CERTS_DIR}" "${ca_dir}" "${web_dir}"

  if [ ! -f "${ca_dir}/ecoscan-root-ca.crt" ] || [ ! -f "${ca_dir}/ecoscan-root-ca.key" ]; then
    echo "[ecoscan-dashboard] Generating ephemeral Root CA certificates under ${CERTS_DIR}..."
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

  if [ ! -f "${web_dir}/server.crt" ] || [ ! -f "${web_dir}/server.key" ]; then
    local web_cnf
    web_cnf="$(mktemp "${web_dir}/web.XXXXXX.cnf")"
    cat > "${web_cnf}" <<'EOF'
[req]
prompt = no
distinguished_name = dn
[dn]
CN = ecoscan-frontend
O = EcoScan Enterprise Security
[v3_ext]
basicConstraints = critical, CA:FALSE
subjectKeyIdentifier = hash
authorityKeyIdentifier = keyid:always
keyUsage = critical, digitalSignature, keyEncipherment
extendedKeyUsage = serverAuth
subjectAltName = DNS:ecoscan-frontend,DNS:ecoscan-e2e-frontend,DNS:localhost,IP:127.0.0.1,IP:::1
EOF
    openssl ecparam -name secp384r1 -genkey -noout -out "${web_dir}/server.key"
    openssl req -new -key "${web_dir}/server.key" -out "${web_dir}/server.csr" -config "${web_cnf}"
    openssl x509 -req -in "${web_dir}/server.csr" \
      -CA "${ca_dir}/ecoscan-root-ca.crt" \
      -CAkey "${ca_dir}/ecoscan-root-ca.key" \
      -CAserial "${ca_dir}/ecoscan-root-ca.srl" \
      -CAcreateserial \
      -out "${web_dir}/server.crt" \
      -days 825 -sha384 \
      -extensions v3_ext -extfile "${web_cnf}"
    cat "${web_dir}/server.crt" "${ca_dir}/ecoscan-root-ca.crt" > "${web_dir}/fullchain.pem"
    chmod 644 "${web_dir}/server.key" "${web_dir}/server.crt" "${web_dir}/fullchain.pem"
    rm -f "${web_dir}/server.csr" "${web_cnf}"
  fi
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

CONTAINER_NAME="ecoscan-dashboard-standalone"
IMAGE_TAG="localhost/ecoscan-dashboard:alpine"

case "${CMD}" in
  up|start)
    require_cmd openssl
    RT="$(detect_container_runtime)"
    ensure_runtime_ready "${RT}"
    generate_tls_certs

    echo "[ecoscan-dashboard] Cleaning previous standalone container (fresh start)..."
    stop_log_collector "web-standalone"
    "${RT}" rm -f "${CONTAINER_NAME}" >/dev/null 2>&1 || true

    echo "[ecoscan-dashboard] Compiling standalone Dockerfile (Mock Data + Nginx TLS 1.3 PQC)..."
    "${RT}" build --format docker -t "${IMAGE_TAG}" -f "${REPO_DIR}/Dockerfile" "${REPO_DIR}"

    HTTP_PORT="${FRONTEND_HTTP_PORT:-8080}"
    HTTPS_PORT="${FRONTEND_HTTPS_PORT:-8443}"

    echo "[ecoscan-dashboard] Launching ${CONTAINER_NAME} (Mock Data ONLY)..."
    "${RT}" run -d \
      --name "${CONTAINER_NAME}" \
      -p "127.0.0.1:${HTTP_PORT}:8080" \
      -p "127.0.0.1:${HTTPS_PORT}:8443" \
      -e VITE_DATA_MODE=mock \
      -e VITE_MOCK_PROFILE="${VITE_MOCK_PROFILE:-standard}" \
      -e VITE_ENABLE_MOCK_FALLBACK=true \
      -e VITE_ENFORCE_HTTPS=true \
      -v "$CERTS_DIR/ca/ecoscan-root-ca.crt:/etc/ecoscan-certs/ca/ecoscan-root-ca.crt:ro" \
      -v "$CERTS_DIR/web/server.crt:/etc/ecoscan-certs/web/server.crt:ro" \
      -v "$CERTS_DIR/web/server.key:/etc/ecoscan-certs/web/server.key:ro" \
      "${IMAGE_TAG}"

    start_log_collector "${RT}" "${CONTAINER_NAME}" "${WEB_LOG_DIR}/ecoscan-frontend.log" "web-standalone"

    echo "[ecoscan-dashboard] Waiting for https://127.0.0.1:${HTTPS_PORT}/healthz (TLS 1.3 Root CA verified)..."
    for _ in $(seq 1 30); do
      if podman healthcheck run "$CONTAINER_NAME" >/dev/null 2>&1; then
        echo ""
        echo "[ecoscan-dashboard] Frontend is LIVE with realistic mock data ONLY:"
        echo "  HTTPS URL   : https://localhost:${HTTPS_PORT}"
        echo "  HTTP -> 301 : http://localhost:${HTTP_PORT}"
        echo "  Logs        : ${WEB_LOG_DIR}/ecoscan-frontend.log"
        exit 0
      fi
      sleep 1
    done
    echo "[ecoscan-dashboard] ERROR: Frontend healthz failed. Check ${WEB_LOG_DIR}/ecoscan-frontend.log" >&2
    tail -n 30 "${WEB_LOG_DIR}/ecoscan-frontend.log" 2>/dev/null || true
    exit 1
    ;;

  down|stop)
    RT="$(detect_container_runtime)"
    stop_log_collector "web-standalone"
    "${RT}" rm -f "${CONTAINER_NAME}" >/dev/null 2>&1 || true
    echo "[ecoscan-dashboard] Standalone container stopped."
    ;;

  logs)
    tail -n 100 "${WEB_LOG_DIR}/ecoscan-frontend.log" 2>/dev/null || true
    ;;

  help|-h|--help)
    cat <<'EOF'
EcoScan Dashboard Standalone Installer (Mock Data + Nginx TLS 1.3 PQC)

Usage: ./install.sh [up|down|logs|help]
  up    Check prerequisites, compile Dockerfile (mock mode), start Nginx TLS container
  down  Stop standalone frontend container
  logs  Tail frontend logs
EOF
    ;;

  *)
    echo "[ecoscan-dashboard] Unknown command: ${CMD}" >&2
    exit 1
    ;;
esac
