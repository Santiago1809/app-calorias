\set ON_ERROR_STOP on

-- S48: free AI is closed. New callers are rejected with reason `closed` and
-- orphan cleanup; existing free_ai_users keep re-accepting and consuming;
-- region is still checked before closed; cloud accounts and records survive.

DO $$
BEGIN
    IF public.free_ai_open() IS NOT FALSE THEN
        RAISE EXCEPTION 'free_ai_open() must return false while closed';
    END IF;
END $$;

SET ROLE anon;
DO $$
DECLARE
    v_blocked boolean := false;
BEGIN
    BEGIN
        PERFORM public.free_ai_open();
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'anon executed free_ai_open'; END IF;
END $$;
RESET ROLE;

SET ROLE authenticated;
DO $$
DECLARE
    v_blocked boolean := false;
BEGIN
    BEGIN
        PERFORM public.free_ai_open();
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'authenticated executed free_ai_open'; END IF;
END $$;
RESET ROLE;

DELETE FROM auth.users
WHERE id IN (
    'e4800000-0000-0000-0000-000000000001',
    'e4800000-0000-0000-0000-000000000002',
    'e4800000-0000-0000-0000-000000000003',
    'e4800000-0000-0000-0000-000000000004',
    'e4800000-0000-0000-0000-000000000005',
    'e4800000-0000-0000-0000-000000000006'
);

