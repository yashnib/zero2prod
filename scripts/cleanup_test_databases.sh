#!/usr/bin/env bash
set -euo pipefail

# Use local psql with standard PG* variables, or psql in the Docker container
# created by init_db.sh. Run after tests stop; active databases are not dropped.
if command -v psql >/dev/null 2>&1; then
  psql_command=(psql)
elif command -v docker >/dev/null 2>&1; then
  psql_command=(docker exec -i "${CONTAINER_NAME:-postgres}" psql -U "${PGUSER:-postgres}")
else
  echo >&2 "Error: install psql or start the PostgreSQL Docker container."
  exit 1
fi

"${psql_command[@]}" -X -v ON_ERROR_STOP=1 -d postgres <<'SQL'
SELECT format('DROP DATABASE %I;', datname)
FROM pg_database
WHERE datname ~ '^zero2prod_test_[0-9a-f]{32}$'
ORDER BY datname
\gexec
SQL
