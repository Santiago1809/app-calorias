\set ON_ERROR_STOP on

-- Fixed test users (local stack only).
DELETE FROM auth.users
WHERE id IN (
    '11111111-1111-1111-1111-111111111111',
    '22222222-2222-2222-2222-222222222222',
    '33333333-3333-3333-3333-333333333333',
    '44444444-4444-4444-4444-444444444444'
);

INSERT INTO auth.users (
    instance_id, id, aud, role, email, encrypted_password,
    email_confirmed_at, raw_app_meta_data, raw_user_meta_data, created_at, updated_at
) VALUES
    ('00000000-0000-0000-0000-000000000000', '11111111-1111-1111-1111-111111111111',
     'authenticated', 'authenticated', 'a@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', '22222222-2222-2222-2222-222222222222',
     'authenticated', 'authenticated', 'b@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', '33333333-3333-3333-3333-333333333333',
     'authenticated', 'authenticated', 'c@example.test', 'x', now(), '{}', '{}', now(), now()),
    ('00000000-0000-0000-0000-000000000000', '44444444-4444-4444-4444-444444444444',
     'authenticated', 'authenticated', 'd@example.test', 'x', now(), '{}', '{}', now(), now());

-- S47: local tests run as a Colombian request unless a case changes it.
SELECT set_config('request.headers', '{"cf-ipcountry":"CO"}', false);

-- RLS must be enabled and forced on both tables.
DO $$
DECLARE
    v_rls boolean;
    v_force boolean;
BEGIN
    SELECT relrowsecurity, relforcerowsecurity INTO v_rls, v_force
    FROM pg_class WHERE oid = 'public.accounts'::regclass;
    IF v_rls IS NOT TRUE OR v_force IS NOT TRUE THEN
        RAISE EXCEPTION 'accounts RLS/force not enabled';
    END IF;
    SELECT relrowsecurity, relforcerowsecurity INTO v_rls, v_force
    FROM pg_class WHERE oid = 'public.records'::regclass;
    IF v_rls IS NOT TRUE OR v_force IS NOT TRUE THEN
        RAISE EXCEPTION 'records RLS/force not enabled';
    END IF;
END $$;

-- Anon gets nothing: no schema/table access, no function access.
SET ROLE anon;
DO $$
DECLARE
    v_blocked boolean;
BEGIN
    v_blocked := false;
    BEGIN
        PERFORM count(*) FROM public.accounts;
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'anon read accounts'; END IF;

    v_blocked := false;
    BEGIN
        PERFORM count(*) FROM public.records;
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'anon read records'; END IF;

    v_blocked := false;
    BEGIN
        PERFORM public.get_account();
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'anon executed get_account'; END IF;

    v_blocked := false;
    BEGIN
        PERFORM public.push_records('[]'::jsonb);
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'anon executed push_records'; END IF;
END $$;
RESET ROLE;

-- Accounts for A and B.
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', '11111111-1111-1111-1111-111111111111', false),
       set_config('request.jwt.claims', '{"sub":"11111111-1111-1111-1111-111111111111","role":"authenticated"}', false);

DO $$
DECLARE
    v_result jsonb;
    v_blocked boolean;
BEGIN
    -- Adult confirmation must be true.
    BEGIN
        PERFORM public.create_account(
            '00112233445566778899aabbccddeeff', 'key-check-a', 'v1', 1700000000000, false
        );
        RAISE EXCEPTION 'adult false accepted';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%adult_required%' THEN RAISE; END IF;
    END;
    v_result := public.create_account(
        '00112233445566778899aabbccddeeff', 'key-check-a', 'v1', 1700000000000, true
    );
    IF (v_result->>'created')::boolean IS NOT TRUE THEN
        RAISE EXCEPTION 'A account was not created';
    END IF;
    v_result := public.create_account(
        '00112233445566778899aabbccddeeff', 'key-check-a', 'v1', 1700000000000, true
    );
    IF (v_result->>'created')::boolean IS NOT FALSE THEN
        RAISE EXCEPTION 'duplicate create_account should return created=false';
    END IF;
    -- No direct writes on tables from the client.
    v_blocked := false;
    BEGIN
        INSERT INTO public.records (user_id, record_id, seq, edited_at_ms, device_id, deleted, schema_version, payload)
        VALUES ('11111111-1111-1111-1111-111111111111', 'x', 1, 1, 'd', false, 1, 'p');
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'authenticated inserted records directly'; END IF;

    v_blocked := false;
    BEGIN
        UPDATE public.accounts SET last_seq = 999 WHERE user_id = '11111111-1111-1111-1111-111111111111';
    EXCEPTION WHEN insufficient_privilege THEN
        v_blocked := true;
    END;
    IF NOT v_blocked THEN RAISE EXCEPTION 'authenticated updated accounts directly'; END IF;