INSERT INTO auth.users (
    instance_id, id, aud, role, email, encrypted_password,
    email_confirmed_at, raw_app_meta_data, raw_user_meta_data, created_at, updated_at
) VALUES
    ('00000000-0000-0000-0000-000000000000', 'e4800000-0000-0000-0000-000000000001', 'authenticated', 'authenticated', 's48-new@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'e4800000-0000-0000-0000-000000000002', 'authenticated', 'authenticated', 's48-account@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'e4800000-0000-0000-0000-000000000003', 'authenticated', 'authenticated', 's48-existing@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'e4800000-0000-0000-0000-000000000004', 'authenticated', 'authenticated', 's48-region-new@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'e4800000-0000-0000-0000-000000000005', 'authenticated', 'authenticated', 's48-region-existing@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'e4800000-0000-0000-0000-000000000006', 'authenticated', 'authenticated', 's48-region-account@example.test', 'x', now(), '{}', '{}', now(), now());

INSERT INTO public.accounts (
    user_id, kdf_salt, key_check, last_seq, consent_version, consent_at, adult_confirmed
) VALUES
    ('e4800000-0000-0000-0000-000000000002', decode('00112233445566778899aabbccddeeff', 'hex'), 'kc-s48-account', 0, 'v1', now(), true),
    ('e4800000-0000-0000-0000-000000000006', decode('00112233445566778899aabbccddeeff', 'hex'), 'kc-s48-region-account', 0, 'v1', now(), true);

INSERT INTO public.records (
    user_id, record_id, seq, edited_at_ms, device_id, deleted, schema_version, payload
) VALUES (
    'e4800000-0000-0000-0000-000000000002', 'rec-s48-account', 1, 1000, 'dev-s48', false, 1, 'cipher-s48'
);

INSERT INTO public.free_ai_users (user_id, consent_version, adult, accepted_at) VALUES
    ('e4800000-0000-0000-0000-000000000003', 'v0', true, now()),
    ('e4800000-0000-0000-0000-000000000005', 'v0', true, now());

-- New user in CO: closed, nothing written, orphan auth user deleted.
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', 'e4800000-0000-0000-0000-000000000001', false),
       set_config('request.jwt.claims', '{"sub":"e4800000-0000-0000-0000-000000000001","role":"authenticated"}', false),
       set_config('request.headers', '{"cf-ipcountry":"CO"}', false);
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_accept('v1', true);
    IF v_result IS DISTINCT FROM jsonb_build_object('accepted', false, 'reason', 'closed') THEN
        RAISE EXCEPTION 'fresh CO accept while closed wrong: %', v_result;
    END IF;
END $$;
RESET ROLE;

DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = 'e4800000-0000-0000-0000-000000000001';
    IF v_count <> 0 THEN RAISE EXCEPTION 'closed rejection left orphan auth user'; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_users
    WHERE user_id = 'e4800000-0000-0000-0000-000000000001';
    IF v_count <> 0 THEN RAISE EXCEPTION 'closed rejection wrote free_ai_users row'; END IF;
END $$;

-- Cloud account holder in CO while closed: gets closed, keeps account and records.
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', 'e4800000-0000-0000-0000-000000000002', false),
       set_config('request.jwt.claims', '{"sub":"e4800000-0000-0000-0000-000000000002","role":"authenticated"}', false),
       set_config('request.headers', '{"cf-ipcountry":"CO"}', false);
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_accept('v1', true);
    IF v_result IS DISTINCT FROM jsonb_build_object('accepted', false, 'reason', 'closed') THEN
        RAISE EXCEPTION 'account holder accept while closed wrong: %', v_result;
    END IF;
    IF (public.get_account()->>'key_check') <> 'kc-s48-account' THEN
        RAISE EXCEPTION 'closed rejection blocked account holder: %', public.get_account();
    END IF;
END $$;
RESET ROLE;

DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = 'e4800000-0000-0000-0000-000000000002';
    IF v_count <> 1 THEN RAISE EXCEPTION 'closed rejection deleted cloud account auth user'; END IF;
    SELECT count(*) INTO v_count FROM public.accounts
    WHERE user_id = 'e4800000-0000-0000-0000-000000000002';
    IF v_count <> 1 THEN RAISE EXCEPTION 'closed rejection deleted cloud account row'; END IF;
    SELECT count(*) INTO v_count FROM public.records
    WHERE user_id = 'e4800000-0000-0000-0000-000000000002';
    IF v_count <> 1 THEN RAISE EXCEPTION 'closed rejection deleted cloud records'; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_users
    WHERE user_id = 'e4800000-0000-0000-0000-000000000002';
    IF v_count <> 0 THEN RAISE EXCEPTION 'closed rejection wrote free_ai row for account holder'; END IF;
END $$;

-- Existing free AI user in CO re-accepts fine and can still consume.
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', 'e4800000-0000-0000-0000-000000000003', false),
       set_config('request.jwt.claims', '{"sub":"e4800000-0000-0000-0000-000000000003","role":"authenticated"}', false),
       set_config('request.headers', '{"cf-ipcountry":"CO"}', false);
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_accept('v9', true);
    IF (v_result->>'accepted')::boolean IS NOT TRUE
        OR (v_result->>'consent_version') <> 'v9' THEN
        RAISE EXCEPTION 'existing free_ai user re-accept while closed failed: %', v_result;
    END IF;
END $$;
RESET ROLE;

DO $$
DECLARE
    v_row public.free_ai_users%rowtype;
    v_result jsonb;
BEGIN
    SELECT * INTO v_row FROM public.free_ai_users
    WHERE user_id = 'e4800000-0000-0000-0000-000000000003';
    IF v_row.consent_version <> 'v9' OR v_row.adult IS NOT TRUE THEN
        RAISE EXCEPTION 'existing free_ai row not updated: %', to_jsonb(v_row);
    END IF;
END $$;

SET ROLE service_role;
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_consume('e4800000-0000-0000-0000-000000000003', 10, 100);
    IF v_result->>'result' <> 'ok' THEN
        RAISE EXCEPTION 'existing free_ai user could not consume while closed: %', v_result;
    END IF;
END $$;
RESET ROLE;

-- Foreign country is checked before closed: reason region, orphan deleted,
-- existing free_ai row untouched, account holder kept.
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', 'e4800000-0000-0000-0000-000000000004', false),
       set_config('request.jwt.claims', '{"sub":"e4800000-0000-0000-0000-000000000004","role":"authenticated"}', false),
       set_config('request.headers', '{"cf-ipcountry":"US"}', false);
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_accept('v1', true);
    IF v_result IS DISTINCT FROM jsonb_build_object('accepted', false, 'reason', 'region') THEN
        RAISE EXCEPTION 'closed + foreign new user wrong: %', v_result;
    END IF;
END $$;

SELECT set_config('request.jwt.claim.sub', 'e4800000-0000-0000-0000-000000000005', false),
       set_config('request.jwt.claims', '{"sub":"e4800000-0000-0000-0000-000000000005","role":"authenticated"}', false),
       set_config('request.headers', '{"cf-ipcountry":"DE"}', false);
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_accept('v1', true);
    IF v_result IS DISTINCT FROM jsonb_build_object('accepted', false, 'reason', 'region') THEN
        RAISE EXCEPTION 'closed + foreign existing user wrong: %', v_result;
    END IF;
END $$;

SELECT set_config('request.jwt.claim.sub', 'e4800000-0000-0000-0000-000000000006', false),
       set_config('request.jwt.claims', '{"sub":"e4800000-0000-0000-0000-000000000006","role":"authenticated"}', false),
       set_config('request.headers', '{"cf-ipcountry":"DE"}', false);
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_accept('v1', true);
    IF v_result IS DISTINCT FROM jsonb_build_object('accepted', false, 'reason', 'region') THEN
        RAISE EXCEPTION 'closed + foreign account holder wrong: %', v_result;
    END IF;
END $$;
RESET ROLE;

DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = 'e4800000-0000-0000-0000-000000000004';
    IF v_count <> 0 THEN RAISE EXCEPTION 'region+closed rejection left orphan auth user'; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_users
    WHERE user_id = 'e4800000-0000-0000-0000-000000000004';
    IF v_count <> 0 THEN RAISE EXCEPTION 'region+closed rejection wrote free_ai row'; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_users
    WHERE user_id = 'e4800000-0000-0000-0000-000000000005'
      AND consent_version = 'v0';
    IF v_count <> 1 THEN RAISE EXCEPTION 'region+closed changed existing free_ai row'; END IF;
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = 'e4800000-0000-0000-0000-000000000006';
    IF v_count <> 1 THEN RAISE EXCEPTION 'region+closed deleted account holder'; END IF;
    SELECT count(*) INTO v_count FROM public.accounts
    WHERE user_id = 'e4800000-0000-0000-0000-000000000006';
    IF v_count <> 1 THEN RAISE EXCEPTION 'region+closed deleted account row'; END IF;
END $$;

DELETE FROM auth.users
WHERE id IN (
    'e4800000-0000-0000-0000-000000000002',
    'e4800000-0000-0000-0000-000000000003',
    'e4800000-0000-0000-0000-000000000005',
    'e4800000-0000-0000-0000-000000000006'
);

\echo 'S48 closed SQL tests passed'
