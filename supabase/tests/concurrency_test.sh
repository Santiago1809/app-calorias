#!/usr/bin/env bash
# Verifies that two concurrent push_records calls never expose a skipped seq.
set -euo pipefail
DB_URL="${1:-${SOMA_TEST_DB_URL:-postgresql://postgres:postgres@127.0.0.1:54322/postgres}}"
UID_E='55555555-5555-5555-5555-555555555555'

psql "$DB_URL" -v ON_ERROR_STOP=1 -q <<SQL
DELETE FROM auth.users WHERE id = '$UID_E';
INSERT INTO auth.users (
    instance_id, id, aud, role, email, encrypted_password,
    email_confirmed_at, raw_app_meta_data, raw_user_meta_data, created_at, updated_at
) VALUES (
    '00000000-0000-0000-0000-000000000000', '$UID_E',
    'authenticated', 'authenticated', 'e@example.test', 'x', now(), '{}', '{}', now(), now()
);
INSERT INTO public.accounts (
    user_id, kdf_salt, key_check, last_seq, consent_version, consent_at, adult_confirmed
) VALUES (
    '$UID_E', decode('00112233445566778899aabbccddeeff','hex'), 'kc-e', 0, 'v1', now(), true
);
SQL

session_sql() {
  local record_id="$1"
  cat <<SQL
BEGIN;
SET LOCAL ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', '$UID_E', true),
       set_config('request.jwt.claims', '{"sub":"$UID_E","role":"authenticated"}', true);
SELECT public.push_records(
    '[{"record_id":"$record_id","base_seq":0,"edited_at_ms":1000,"device_id":"dev-e","deleted":false,"schema_version":1,"payload":"cipher-$record_id"}]'::jsonb
);
SELECT pg_sleep(2);
COMMIT;
SQL
}

session_sql 'race-1' | psql "$DB_URL" -v ON_ERROR_STOP=1 -q > /tmp/soma-race-1.log 2>&1 &
pid1=$!
sleep 0.8
session_sql 'race-2' | psql "$DB_URL" -v ON_ERROR_STOP=1 -q > /tmp/soma-race-2.log 2>&1 &
pid2=$!
# At this point session 1 holds the account lock and its insert is uncommitted.
sleep 0.5
visible_early="$(psql "$DB_URL" -At -c "SELECT count(*) FROM public.records WHERE user_id = '$UID_E'")"
if [[ "$visible_early" != "0" ]]; then
  echo "reader saw uncommitted rows: $visible_early" >&2
  cat /tmp/soma-race-1.log /tmp/soma-race-2.log >&2
  kill "$pid1" "$pid2" 2>/dev/null || true
  exit 1
fi
# Wait for session 1 commit (~2s) so session 2 can push and go to sleep.
sleep 1.4
visible_mid="$(psql "$DB_URL" -At -c "SELECT coalesce(string_agg(seq::text, ',' ORDER BY seq), '') FROM public.records WHERE user_id = '$UID_E'")"
if [[ "$visible_mid" != "1" ]]; then
  echo "reader skipped or saw out-of-order seqs mid-race: '$visible_mid'" >&2
  cat /tmp/soma-race-1.log /tmp/soma-race-2.log >&2
  kill "$pid1" "$pid2" 2>/dev/null || true
  exit 1
fi
wait "$pid1"
wait "$pid2"
visible_final="$(psql "$DB_URL" -At -c "SELECT string_agg(seq::text, ',' ORDER BY seq) FROM public.records WHERE user_id = '$UID_E'")"
last_seq="$(psql "$DB_URL" -At -c "SELECT last_seq FROM public.accounts WHERE user_id = '$UID_E'")"
if [[ "$visible_final" != "1,2" || "$last_seq" != "2" ]]; then
  echo "race final state wrong: seqs='$visible_final' last_seq='$last_seq'" >&2
  cat /tmp/soma-race-1.log /tmp/soma-race-2.log >&2
  exit 1
fi
echo 'Concurrency test passed'
