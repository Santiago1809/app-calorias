\set ON_ERROR_STOP on

-- S47 region gate: helper parsing, rejected writes/cleanup, existing accounts
-- abroad still work, and CO keeps today's behavior.

DO $$
BEGIN
    -- No request.headers setting at all in a fresh session.
    IF public.soma_is_colombia() IS NOT FALSE THEN
        RAISE EXCEPTION 'missing request.headers should not be Colombia';
    END IF;
END $$;

DO $$
DECLARE
    v_headers text;
    v_bad text[] := ARRAY[
        '',
        'not json',
        '{}',
        '{"cf-ipcountry":""}',
        '{"cf-ipcountry":"co"}',
        '{"cf-ipcountry":"DE"}',
        '{"cf-ipcountry":"US"}',
        '{"cf-ipcountry":"T1"}',
        '{"cf-ipcountry":"XX"}',
        '{"cf-ipcountry":"CO "}',
        '{"cf-ipcountry":null}',
        '{"x-forwarded-for":"181.49.0.1"}',
        '{"cf-ipcountry":"CO"'
    ];
BEGIN
    FOREACH v_headers IN ARRAY v_bad LOOP
        PERFORM set_config('request.headers', v_headers, false);
        IF public.soma_is_colombia() IS NOT FALSE THEN
            RAISE EXCEPTION 'expected not Colombia for headers: %', v_headers;
        END IF;
    END LOOP;
    PERFORM set_config('request.headers', '{"cf-ipcountry":"CO"}', false);
    IF public.soma_is_colombia() IS NOT TRUE THEN
        RAISE EXCEPTION 'CO should be accepted';
    END IF;
    PERFORM set_config(
        'request.headers',
        '{"cf-ipcountry":"CO","x-forwarded-for":"203.0.113.9"}',
        false
    );
    IF public.soma_is_colombia() IS NOT TRUE THEN
        RAISE EXCEPTION 'CO must ignore x-forwarded-for';
    END IF;
    PERFORM set_config(
        'request.headers',
        '{"cf-ipcountry":"DE","x-forwarded-for":"181.49.0.1"}',
        false
    );
    IF public.soma_is_colombia() IS NOT FALSE THEN
        RAISE EXCEPTION 'forged x-forwarded-for bypassed country check';
    END IF;
END $$;

-- Private helper is not executable by anon or authenticated.
SET ROLE anon;
DO $$
DECLARE
    v_blocked boolean := false;
BEGIN
    BEGIN
        PERFORM public.soma_is_colombia();
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'anon executed soma_is_colombia'; END IF;
END $$;
RESET ROLE;

SET ROLE authenticated;
DO $$
DECLARE
    v_blocked boolean := false;
BEGIN
    BEGIN
        PERFORM public.soma_is_colombia();
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'authenticated executed soma_is_colombia'; END IF;
END $$;
RESET ROLE;

-- Fixtures.
DELETE FROM auth.users
WHERE id IN (
    'c0000000-0000-0000-0000-000000000001',
    'c0000000-0000-0000-0000-000000000002',
    'c0000000-0000-0000-0000-000000000003',
    'c0000000-0000-0000-0000-000000000004',
    'c0000000-0000-0000-0000-000000000005',
    'c0000000-0000-0000-0000-000000000006',
    'c0000000-0000-0000-0000-000000000007',
    'c0000000-0000-0000-0000-000000000008',
    'd1111111-1111-1111-1111-111111111111',
    'd2222222-2222-2222-2222-222222222221',
    'd2222222-2222-2222-2222-222222222222',
    'd2222222-2222-2222-2222-222222222223',
    'd3333333-3333-3333-3333-333333333333',
    'd4444444-4444-4444-4444-444444444444',
    'd5555555-5555-5555-5555-555555555555',
    'd6666666-6666-6666-6666-666666666666',
    'd7777777-7777-7777-7777-777777777777'
);