END $$;

SELECT set_config('request.jwt.claim.sub', '22222222-2222-2222-2222-222222222222', false),
       set_config('request.jwt.claims', '{"sub":"22222222-2222-2222-2222-222222222222","role":"authenticated"}', false);
SELECT public.create_account(
    'ffeeddccbbaa99887766554433221100', 'key-check-b', 'v1', 1700000000000, true
);

-- B pushes its own record first.
SELECT public.push_records(
    '[{"record_id":"rec-b1","base_seq":0,"edited_at_ms":1000,"device_id":"dev-b","deleted":false,"schema_version":1,"payload":"cipher-b1"}]'::jsonb
);

-- A pushes, tests conflicts, idempotency, tombstones and pagination.
SELECT set_config('request.jwt.claim.sub', '11111111-1111-1111-1111-111111111111', false),
       set_config('request.jwt.claims', '{"sub":"11111111-1111-1111-1111-111111111111","role":"authenticated"}', false);
DO $$
DECLARE
    v_result jsonb;
    v_count bigint;
    v_seq bigint;
    v_payload text;
BEGIN
    v_result := public.push_records(
        '[{"record_id":"rec-a1","base_seq":0,"edited_at_ms":1000,"device_id":"dev-a","deleted":false,"schema_version":1,"payload":"cipher-a1"}]'::jsonb
    );
    IF (v_result->'applied'->0->>'seq')::bigint <> 1 THEN
        RAISE EXCEPTION 'first push seq should be 1: %', v_result;
    END IF;

    -- Stale base_seq is a conflict with the stored version, no write.
    v_result := public.push_records(
        '[{"record_id":"rec-a1","base_seq":0,"edited_at_ms":2000,"device_id":"dev-a","deleted":false,"schema_version":1,"payload":"cipher-conflict"}]'::jsonb
    );
    IF jsonb_array_length(v_result->'conflicts') <> 1 THEN
        RAISE EXCEPTION 'stale base_seq did not conflict: %', v_result;
    END IF;
    IF v_result->'conflicts'->0->'stored'->>'payload' <> 'cipher-a1'
        OR (v_result->'conflicts'->0->'stored'->>'seq')::bigint <> 1 THEN
        RAISE EXCEPTION 'conflict did not return stored version: %', v_result;
    END IF;

    -- Same batch retried after lost answer is idempotent.
    v_result := public.push_records(
        '[{"record_id":"rec-a1","base_seq":0,"edited_at_ms":1000,"device_id":"dev-a","deleted":false,"schema_version":1,"payload":"cipher-a1"}]'::jsonb
    );
    IF jsonb_array_length(v_result->'applied') <> 1
        OR (v_result->'applied'->0->>'seq')::bigint <> 1
        OR jsonb_array_length(v_result->'conflicts') <> 0 THEN
        RAISE EXCEPTION 'retry was not idempotent: %', v_result;
    END IF;
    SELECT last_seq INTO v_seq FROM public.accounts
    WHERE user_id = '11111111-1111-1111-1111-111111111111';

    -- Normal update with the right base_seq.
    v_result := public.push_records(
        '[{"record_id":"rec-a1","base_seq":1,"edited_at_ms":3000,"device_id":"dev-a","deleted":false,"schema_version":1,"payload":"cipher-a1-v2"}]'::jsonb
    );
    IF (v_result->'applied'->0->>'seq')::bigint <> 2 THEN
        RAISE EXCEPTION 'update should get seq 2: %', v_result;
    END IF;
    SELECT payload INTO v_payload FROM public.records
    WHERE user_id = '11111111-1111-1111-1111-111111111111' AND record_id = 'rec-a1';
    IF v_payload <> 'cipher-a1-v2' THEN RAISE EXCEPTION 'update not stored'; END IF;

    -- Tombstone: payload must be null when deleted.
    BEGIN
        PERFORM public.push_records(
            '[{"record_id":"rec-a1","base_seq":2,"edited_at_ms":4000,"device_id":"dev-a","deleted":true,"schema_version":1,"payload":"not-null"}]'::jsonb
        );
        RAISE EXCEPTION 'deleted with payload accepted';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%invalid_payload%' THEN RAISE; END IF;
    END;
    v_result := public.push_records(
        '[{"record_id":"rec-a1","base_seq":2,"edited_at_ms":4000,"device_id":"dev-a","deleted":true,"schema_version":1,"payload":null}]'::jsonb
    );
    IF (v_result->'applied'->0->>'seq')::bigint <> 3 THEN
        RAISE EXCEPTION 'tombstone should get seq 3: %', v_result;
    END IF;

    -- Batch limit and schema bounds are rejected.
    BEGIN
        PERFORM public.push_records('{}'::jsonb);
        RAISE EXCEPTION 'invalid batch accepted';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%invalid_batch%' THEN RAISE; END IF;
    END;
    BEGIN
        PERFORM public.push_records(
            (SELECT jsonb_agg(jsonb_build_object(
                'record_id', 'batch-' || g,
                'base_seq', 0,
                'edited_at_ms', 1,
                'device_id', 'dev-a',
                'deleted', false,
                'schema_version', 1,
                'payload', 'x'
            )) FROM generate_series(1, 101) g)
        );
        RAISE EXCEPTION 'oversized batch accepted';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%batch_too_large%' THEN RAISE; END IF;
    END;
    BEGIN
        PERFORM public.push_records(
            '[{"record_id":"rec-old","base_seq":0,"edited_at_ms":1,"device_id":"d","deleted":false,"schema_version":0,"payload":"x"}]'::jsonb
        );
        RAISE EXCEPTION 'schema 0 accepted';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%schema_too_old%' THEN RAISE; END IF;
    END;
    BEGIN
        PERFORM public.push_records(
            '[{"record_id":"rec-new","base_seq":0,"edited_at_ms":1,"device_id":"d","deleted":false,"schema_version":1001,"payload":"x"}]'::jsonb
        );
        RAISE EXCEPTION 'schema 1001 accepted';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%schema_too_new%' THEN RAISE; END IF;
    END;

    -- Pagination/order after_seq.
    PERFORM public.push_records(
        '[{"record_id":"rec-a2","base_seq":0,"edited_at_ms":5000,"device_id":"dev-a","deleted":false,"schema_version":1,"payload":"cipher-a2"},
          {"record_id":"rec-a3","base_seq":0,"edited_at_ms":6000,"device_id":"dev-a","deleted":false,"schema_version":1,"payload":"cipher-a3"}]'::jsonb
    );
    v_result := public.pull_records(0, 2);
    IF jsonb_array_length(v_result) <> 2
        OR (v_result->0->>'seq')::bigint <> 3
        OR (v_result->1->>'seq')::bigint <> 4 THEN
        RAISE EXCEPTION 'pull page 1 wrong: %', v_result;
    END IF;
    v_result := public.pull_records(4, 10);
    IF jsonb_array_length(v_result) <> 1
        OR (v_result->0->>'record_id') <> 'rec-a3'
        OR (v_result->0->>'seq')::bigint <> 5 THEN
        RAISE EXCEPTION 'pull page 2 wrong: %', v_result;
    END IF;

    -- A only sees A rows in tables and pulls, never B's.
    SELECT count(*) INTO v_count FROM public.records;
    IF v_count <> 3 THEN RAISE EXCEPTION 'A saw % records', v_count; END IF;
    SELECT count(*) INTO v_count FROM public.records WHERE user_id = '22222222-2222-2222-2222-222222222222';
    IF v_count <> 0 THEN RAISE EXCEPTION 'A read B records'; END IF;
    SELECT count(*) INTO v_count FROM public.accounts WHERE user_id = '22222222-2222-2222-2222-222222222222';
    IF v_count <> 0 THEN RAISE EXCEPTION 'A read B account'; END IF;
    v_result := public.pull_records(0, 500);
    IF EXISTS (
        SELECT 1 FROM jsonb_array_elements(v_result) e
        WHERE e->>'record_id' = 'rec-b1'
    ) THEN
        RAISE EXCEPTION 'A pulled B record';
    END IF;
