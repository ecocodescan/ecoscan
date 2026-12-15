#!/bin/sh
set -eu

# Secure Liquibase entrypoint enforcing encrypted TLS communication with
# the local PostgreSQL server or a managed PostgreSQL endpoint.

CHANGELOG_FILE="${LIQUIBASE_COMMAND_CHANGELOG_FILE:-db/changelog/db.changelog-master.yaml}"
CMD="${ECOSCAN_LIQUIBASE_COMMAND:-update}"
SSL_MODE="${DB_SSL_MODE:-verify-full}"
SSL_ROOT_CERT="${DB_SSL_ROOT_CERT:-}"
WAIT_SECONDS="${DB_WAIT_TIMEOUT_SECONDS:-30}"

test "$SSL_MODE" = verify-full || { echo "DB_SSL_MODE must be verify-full" >&2; exit 1; }
if [ -n "${LIQUIBASE_URL:-}" ]; then
  echo "Use DB_HOST and DB_NAME with a trusted CA instead of raw URLs" >&2
  exit 1
else
  HOST="${DB_HOST:-127.0.0.1}"
  PORT="${DB_PORT:-5432}"
  DBNAME="${DB_NAME:-ecoscan}"
  QUERY="ssl=true&sslmode=${SSL_MODE}"
  if [ -n "${SSL_ROOT_CERT}" ] && [ -f "${SSL_ROOT_CERT}" ]; then
    QUERY="${QUERY}&sslrootcert=${SSL_ROOT_CERT}"
  elif [ "${SSL_MODE}" = "verify-full" ] || [ "${SSL_MODE}" = "verify-ca" ]; then
    echo "[ecoscan-liquibase] ERROR: DB_SSL_MODE=${SSL_MODE} requires DB_SSL_ROOT_CERT file to exist (${SSL_ROOT_CERT:-unset})" >&2
    exit 1
  fi
  TARGET_URL="jdbc:postgresql://${HOST}:${PORT}/${DBNAME}?${QUERY}"

fi

export LIQUIBASE_COMMAND_URL="${TARGET_URL}"
export LIQUIBASE_COMMAND_CHANGELOG_FILE="${CHANGELOG_FILE}"
export LIQUIBASE_COMMAND_USERNAME="${DB_USER:-${LIQUIBASE_COMMAND_USERNAME:-ecoscan}}"
export LIQUIBASE_COMMAND_PASSWORD="${DB_PASSWORD:-${LIQUIBASE_COMMAND_PASSWORD:-}}"

echo "[ecoscan-liquibase] Running ${CMD} over verified TLS"
exec /liquibase/docker-entrypoint.sh "${CMD}" "$@"