INSERT INTO auth.users (
    instance_id, id, aud, role, email, encrypted_password,
    email_confirmed_at, raw_app_meta_data, raw_user_meta_data, created_at, updated_at
) VALUES
    ('00000000-0000-0000-0000-000000000000', 'c0000000-0000-0000-0000-000000000001', 'authenticated', 'authenticated', 's47-r1@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'c0000000-0000-0000-0000-000000000002', 'authenticated', 'authenticated', 's47-r2@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'c0000000-0000-0000-0000-000000000003', 'authenticated', 'authenticated', 's47-r3@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'c0000000-0000-0000-0000-000000000004', 'authenticated', 'authenticated', 's47-r4@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'c0000000-0000-0000-0000-000000000005', 'authenticated', 'authenticated', 's47-r5@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'c0000000-0000-0000-0000-000000000006', 'authenticated', 'authenticated', 's47-r6@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'c0000000-0000-0000-0000-000000000007', 'authenticated', 'authenticated', 's47-r7@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'c0000000-0000-0000-0000-000000000008', 'authenticated', 'authenticated', 's47-r8@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'd1111111-1111-1111-1111-111111111111', 'authenticated', 'authenticated', 's47-account@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'd2222222-2222-2222-2222-222222222221', 'authenticated', 'authenticated', 's47-new@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'd2222222-2222-2222-2222-222222222222', 'authenticated', 'authenticated', 's47-new-free@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'd2222222-2222-2222-2222-222222222223', 'authenticated', 'authenticated', 's47-existing-create@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'd3333333-3333-3333-3333-333333333333', 'authenticated', 'authenticated', 's47-free-existing@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'd4444444-4444-4444-4444-444444444444', 'authenticated', 'authenticated', 's47-forget@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'd5555555-5555-5555-5555-555555555555', 'authenticated', 'authenticated', 's47-delete@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'd6666666-6666-6666-6666-666666666666', 'authenticated', 'authenticated', 's47-co@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', 'd7777777-7777-7777-7777-777777777777', 'authenticated', 'authenticated', 's47-validation@example.test', 'x', now(), '{}', '{}', now(), now());

INSERT INTO public.accounts (
    user_id, kdf_salt, key_check, last_seq, consent_version, consent_at, adult_confirmed
) VALUES
    ('d1111111-1111-1111-1111-111111111111', decode('00112233445566778899aabbccddeeff', 'hex'), 'kc-s47-account', 0, 'v1', now(), true),
    ('d2222222-2222-2222-2222-222222222223', decode('00112233445566778899aabbccddeeff', 'hex'), 'kc-s47-existing', 0, 'v1', now(), true),
    ('d5555555-5555-5555-5555-555555555555', decode('00112233445566778899aabbccddeeff', 'hex'), 'kc-s47-delete', 0, 'v1', now(), true);

INSERT INTO public.records (
    user_id, record_id, seq, edited_at_ms, device_id, deleted, schema_version, payload
) VALUES (
    'd5555555-5555-5555-5555-555555555555', 'rec-s47-delete', 1, 1000, 'dev-s47', false, 1, 'cipher-s47'
);

INSERT INTO public.free_ai_users (user_id, consent_version, adult, accepted_at) VALUES
    ('d2222222-2222-2222-2222-222222222222', 'v0', true, now()),
    ('d3333333-3333-3333-3333-333333333333', 'v0', true, now()),
    ('d4444444-4444-4444-4444-444444444444', 'v0', true, now()),
    ('d6666666-6666-6666-6666-666666666666', 'v0', true, now());

-- free_ai_accept rejects every non-CO variant, writes nothing and deletes orphan auth users.
SET ROLE authenticated;
DO $$
DECLARE
    v_ids uuid[] := ARRAY[
        'c0000000-0000-0000-0000-000000000001'::uuid,
        'c0000000-0000-0000-0000-000000000002'::uuid,
        'c0000000-0000-0000-0000-000000000003'::uuid,
        'c0000000-0000-0000-0000-000000000004'::uuid,
        'c0000000-0000-0000-0000-000000000005'::uuid,
        'c0000000-0000-0000-0000-000000000006'::uuid,
        'c0000000-0000-0000-0000-000000000007'::uuid,
        'c0000000-0000-0000-0000-000000000008'::uuid
    ];
    v_headers text[] := ARRAY[
        '{"cf-ipcountry":"DE"}',
        '{"cf-ipcountry":"US"}',
        '{"cf-ipcountry":"co"}',
        '{"cf-ipcountry":""}',
        '{"x-forwarded-for":"181.49.0.1"}',
        '{"cf-ipcountry":"T1"}',
        '{"cf-ipcountry":"XX"}',
        'not json'
    ];
    v_result jsonb;
BEGIN
    FOR i IN 1..array_length(v_ids, 1) LOOP
        PERFORM set_config('request.jwt.claim.sub', v_ids[i]::text, false);
        PERFORM set_config(
            'request.jwt.claims',
            jsonb_build_object('sub', v_ids[i]::text, 'role', 'authenticated')::text,
            false
        );
        PERFORM set_config('request.headers', v_headers[i], false);
        v_result := public.free_ai_accept('v1', true);
        IF v_result IS DISTINCT FROM jsonb_build_object('accepted', false, 'reason', 'region') THEN
            RAISE EXCEPTION 'free_ai_accept region result wrong for %: %', v_headers[i], v_result;
        END IF;
    END LOOP;
END $$;
RESET ROLE;

DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id::text LIKE 'c0000000-0000-0000-0000-00000000000%';
    IF v_count <> 0 THEN RAISE EXCEPTION 'region rejection left % orphan auth users', v_count; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_users
    WHERE user_id::text LIKE 'c0000000-0000-0000-0000-00000000000%';
    IF v_count <> 0 THEN RAISE EXCEPTION 'region rejection wrote free_ai_users rows'; END IF;
END $$;

-- Validations keep their original order before the region check.
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', 'd7777777-7777-7777-7777-777777777777', false),
       set_config('request.jwt.claims', '{"sub":"d7777777-7777-7777-7777-777777777777","role":"authenticated"}', false),
       set_config('request.headers', '{"cf-ipcountry":"DE"}', false);
DO $$
BEGIN
    BEGIN
        PERFORM public.free_ai_accept('v1', false);
        RAISE EXCEPTION 'adult false accepted abroad';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%adult_required%' THEN RAISE; END IF;
    END;
    BEGIN
        PERFORM public.free_ai_accept('', true);
        RAISE EXCEPTION 'empty consent accepted abroad';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%invalid_consent%' THEN RAISE; END IF;
    END;
    BEGIN
        PERFORM public.create_account('00112233445566778899aabbccddeeff', 'kc', 'v1', 1700000000000, false);
        RAISE EXCEPTION 'create adult false accepted abroad';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%adult_required%' THEN RAISE; END IF;
    END;
    BEGIN
        PERFORM public.create_account('zz', 'kc', 'v1', 1700000000000, true);
        RAISE EXCEPTION 'invalid salt accepted abroad';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%invalid_salt%' THEN RAISE; END IF;
    END;
    BEGIN
        PERFORM public.create_account('00112233445566778899aabbccddeeff', '', 'v1', 1700000000000, true);
        RAISE EXCEPTION 'empty key_check accepted abroad';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%invalid_key_check%' THEN RAISE; END IF;
    END;
    BEGIN
        PERFORM public.create_account('00112233445566778899aabbccddeeff', 'kc', '', 1700000000000, true);
        RAISE EXCEPTION 'empty consent version accepted abroad';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%invalid_consent%' THEN RAISE; END IF;
    END;
    BEGIN
        PERFORM public.create_account('00112233445566778899aabbccddeeff', 'kc', 'v1', 0, true);
        RAISE EXCEPTION 'zero consent time accepted abroad';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%invalid_consent%' THEN RAISE; END IF;
    END;
END $$;
RESET ROLE;

DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = 'd7777777-7777-7777-7777-777777777777';
    IF v_count <> 1 THEN RAISE EXCEPTION 'validation failures deleted auth user'; END IF;
END $$;

-- create_account rejects a fresh orphan, keeps auth user when free_ai row exists.
SET ROLE authenticated;
DO $$
DECLARE
    v_result jsonb;
BEGIN
    PERFORM set_config('request.jwt.claim.sub', 'd7777777-7777-7777-7777-777777777777', false);
    PERFORM set_config('request.jwt.claims', '{"sub":"d7777777-7777-7777-7777-777777777777","role":"authenticated"}', false);
    PERFORM set_config('request.headers', '{"cf-ipcountry":"US"}', false);
    v_result := public.create_account('00112233445566778899aabbccddeeff', 'kc', 'v1', 1700000000000, true);
    IF v_result IS DISTINCT FROM jsonb_build_object('created', false, 'reason', 'region') THEN
        RAISE EXCEPTION 'fresh create abroad wrong: %', v_result;
    END IF;

    PERFORM set_config('request.jwt.claim.sub', 'd2222222-2222-2222-2222-222222222222', false);
    PERFORM set_config('request.jwt.claims', '{"sub":"d2222222-2222-2222-2222-222222222222","role":"authenticated"}', false);
    v_result := public.create_account('00112233445566778899aabbccddeeff', 'kc', 'v1', 1700000000000, true);
    IF v_result IS DISTINCT FROM jsonb_build_object('created', false, 'reason', 'region') THEN
        RAISE EXCEPTION 'create with free_ai row wrong: %', v_result;
    END IF;

    PERFORM set_config('request.jwt.claim.sub', 'd2222222-2222-2222-2222-222222222223', false);
    PERFORM set_config('request.jwt.claims', '{"sub":"d2222222-2222-2222-2222-222222222223","role":"authenticated"}', false);
    v_result := public.create_account('00112233445566778899aabbccddeeff', 'kc', 'v1', 1700000000000, true);
    IF v_result IS DISTINCT FROM jsonb_build_object('created', false) THEN
        RAISE EXCEPTION 'create for existing account abroad should keep old result: %', v_result;
    END IF;
END $$;
RESET ROLE;

DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = 'd7777777-7777-7777-7777-777777777777';
    IF v_count <> 0 THEN RAISE EXCEPTION 'create region rejection left orphan auth user'; END IF;
    SELECT count(*) INTO v_count FROM public.accounts
    WHERE user_id = 'd7777777-7777-7777-7777-777777777777';
    IF v_count <> 0 THEN RAISE EXCEPTION 'create region rejection wrote account'; END IF;
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = 'd2222222-2222-2222-2222-222222222222';
    IF v_count <> 1 THEN RAISE EXCEPTION 'create deleted auth user with free_ai row'; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_users
    WHERE user_id = 'd2222222-2222-2222-2222-222222222222';
    IF v_count <> 1 THEN RAISE EXCEPTION 'create deleted free_ai row'; END IF;
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = 'd2222222-2222-2222-2222-222222222223';
    IF v_count <> 1 THEN RAISE EXCEPTION 'create deleted existing account auth user'; END IF;
    SELECT count(*) INTO v_count FROM public.accounts
    WHERE user_id = 'd2222222-2222-2222-2222-222222222223';
    IF v_count <> 1 THEN RAISE EXCEPTION 'create deleted existing account row'; END IF;
END $$;

-- Existing cloud account holder abroad: free_ai_accept rejects without deleting,
-- and sync/read/write/forget still work from any country.
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', 'd1111111-1111-1111-1111-111111111111', false),
       set_config('request.jwt.claims', '{"sub":"d1111111-1111-1111-1111-111111111111","role":"authenticated"}', false),
       set_config('request.headers', '{"cf-ipcountry":"DE"}', false);
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_accept('v1', true);
    IF v_result IS DISTINCT FROM jsonb_build_object('accepted', false, 'reason', 'region') THEN
        RAISE EXCEPTION 'account holder accept abroad wrong: %', v_result;
    END IF;
    IF (public.get_account()->>'key_check') <> 'kc-s47-account' THEN
        RAISE EXCEPTION 'get_account blocked abroad: %', public.get_account();
    END IF;
    v_result := public.push_records(
        '[{"record_id":"rec-s47-abroad","base_seq":0,"edited_at_ms":1000,"device_id":"dev-s47","deleted":false,"schema_version":1,"payload":"cipher-abroad"}]'::jsonb
    );
    IF jsonb_array_length(v_result->'applied') <> 1 THEN
        RAISE EXCEPTION 'push_records blocked abroad: %', v_result;
    END IF;
    v_result := public.pull_records(0, 100);
    IF jsonb_array_length(v_result) <> 1 OR (v_result->0->>'record_id') <> 'rec-s47-abroad' THEN
        RAISE EXCEPTION 'pull_records blocked abroad: %', v_result;
    END IF;
    v_result := public.free_ai_forget();
    IF (v_result->>'forgotten')::boolean IS NOT TRUE
        OR (v_result->>'user_deleted')::boolean IS NOT FALSE THEN
        RAISE EXCEPTION 'free_ai_forget abroad with account wrong: %', v_result;
    END IF;
END $$;
RESET ROLE;

DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = 'd1111111-1111-1111-1111-111111111111';
    IF v_count <> 1 THEN RAISE EXCEPTION 'abroad flow deleted account holder auth user'; END IF;
    SELECT count(*) INTO v_count FROM public.accounts
    WHERE user_id = 'd1111111-1111-1111-1111-111111111111';
    IF v_count <> 1 THEN RAISE EXCEPTION 'abroad flow deleted account holder row'; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_users
    WHERE user_id = 'd1111111-1111-1111-1111-111111111111';
    IF v_count <> 0 THEN RAISE EXCEPTION 'rejected accept wrote free_ai row for account holder'; END IF;
END $$;

-- Existing free_ai user abroad: accept rejection does not update or delete.
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', 'd3333333-3333-3333-3333-333333333333', false),
       set_config('request.jwt.claims', '{"sub":"d3333333-3333-3333-3333-333333333333","role":"authenticated"}', false),
       set_config('request.headers', '{"cf-ipcountry":"US"}', false);
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_accept('v9', true);
    IF v_result IS DISTINCT FROM jsonb_build_object('accepted', false, 'reason', 'region') THEN
        RAISE EXCEPTION 'existing free_ai accept abroad wrong: %', v_result;
    END IF;
END $$;
RESET ROLE;
DO $$
DECLARE
    v_row public.free_ai_users%rowtype;
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = 'd3333333-3333-3333-3333-333333333333';
    IF v_count <> 1 THEN RAISE EXCEPTION 'existing free_ai user was deleted'; END IF;
    SELECT * INTO v_row FROM public.free_ai_users
    WHERE user_id = 'd3333333-3333-3333-3333-333333333333';
    IF v_row.consent_version <> 'v0' THEN
        RAISE EXCEPTION 'rejected accept updated consent version: %', v_row;
    END IF;
END $$;

-- free_ai_forget and delete_account still work from a rejected country.
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', 'd4444444-4444-4444-4444-444444444444', false),
       set_config('request.jwt.claims', '{"sub":"d4444444-4444-4444-4444-444444444444","role":"authenticated"}', false),
       set_config('request.headers', '{"cf-ipcountry":"DE"}', false);
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.free_ai_forget();
    IF (v_result->>'forgotten')::boolean IS NOT TRUE
        OR (v_result->>'user_deleted')::boolean IS NOT TRUE THEN
        RAISE EXCEPTION 'free_ai_forget abroad wrong: %', v_result;
    END IF;
END $$;

SELECT set_config('request.jwt.claim.sub', 'd5555555-5555-5555-5555-555555555555', false),
       set_config('request.jwt.claims', '{"sub":"d5555555-5555-5555-5555-555555555555","role":"authenticated"}', false);
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.delete_account();
    IF (v_result->>'deleted')::boolean IS NOT TRUE THEN
        RAISE EXCEPTION 'delete_account abroad wrong: %', v_result;
    END IF;
END $$;
RESET ROLE;
DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id IN ('d4444444-4444-4444-4444-444444444444', 'd5555555-5555-5555-5555-555555555555');
    IF v_count <> 0 THEN RAISE EXCEPTION 'abroad forget/delete left auth users'; END IF;
    SELECT count(*) INTO v_count FROM public.accounts
    WHERE user_id = 'd5555555-5555-5555-5555-555555555555';
    IF v_count <> 0 THEN RAISE EXCEPTION 'delete_account abroad left account'; END IF;
    SELECT count(*) INTO v_count FROM public.records
    WHERE user_id = 'd5555555-5555-5555-5555-555555555555';
    IF v_count <> 0 THEN RAISE EXCEPTION 'delete_account abroad left records'; END IF;
END $$;

-- CO keeps today's success behavior for create_account and free_ai_accept.
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', 'd6666666-6666-6666-6666-666666666666', false),
       set_config('request.jwt.claims', '{"sub":"d6666666-6666-6666-6666-666666666666","role":"authenticated"}', false),
       set_config('request.headers', '{"cf-ipcountry":"CO"}', false);
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.create_account('00112233445566778899aabbccddeeff', 'kc-s47-co', 'v1', 1700000000000, true);
    IF v_result IS DISTINCT FROM jsonb_build_object('created', true) THEN
        RAISE EXCEPTION 'CO create_account failed: %', v_result;
    END IF;
    v_result := public.free_ai_accept('v1', true);
    IF (v_result->>'accepted')::boolean IS NOT TRUE THEN
        RAISE EXCEPTION 'CO free_ai_accept failed: %', v_result;
    END IF;
END $$;
RESET ROLE;
DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM public.accounts
    WHERE user_id = 'd6666666-6666-6666-6666-666666666666';
    IF v_count <> 1 THEN RAISE EXCEPTION 'CO create_account did not write row'; END IF;
    SELECT count(*) INTO v_count FROM public.free_ai_users
    WHERE user_id = 'd6666666-6666-6666-6666-666666666666'
      AND consent_version = 'v1';
    IF v_count <> 1 THEN RAISE EXCEPTION 'CO free_ai_accept did not update row'; END IF;
END $$;

DELETE FROM auth.users
WHERE id IN (
    'd1111111-1111-1111-1111-111111111111',
    'd2222222-2222-2222-2222-222222222221',
    'd2222222-2222-2222-2222-222222222222',
    'd2222222-2222-2222-2222-222222222223',
    'd3333333-3333-3333-3333-333333333333',
    'd6666666-6666-6666-6666-666666666666'
);

\echo 'S47 region SQL tests passed'