END $$;

-- B sees only its record.
SELECT set_config('request.jwt.claim.sub', '22222222-2222-2222-2222-222222222222', false),
       set_config('request.jwt.claims', '{"sub":"22222222-2222-2222-2222-222222222222","role":"authenticated"}', false);
DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM public.records;
    IF v_count <> 1 THEN RAISE EXCEPTION 'B saw % records', v_count; END IF;
    SELECT count(*) INTO v_count FROM public.accounts;
    IF v_count <> 1 THEN RAISE EXCEPTION 'B saw % accounts', v_count; END IF;
END $$;

RESET ROLE;

-- Quota tests for C (rows) and D (bytes), prepared by the superuser.
DO $$
DECLARE
    v_rows bigint;
    v_bytes bigint;
BEGIN
    INSERT INTO public.accounts (
        user_id, kdf_salt, key_check, last_seq, consent_version, consent_at, adult_confirmed
    ) VALUES
        ('33333333-3333-3333-3333-333333333333', decode('00112233445566778899aabbccddeeff','hex'), 'kc-c', 19999, 'v1', now(), true),
        ('44444444-4444-4444-4444-444444444444', decode('ffeeddccbbaa99887766554433221100','hex'), 'kc-d', 64, 'v1', now(), true);
    INSERT INTO public.records (user_id, record_id, seq, edited_at_ms, device_id, deleted, schema_version, payload)
    SELECT '33333333-3333-3333-3333-333333333333', 'c-' || g, g, 1, 'dev-c', false, 1, 'x'
    FROM generate_series(1, 19999) g;
    INSERT INTO public.records (user_id, record_id, seq, edited_at_ms, device_id, deleted, schema_version, payload)
    SELECT '44444444-4444-4444-4444-444444444444', 'd-' || g, g, 1, 'dev-d', false, 1, repeat('a', 1048576)
    FROM generate_series(1, 64) g;
    SELECT count(*) INTO v_rows FROM public.records WHERE user_id = '33333333-3333-3333-3333-333333333333';
    SELECT sum(octet_length(payload)) INTO v_bytes FROM public.records WHERE user_id = '44444444-4444-4444-4444-444444444444';
    IF v_rows <> 19999 OR v_bytes <> 67108864 THEN
        RAISE EXCEPTION 'quota fixture wrong: rows=%, bytes=%', v_rows, v_bytes;
    END IF;
