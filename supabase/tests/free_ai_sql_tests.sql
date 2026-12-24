\set ON_ERROR_STOP on

-- Fixed local test users for S45 free-ai schema/RPC tests.
DELETE FROM auth.users
WHERE id IN (
    '66666666-6666-6666-6666-666666666666',
    '77777777-7777-7777-7777-777777777777',
    '88888888-8888-8888-8888-888888888888',
    '99999999-9999-9999-9999-999999999999',
    'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa'
);

INSERT INTO auth.users (
    instance_id, id, aud, role, email, encrypted_password,
    email_confirmed_at, raw_app_meta_data, raw_user_meta_data, created_at, updated_at
) VALUES
    ('00000000-0000-0000-0000-000000000000', '66666666-6666-6666-6666-666666666666',
     'authenticated', 'authenticated', 'fa-u1@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', '77777777-7777-7777-7777-777777777777',
     'authenticated', 'authenticated', 'fa-u2@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', '88888888-8888-8888-8888-888888888888',
     'authenticated', 'authenticated', 'fa-u3@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', '99999999-9999-9999-9999-999999999999',
     'authenticated', 'authenticated', 'fa-u4@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa',
     'authenticated', 'authenticated', 'fa-u5@example.test', 'x', now(), '{}', '{}', now(), now());

-- U4 also has a cloud accounts row (so forget must keep its auth user).
INSERT INTO public.accounts (
    user_id, kdf_salt, key_check, last_seq, consent_version, consent_at, adult_confirmed
) VALUES (
    '99999999-9999-9999-9999-999999999999',
    decode('00112233445566778899aabbccddeeff', 'hex'),
    'kc-u4', 0, 'v1', now(), true
);

-- S47: local tests run as a Colombian request unless a case changes it.
SELECT set_config('request.headers', '{"cf-ipcountry":"CO"}', false);

-- RLS enabled and forced on both tables.
DO $$
DECLARE
    v_rls boolean;
    v_force boolean;
BEGIN
    SELECT relrowsecurity, relforcerowsecurity INTO v_rls, v_force
    FROM pg_class WHERE oid = 'public.free_ai_users'::regclass;
    IF v_rls IS NOT TRUE OR v_force IS NOT TRUE THEN
        RAISE EXCEPTION 'free_ai_users RLS/force not enabled';
    END IF;
    SELECT relrowsecurity, relforcerowsecurity INTO v_rls, v_force
    FROM pg_class WHERE oid = 'public.free_ai_usage'::regclass;
    IF v_rls IS NOT TRUE OR v_force IS NOT TRUE THEN
        RAISE EXCEPTION 'free_ai_usage RLS/force not enabled';
    END IF;
END $$;

-- anon has no table or RPC access.
SET ROLE anon;
DO $$
DECLARE
    v_blocked boolean;
BEGIN
    v_blocked := false;
    BEGIN
        PERFORM count(*) FROM public.free_ai_users;
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'anon read free_ai_users'; END IF;

    v_blocked := false;
    BEGIN
        PERFORM count(*) FROM public.free_ai_usage;
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'anon read free_ai_usage'; END IF;

    v_blocked := false;
    BEGIN
        PERFORM public.free_ai_accept('v1', true);
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'anon executed free_ai_accept'; END IF;

    v_blocked := false;
    BEGIN
        PERFORM public.free_ai_forget();
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'anon executed free_ai_forget'; END IF;

    v_blocked := false;
    BEGIN
        PERFORM public.free_ai_consume(NULL, 1, 1);
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'anon executed free_ai_consume'; END IF;

    v_blocked := false;
    BEGIN
        PERFORM public.free_ai_refund(NULL, now()::date);
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'anon executed free_ai_refund'; END IF;
END $$;
RESET ROLE;

-- authenticated cannot read/write tables directly or run service RPCs.
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', '66666666-6666-6666-6666-666666666666', false),
       set_config('request.jwt.claims', '{"sub":"66666666-6666-6666-6666-666666666666","role":"authenticated"}', false);
DO $$
DECLARE
    v_blocked boolean;
