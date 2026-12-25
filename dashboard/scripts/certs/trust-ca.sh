#!/bin/sh
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PROJECT_ROOT=$(CDPATH= cd -- "${SCRIPT_DIR}/../.." && pwd)
CA_CERT="${PROJECT_ROOT}/certs/ca/ecoscan-root-ca.crt"
KEYCHAIN="${HOME}/Library/Keychains/login.keychain-db"
CA_CN="Ecoscan Post-Quantum Root CA"

if [ ! -f "${CA_CERT}" ]; then
  echo "Root CA not found at ${CA_CERT}. Generating now..." >&2
  node "${SCRIPT_DIR}/generate-pqc-certs.mjs"
fi

OS_NAME=$(uname -s)
if [ "${OS_NAME}" = "Darwin" ]; then
  if [ "${1:-}" = "--install" ]; then
    # Replace any stale copies of the same local Root CA in login Keychain before adding current root
    while /usr/bin/security delete-certificate -c "${CA_CN}" "${KEYCHAIN}" >/dev/null 2>&1; do :; done
    /usr/bin/security add-trusted-cert -r trustRoot -k "${KEYCHAIN}" "${CA_CERT}"
    echo "Trusted '${CA_CN}' in macOS login Keychain (${KEYCHAIN}) for macOS, Safari, and Chrome."
  else
    echo "To trust '${CA_CN}' in macOS Keychain (used by macOS, Safari, Chrome, and Edge), run:"
    echo "  /usr/bin/security add-trusted-cert -r trustRoot -k \"${KEYCHAIN}\" \"${CA_CERT}\""
    echo "Or run: sh scripts/certs/trust-ca.sh --install"
  fi
else
  echo "To trust '${CA_CN}' on Linux/Alpine, copy ${CA_CERT} to"
  echo "/usr/local/share/ca-certificates/ecoscan-root-ca.crt and run update-ca-certificates."
fi
