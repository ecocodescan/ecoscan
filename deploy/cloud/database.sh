#!/usr/bin/env bash
# For the hosted database only. Do not call the destructive development installers.
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${DB_PASSWORD:?}" "${DB_USER:?}" "${DB_HOST:?}" "${DB_NAME:?}"
[[ $DB_HOST =~ ^ep-[a-z0-9-]+\.[a-z0-9.-]+\.neon\.tech$ && $DB_HOST != *-pooler.* ]] || {
  echo 'Use the direct Neon hostname' >&2
  exit 1
}
[[ $DB_NAME =~ ^[a-zA-Z_][a-zA-Z0-9_]*$ && $DB_USER != ecoscan_runtime ]] || exit 1
export PGHOST="$DB_HOST" PGDATABASE="$DB_NAME" PGUSER="$DB_USER" PGPORT=5432
export PGSSLMODE=verify-full PGSSLROOTCERT=/etc/ssl/certs/ca-certificates.crt PGCONNECT_TIMEOUT=20
export PGOPTIONS="-c lock_timeout=10s -c statement_timeout=120s"
db() { PGPASSWORD="$DB_PASSWORD" psql -X --set ON_ERROR_STOP=on "$@"; }
case "${1:?}" in
  verify)
    # Read only the migration ledger. No locks, changesets or tenant data.
    result=$(db -Atc "SELECT EXISTS (SELECT FROM databasechangelog
      WHERE id='010-account-recovery-and-scope') AND NOT EXISTS
      (SELECT FROM databasechangeloglock WHERE locked)")
    [[ $result == t ]] || { echo "Check migrations and locks" >&2; exit 1; }
    echo "Migration access and schema verified"
    ;;
  partitions)
    db -c 'SELECT ensure_monthly_partitions(6);'
    db -f operations/maintenance.sql
    ;;
  migrate|release)
    db -c "SELECT 'ecoscan_runtime'::regrole;"
    for operation in validate update; do
      podman run --rm --pull=never \
        -e DB_HOST -e DB_NAME -e DB_USER -e DB_PASSWORD \
        -e DB_SSL_MODE=verify-full -e DB_SSL_ROOT_CERT=/tmp/neon-ca.crt \
        -v "$PGSSLROOTCERT:/tmp/neon-ca.crt:ro" \
        -e JAVA_TOOL_OPTIONS=-Djdk.tls.client.protocols=TLSv1.3 \
        -e ECOSCAN_LIQUIBASE_COMMAND="$operation" localhost/ecoscan-migrations:ci
    done
    db -f ecoscan-liquibase/scripts/runtime-grants.sql
    db -c 'SELECT id, author, exectype FROM databasechangelog ORDER BY orderexecuted;'
    ;;
  *) exit 2 ;;
esac