BEGIN
    v_blocked := false;
    BEGIN
        PERFORM count(*) FROM public.free_ai_users;
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'authenticated read free_ai_users'; END IF;

    v_blocked := false;
    BEGIN
        PERFORM count(*) FROM public.free_ai_usage;
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'authenticated read free_ai_usage'; END IF;

    v_blocked := false;
    BEGIN
        INSERT INTO public.free_ai_users (user_id, consent_version, adult, accepted_at)
        VALUES ('66666666-6666-6666-6666-666666666666', 'v1', true, now());
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'authenticated inserted free_ai_users'; END IF;

    v_blocked := false;
    BEGIN
        INSERT INTO public.free_ai_usage (user_id, day, used)
        VALUES ('66666666-6666-6666-6666-666666666666', now(), 1);
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'authenticated inserted free_ai_usage'; END IF;

    v_blocked := false;
    BEGIN
        PERFORM public.free_ai_consume('66666666-6666-6666-6666-666666666666', 10, 100);
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'authenticated executed free_ai_consume'; END IF;

    v_blocked := false;
    BEGIN
        PERFORM public.free_ai_refund('66666666-6666-6666-6666-666666666666', now()::date);
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'authenticated executed free_ai_refund'; END IF;
END $$;

-- S48: free AI is closed; give U1 an existing row so updates stay testable.
RESET ROLE;
INSERT INTO public.free_ai_users (user_id, consent_version, adult, accepted_at)
VALUES ('66666666-6666-6666-6666-666666666666', 'v0', true, now());
SET ROLE authenticated;

-- Consent validation and repeat update (U1).
DO $$
DECLARE
    v_result jsonb;
BEGIN
    BEGIN
        PERFORM public.free_ai_accept('v1', false);
        RAISE EXCEPTION 'adult false accepted';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%adult_required%' THEN RAISE; END IF;
    END;
    BEGIN
        PERFORM public.free_ai_accept('', true);
        RAISE EXCEPTION 'empty consent version accepted';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%invalid_consent%' THEN RAISE; END IF;
    END;
    BEGIN
        PERFORM public.free_ai_accept(repeat('v', 65), true);
        RAISE EXCEPTION '65-char consent version accepted';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%invalid_consent%' THEN RAISE; END IF;
    END;
    v_result := public.free_ai_accept(repeat('v', 64), true);
    IF (v_result->>'accepted')::boolean IS NOT TRUE THEN
        RAISE EXCEPTION 'valid accept failed: %', v_result;
    END IF;
    PERFORM pg_sleep(0.01);
    v_result := public.free_ai_accept('v2', true);
    IF (v_result->>'consent_version') <> 'v2' THEN
        RAISE EXCEPTION 'repeat accept did not update version: %', v_result;
    END IF;
END $$;
RESET ROLE;

DO $$
DECLARE
    v_row public.free_ai_users%rowtype;
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM public.free_ai_users
    WHERE user_id = '66666666-6666-6666-6666-666666666666';
    IF v_count <> 1 THEN RAISE EXCEPTION 'repeat accept duplicated row: %', v_count; END IF;
    SELECT * INTO v_row FROM public.free_ai_users
    WHERE user_id = '66666666-6666-6666-6666-666666666666';
    IF v_row.consent_version <> 'v2' OR v_row.adult IS NOT TRUE THEN
        RAISE EXCEPTION 'accept did not update consent: %', to_jsonb(v_row);
    END IF;
END $$;

-- U2 has not accepted: consume must ask for consent and not write usage.
SET ROLE service_role;
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_consume('77777777-7777-7777-7777-777777777777', 10, 100);
    IF v_result->>'result' <> 'consent_required' THEN
        RAISE EXCEPTION 'unconsented consume wrong result: %', v_result;
    END IF;
END $$;
RESET ROLE;

DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM public.free_ai_usage
    WHERE user_id = '77777777-7777-7777-7777-777777777777';
    IF v_count <> 0 THEN RAISE EXCEPTION 'consent_required consumed quota'; END IF;
END $$;

-- Accept U2 and test user limit, Bogota day, refund floor and purge.
INSERT INTO public.free_ai_users (user_id, consent_version, adult, accepted_at)
VALUES ('77777777-7777-7777-7777-777777777777', 'v0', true, now());
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', '77777777-7777-7777-7777-777777777777', false),
       set_config('request.jwt.claims', '{"sub":"77777777-7777-7777-7777-777777777777","role":"authenticated"}', false);
SELECT public.free_ai_accept('v1', true);
RESET ROLE;

-- Purge fixtures for U5 (>30 days removed, 30 days kept).
DO $$
DECLARE
    v_day date := (now() at time zone 'America/Bogota')::date;
