#!/usr/bin/env bash
# 30 parallel free_ai_consume calls against a limit of 10 must grant exactly 10.
set -euo pipefail
DB_URL="${1:-${SOMA_TEST_DB_URL:-postgresql://postgres:postgres@127.0.0.1:54322/postgres}}"
UID_F='bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb'
TMP_DIR="$(mktemp -d /tmp/soma-free-ai-concurrency-XXXXXX)"
echo "Free AI concurrency logs: $TMP_DIR"

psql "$DB_URL" -v ON_ERROR_STOP=1 -q <<SQL
DELETE FROM auth.users WHERE id = '$UID_F';
INSERT INTO auth.users (
    instance_id, id, aud, role, email, encrypted_password,
    email_confirmed_at, raw_app_meta_data, raw_user_meta_data, created_at, updated_at
) VALUES (
    '00000000-0000-0000-0000-000000000000', '$UID_F',
    'authenticated', 'authenticated', 'fa-concurrent@example.test', 'x', now(), '{}', '{}', now(), now()
);
INSERT INTO public.free_ai_users (user_id, consent_version, adult, accepted_at)
VALUES ('$UID_F', 'v1', true, now());
DELETE FROM public.free_ai_usage WHERE user_id = '$UID_F';
SQL

pids=()
for i in $(seq 1 30); do
  (
    psql "$DB_URL" -At -v ON_ERROR_STOP=1 \
      -c "SET ROLE service_role; SELECT public.free_ai_consume('$UID_F', 10, 1000);" \
      > "$TMP_DIR/out-$i.log" 2> "$TMP_DIR/err-$i.log"
  ) &
  pids+=("$!")
done

failed=0
for pid in "${pids[@]}"; do
  if ! wait "$pid"; then
    failed=1
  fi
done
if [[ "$failed" != "0" ]]; then
  echo "A concurrent consume call errored" >&2
  cat "$TMP_DIR"/err-*.log >&2
  exit 1
fi

ok_count="$(grep -h -c '"result": "ok"' "$TMP_DIR"/out-*.log | awk '{s+=$1} END {print s+0}')"
limit_count="$(grep -h -c '"result": "daily_limit"' "$TMP_DIR"/out-*.log | awk '{s+=$1} END {print s+0}')"
used="$(psql "$DB_URL" -At -c "SELECT used FROM public.free_ai_usage WHERE user_id = '$UID_F'")"

if [[ "$ok_count" != "10" || "$limit_count" != "20" || "$used" != "10" ]]; then
  echo "concurrency mismatch: ok=$ok_count daily_limit=$limit_count used=$used" >&2
  head -50 "$TMP_DIR"/out-*.log "$TMP_DIR"/err-*.log >&2
  exit 1
fi

psql "$DB_URL" -q -c "DELETE FROM auth.users WHERE id = '$UID_F'"
echo "Free AI concurrency test passed (10 ok / 20 daily_limit / used=10)"