END $$;

SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', '33333333-3333-3333-3333-333333333333', false),
       set_config('request.jwt.claims', '{"sub":"33333333-3333-3333-3333-333333333333","role":"authenticated"}', false);
DO $$
DECLARE
    v_result jsonb;
BEGIN
    v_result := public.push_records(
        '[{"record_id":"c-last","base_seq":0,"edited_at_ms":1,"device_id":"dev-c","deleted":false,"schema_version":1,"payload":"x"}]'::jsonb
    );
    IF (v_result->'applied'->0->>'seq')::bigint <> 20000 THEN
        RAISE EXCEPTION 'row quota boundary failed: %', v_result;
    END IF;
    BEGIN
        PERFORM public.push_records(
            '[{"record_id":"c-over","base_seq":0,"edited_at_ms":1,"device_id":"dev-c","deleted":false,"schema_version":1,"payload":"x"}]'::jsonb
        );
        RAISE EXCEPTION 'row quota not enforced';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%quota_rows%' THEN RAISE; END IF;
    END;
END $$;

SELECT set_config('request.jwt.claim.sub', '44444444-4444-4444-4444-444444444444', false),
       set_config('request.jwt.claims', '{"sub":"44444444-4444-4444-4444-444444444444","role":"authenticated"}', false);
DO $$
BEGIN
    BEGIN
        PERFORM public.push_records(
            '[{"record_id":"d-over","base_seq":0,"edited_at_ms":1,"device_id":"dev-d","deleted":false,"schema_version":1,"payload":"x"}]'::jsonb
        );
        RAISE EXCEPTION 'byte quota not enforced';
    EXCEPTION WHEN raise_exception THEN
        IF sqlerrm NOT LIKE '%quota_bytes%' THEN RAISE; END IF;
    END;
END $$;

RESET ROLE;

-- delete_account cascades for B and leaves A intact.
SET ROLE authenticated;
SELECT set_config('request.jwt.claim.sub', '22222222-2222-2222-2222-222222222222', false),
       set_config('request.jwt.claims', '{"sub":"22222222-2222-2222-2222-222222222222","role":"authenticated"}', false);
SELECT public.delete_account();
RESET ROLE;
DO $$
DECLARE
    v_count bigint;
BEGIN
    SELECT count(*) INTO v_count FROM auth.users
    WHERE id = '22222222-2222-2222-2222-222222222222';
    IF v_count <> 0 THEN RAISE EXCEPTION 'B auth user not deleted'; END IF;
    SELECT count(*) INTO v_count FROM public.accounts
    WHERE user_id = '22222222-2222-2222-2222-222222222222';
    IF v_count <> 0 THEN RAISE EXCEPTION 'B account not cascaded'; END IF;
    SELECT count(*) INTO v_count FROM public.records
    WHERE user_id = '22222222-2222-2222-2222-222222222222';
    IF v_count <> 0 THEN RAISE EXCEPTION 'B records not cascaded'; END IF;
    SELECT count(*) INTO v_count FROM public.records
    WHERE user_id = '11111111-1111-1111-1111-111111111111';
    IF v_count <> 3 THEN RAISE EXCEPTION 'A records were affected by B delete'; END IF;
    SELECT count(*) INTO v_count FROM public.accounts
    WHERE user_id = '11111111-1111-1111-1111-111111111111';
    IF v_count <> 1 THEN RAISE EXCEPTION 'A account was affected by B delete'; END IF;
END $$;

\echo 'SQL tests passed'