BEGIN
    DELETE FROM public.free_ai_usage WHERE user_id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';
    INSERT INTO public.free_ai_usage (user_id, day, used) VALUES
        ('aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', v_day - 40, 5),
        ('aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', v_day - 31, 5),
        ('aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', v_day - 30, 5);
END $$;

DELETE FROM public.free_ai_usage WHERE user_id = '66666666-6666-6666-6666-666666666666';

SET ROLE service_role;
DO $$
DECLARE
    v_day date := (now() at time zone 'America/Bogota')::date;
    v_result jsonb;
BEGIN
    -- Day boundary: usage on yesterday does not count against today.
    v_result := public.free_ai_consume('66666666-6666-6666-6666-666666666666', 2, 100);
    IF v_result->>'result' <> 'ok' OR (v_result->>'day')::date <> v_day THEN
        RAISE EXCEPTION 'first consume wrong: % expected day %', v_result, v_day;
    END IF;
    v_result := public.free_ai_consume('66666666-6666-6666-6666-666666666666', 2, 100);
    IF v_result->>'result' <> 'ok' THEN
        RAISE EXCEPTION 'second consume wrong: %', v_result;
    END IF;
    v_result := public.free_ai_consume('66666666-6666-6666-6666-666666666666', 2, 100);
    IF v_result->>'result' <> 'daily_limit' THEN
        RAISE EXCEPTION 'third consume should hit daily_limit: %', v_result;
    END IF;

    -- Refund never drops below zero.
    v_result := public.free_ai_refund('66666666-6666-6666-6666-666666666666', v_day);
    IF (v_result->>'refunded')::boolean IS NOT TRUE THEN
        RAISE EXCEPTION 'first refund failed: %', v_result;
    END IF;
    v_result := public.free_ai_refund('66666666-6666-6666-6666-666666666666', v_day);
    IF (v_result->>'refunded')::boolean IS NOT TRUE THEN
        RAISE EXCEPTION 'second refund failed: %', v_result;
    END IF;
    v_result := public.free_ai_refund('66666666-6666-6666-6666-666666666666', v_day);
    IF (v_result->>'refunded')::boolean IS NOT FALSE THEN
        RAISE EXCEPTION 'refund below zero was reported as refunded: %', v_result;
    END IF;

    -- Purge runs on consume.
    v_result := public.free_ai_consume('66666666-6666-6666-6666-666666666666', 10, 100);
    IF v_result->>'result' <> 'ok' THEN
        RAISE EXCEPTION 'consume after refunds failed: %', v_result;
    END IF;
END $$;
RESET ROLE;

DO $$
DECLARE
    v_day date := (now() at time zone 'America/Bogota')::date;
    v_used integer;
    v_old bigint;
    v_kept bigint;
BEGIN
    SELECT used INTO v_used FROM public.free_ai_usage
    WHERE user_id = '66666666-6666-6666-6666-666666666666' AND day = v_day;
    IF v_used <> 1 THEN
        RAISE EXCEPTION 'expected used=1 after refunds+consume, got %', v_used;
    END IF;
    SELECT count(*) INTO v_old FROM public.free_ai_usage
    WHERE user_id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa' AND day < v_day - 30;
    IF v_old <> 0 THEN RAISE EXCEPTION 'old usage rows were not purged: %', v_old; END IF;
    SELECT count(*) INTO v_kept FROM public.free_ai_usage
    WHERE user_id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa' AND day = v_day - 30;
    IF v_kept <> 1 THEN RAISE EXCEPTION '30-day-old usage row was purged'; END IF;
END $$;

-- Global pause: after global limit is reached, everyone gets paused.
DELETE FROM public.free_ai_usage;
SET ROLE service_role;
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_consume('66666666-6666-6666-6666-666666666666', 10, 2);
    IF v_result->>'result' <> 'ok' THEN RAISE EXCEPTION 'global consume 1: %', v_result; END IF;
    v_result := public.free_ai_consume('77777777-7777-7777-7777-777777777777', 10, 2);
    IF v_result->>'result' <> 'ok' THEN RAISE EXCEPTION 'global consume 2: %', v_result; END IF;
    v_result := public.free_ai_consume('66666666-6666-6666-6666-666666666666', 10, 2);
    IF v_result->>'result' <> 'paused' THEN
        RAISE EXCEPTION 'global pause not enforced: %', v_result;
    END IF;
END $$;
RESET ROLE;

DO $$
DECLARE
    v_total bigint;
