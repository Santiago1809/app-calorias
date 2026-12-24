#!/usr/bin/env bash
# Resets the local Supabase database (applying supabase/migrations) and runs
# all SQL tests including the concurrent-push test.
set -euo pipefail
cd "$(dirname "$0")/../.."
DB_URL="${SOMA_TEST_DB_URL:-postgresql://postgres:postgres@127.0.0.1:54322/postgres}"
if [[ -z "${SOMA_TEST_SKIP_RESET:-}" ]]; then
  supabase db reset --local
fi
psql "$DB_URL" -v ON_ERROR_STOP=1 -f supabase/tests/sql_tests.sql
bash supabase/tests/concurrency_test.sh "$DB_URL"
psql "$DB_URL" -v ON_ERROR_STOP=1 -f supabase/tests/free_ai_sql_tests.sql
bash supabase/tests/free_ai_concurrency_test.sh "$DB_URL"
