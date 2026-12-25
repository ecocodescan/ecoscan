#!/usr/bin/env bash
# Restore a trusted custom-format Ecoscan archive into an isolated ephemeral container.
set -euo pipefail
cd "$(dirname "$0")/.."
archive="${1:?Supply the absolute path to a trusted pg_dump -Fc archive}"
[[ "$archive" == /* && -s "$archive" ]] || exit 2
db=$(podman run -d --rm --network none --pull=never --tmpfs /var/lib/postgresql:rw -e POSTGRES_HOST_AUTH_METHOD=trust docker.io/library/postgres:19-alpine)
trap 'podman stop -t 2 "$db" >/dev/null' EXIT
for attempt in {1..60}; do
  if podman exec "$db" pg_isready -h 127.0.0.1 -U postgres >/dev/null; then break; fi
  sleep 1
done
podman exec -i "$db" pg_restore -U postgres -d postgres --no-owner --no-acl --exit-on-error < "$archive"
podman exec -i "$db" psql -X -U postgres -v ON_ERROR_STOP=1 <ecoscan-liquibase/scripts/verify.sql
podman exec -i "$db" psql -X -U postgres -v ON_ERROR_STOP=1 <operations/maintenance.sql