BEGIN
    SELECT coalesce(sum(used), 0) INTO v_total FROM public.free_ai_usage
    WHERE day = (now() at time zone 'America/Bogota')::date;
    IF v_total <> 2 THEN RAISE EXCEPTION 'paused request changed usage: %', v_total; END IF;
END $$;

-- Forget with a cloud accounts row: keeps auth user and account.
INSERT INTO public.free_ai_users (user_id, consent_version, adult, accepted_at)
VALUES ('99999999-9999-9999-9999-999999999999', 'v0', true, now());
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', '99999999-9999-9999-9999-999999999999', false),
       set_config('request.jwt.claims', '{"sub":"99999999-9999-9999-9999-999999999999","role":"authenticated"}', false);
SELECT public.free_ai_accept('v1', true);
RESET ROLE;
SET ROLE service_role;
SELECT public.free_ai_consume('99999999-9999-9999-9999-999999999999', 10, 100);
RESET ROLE;
SET ROLE authenticated;
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_forget();
    IF (v_result->>'forgotten')::boolean IS NOT TRUE
        OR (v_result->>'user_deleted')::boolean IS NOT FALSE THEN
        RAISE EXCEPTION 'forget with account wrong: %', v_result;
    END IF;
END $$;
RESET ROLE;
DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = '99999999-9999-9999-9999-999999999999';
    IF v_count <> 1 THEN RAISE EXCEPTION 'forget deleted cloud account user'; END IF;
    SELECT count(*) INTO v_count FROM public.accounts
    WHERE user_id = '99999999-9999-9999-9999-999999999999';
    IF v_count <> 1 THEN RAISE EXCEPTION 'forget deleted cloud account row'; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_users
    WHERE user_id = '99999999-9999-9999-9999-999999999999';
    IF v_count <> 0 THEN RAISE EXCEPTION 'forget kept free_ai_users row'; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_usage
    WHERE user_id = '99999999-9999-9999-9999-999999999999';
    IF v_count <> 0 THEN RAISE EXCEPTION 'forget kept free_ai_usage row'; END IF;
END $$;

-- Forget without accounts row: also deletes the auth user.
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', '66666666-6666-6666-6666-666666666666', false),
       set_config('request.jwt.claims', '{"sub":"66666666-6666-6666-6666-666666666666","role":"authenticated"}', false);
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_forget();
    IF (v_result->>'forgotten')::boolean IS NOT TRUE
        OR (v_result->>'user_deleted')::boolean IS NOT TRUE THEN
        RAISE EXCEPTION 'forget without account wrong: %', v_result;
    END IF;
END $$;
RESET ROLE;
DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = '66666666-6666-6666-6666-666666666666';
    IF v_count <> 0 THEN RAISE EXCEPTION 'forget left auth user'; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_users
    WHERE user_id = '66666666-6666-6666-6666-666666666666';
    IF v_count <> 0 THEN RAISE EXCEPTION 'forget left free_ai_users row'; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_usage
    WHERE user_id = '66666666-6666-6666-6666-666666666666';
    IF v_count <> 0 THEN RAISE EXCEPTION 'forget left free_ai_usage row'; END IF;
END $$;

-- Account deletion cascades free_ai rows (U5).
INSERT INTO public.free_ai_users (user_id, consent_version, adult, accepted_at)
VALUES ('aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', 'v0', true, now());
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', false),
       set_config('request.jwt.claims', '{"sub":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa","role":"authenticated"}', false);
SELECT public.free_ai_accept('v1', true);
RESET ROLE;
SET ROLE service_role;
SELECT public.free_ai_consume('aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', 10, 100);
RESET ROLE;
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', false),
       set_config('request.jwt.claims', '{"sub":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa","role":"authenticated"}', false);
SELECT public.delete_account();
RESET ROLE;
DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';
    IF v_count <> 0 THEN RAISE EXCEPTION 'account deletion left auth user'; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_users
    WHERE user_id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';
    IF v_count <> 0 THEN RAISE EXCEPTION 'account deletion did not cascade free_ai_users'; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_usage
    WHERE user_id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';
    IF v_count <> 0 THEN RAISE EXCEPTION 'account deletion did not cascade free_ai_usage'; END IF;
END $$;

-- Cleanup remaining fixtures.
DELETE FROM auth.users
WHERE id IN (
    '77777777-7777-7777-7777-777777777777',
    '88888888-8888-8888-8888-888888888888',
    '99999999-9999-9999-9999-999999999999'
);

\echo 'Free AI SQL tests passed'
