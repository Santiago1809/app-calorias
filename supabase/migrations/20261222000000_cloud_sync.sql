-- S41 cloud sync schema: accounts, encrypted records, RPC-only writes and RLS.
-- Limits (documented in docs/cloud-sync.md):
--   max 100 records per push_records call
--   max 1 MiB envelope per record
--   max 20 000 rows and 64 MiB of envelope bytes per user
--   schema_version accepted 1..=1000; records with a newer version are kept
--   future edited_at_ms is clamped to server time + 5 minutes

create table if not exists public.accounts (
    user_id uuid primary key references auth.users(id) on delete cascade,
    kdf_salt bytea not null check (octet_length(kdf_salt) = 16),
    key_check text not null check (char_length(key_check) between 1 and 4096),
    last_seq bigint not null default 0 check (last_seq >= 0),
    consent_version text not null check (char_length(consent_version) between 1 and 64),
    consent_at timestamptz not null,
    adult_confirmed boolean not null check (adult_confirmed is true),
    created_at timestamptz not null default now()
);

create table if not exists public.records (
    user_id uuid not null references public.accounts(user_id) on delete cascade,
    record_id text not null check (
        char_length(record_id) between 1 and 128
        and record_id !~ '[[:cntrl:]]'
    ),
    seq bigint not null check (seq > 0),
    edited_at_ms bigint not null check (edited_at_ms >= 0),
    device_id text not null check (
        char_length(device_id) between 1 and 128
        and device_id !~ '[[:cntrl:]]'
    ),
    deleted boolean not null default false,
    schema_version integer not null check (schema_version between 1 and 1000),
    payload text,
    primary key (user_id, record_id),
    constraint records_seq_unique unique (user_id, seq),
    constraint records_payload_check check (
        (deleted is true and payload is null)
        or (
            deleted is false
            and payload is not null
            and octet_length(payload) between 1 and 1048576
        )
    )
);

create index if not exists records_user_seq_idx on public.records (user_id, seq);

alter table public.accounts enable row level security;
alter table public.accounts force row level security;
alter table public.records enable row level security;
alter table public.records force row level security;

drop policy if exists accounts_select_own on public.accounts;
create policy accounts_select_own on public.accounts
    for select to authenticated
    using (auth.uid() = user_id);

drop policy if exists records_select_own on public.records;
create policy records_select_own on public.records
    for select to authenticated
    using (auth.uid() = user_id);

-- Read account salt/key-check metadata for the authenticated caller.
create or replace function public.get_account()
returns jsonb
language sql
stable
security definer
set search_path = ''
as $$
    select jsonb_build_object(
        'kdf_salt', encode(kdf_salt, 'hex'),
        'key_check', key_check,
        'last_seq', last_seq
    )
    from public.accounts
    where user_id = auth.uid()
$$;

-- Create the caller's account once. The client salt is 16 bytes hex-encoded.
create or replace function public.create_account(
    p_kdf_salt text,
    p_key_check text,
    p_consent_version text,
    p_consent_at bigint,
    p_adult_confirmed boolean
)
returns jsonb
language plpgsql
security definer
set search_path = ''
as $$
declare
    v_uid uuid := auth.uid();
    v_rows integer := 0;
begin
    if v_uid is null then
        raise exception 'unauthorized' using errcode = '28000';
    end if;
    if p_adult_confirmed is not true then
        raise exception 'adult_required';
    end if;
    if p_kdf_salt is null or p_kdf_salt !~ '^[0-9a-f]{32}$' then
        raise exception 'invalid_salt';
    end if;
    if p_key_check is null or char_length(p_key_check) not between 1 and 4096 then
        raise exception 'invalid_key_check';
    end if;
    if p_consent_version is null
        or char_length(trim(p_consent_version)) not between 1 and 64 then
        raise exception 'invalid_consent';
    end if;
    if p_consent_at is null or p_consent_at <= 0 then
        raise exception 'invalid_consent';
    end if;
    insert into public.accounts (
        user_id, kdf_salt, key_check, last_seq,
        consent_version, consent_at, adult_confirmed
    ) values (
        v_uid,
        decode(p_kdf_salt, 'hex'),
        p_key_check,
        0,
        trim(p_consent_version),
        to_timestamp(p_consent_at / 1000.0),
        true
    )
    on conflict (user_id) do nothing;
    get diagnostics v_rows = row_count;
    return jsonb_build_object('created', v_rows = 1);
end;
$$;

-- Atomic batch push. Locks the caller's account row so per-user sequences are
-- committed in order with no visible gaps. Stale base_seq returns a conflict
-- with the stored version; identical retries are idempotent.
create or replace function public.push_records(p_records jsonb)
returns jsonb
language plpgsql
security definer
set search_path = ''
as $$
declare
    v_uid uuid := auth.uid();
    v_account public.accounts%rowtype;
    v_item jsonb;
    v_count integer;
    v_dup_count integer;
    v_record_id text;
    v_base_seq bigint;
    v_edited_at bigint;
    v_device_id text;
    v_deleted boolean;
    v_schema integer;
    v_payload text;
    v_stored public.records%rowtype;
    v_has_stored boolean;
    v_next bigint;
    v_rows bigint;
    v_bytes bigint;
    v_new_bytes integer;
    v_old_bytes integer;
    v_applied jsonb := '[]'::jsonb;
    v_conflicts jsonb := '[]'::jsonb;
    v_server_now bigint := floor(extract(epoch from now()) * 1000)::bigint;
begin
    if v_uid is null then
        raise exception 'unauthorized' using errcode = '28000';
    end if;
    if p_records is null or jsonb_typeof(p_records) <> 'array' then
        raise exception 'invalid_batch';
    end if;
    v_count := jsonb_array_length(p_records);
    if v_count > 100 then
        raise exception 'batch_too_large';
    end if;
    select * into v_account
    from public.accounts
    where user_id = v_uid
    for update;
    if not found then
        raise exception 'account_missing';
    end if;
    if v_count = 0 then
        return jsonb_build_object(
            'applied', '[]'::jsonb,
            'conflicts', '[]'::jsonb,
            'last_seq', v_account.last_seq
        );
    end if;
    select count(distinct value->>'record_id') into v_dup_count
    from jsonb_array_elements(p_records);
    if v_dup_count <> v_count then
        raise exception 'duplicate_record_id';
    end if;
    select count(*), coalesce(sum(octet_length(payload)), 0)
        into v_rows, v_bytes
    from public.records
    where user_id = v_uid;
    v_next := v_account.last_seq;

    for v_item in select value from jsonb_array_elements(p_records)
    loop
        if jsonb_typeof(v_item) <> 'object' then
            raise exception 'invalid_record';
        end if;
        v_record_id := v_item->>'record_id';
        if v_record_id is null
            or char_length(v_record_id) not between 1 and 128
            or v_record_id ~ '[[:cntrl:]]' then
            raise exception 'invalid_record_id';
        end if;
        if v_item ? 'base_seq'
            and jsonb_typeof(v_item->'base_seq') not in ('number', 'null') then
            raise exception 'invalid_base_seq';
        end if;
        v_base_seq := coalesce((v_item->>'base_seq')::bigint, 0);
        if v_base_seq < 0 then
            raise exception 'invalid_base_seq';
        end if;
        if jsonb_typeof(v_item->'edited_at_ms') is distinct from 'number' then
            raise exception 'invalid_edited_at';
        end if;
        v_edited_at := (v_item->>'edited_at_ms')::bigint;
        if v_edited_at < 0 then
            raise exception 'invalid_edited_at';
        end if;
        v_edited_at := least(v_edited_at, v_server_now + 300000);
        v_device_id := v_item->>'device_id';
        if v_device_id is null
            or char_length(v_device_id) not between 1 and 128
            or v_device_id ~ '[[:cntrl:]]' then
            raise exception 'invalid_device_id';
        end if;
        if jsonb_typeof(v_item->'deleted') is distinct from 'boolean' then
            raise exception 'invalid_deleted';
        end if;
        v_deleted := (v_item->>'deleted')::boolean;
        if jsonb_typeof(v_item->'schema_version') is distinct from 'number' then
            raise exception 'invalid_schema_version';
        end if;
        v_schema := (v_item->>'schema_version')::integer;
        if v_schema < 1 then
            raise exception 'schema_too_old';
        elsif v_schema > 1000 then
            raise exception 'schema_too_new';
        end if;
        if v_deleted then
            if v_item ? 'payload'
                and jsonb_typeof(v_item->'payload') <> 'null' then
                raise exception 'invalid_payload';
            end if;
            v_payload := null;
        else
            if jsonb_typeof(v_item->'payload') is distinct from 'string' then
                raise exception 'invalid_payload';
            end if;
            v_payload := v_item->>'payload';
            if char_length(v_payload) not between 1 and 1048576 then
                raise exception 'invalid_payload';
            end if;
        end if;

        select * into v_stored
        from public.records
        where user_id = v_uid and record_id = v_record_id;
        v_has_stored := found;

        if v_has_stored then
            if v_stored.device_id = v_device_id
                and v_stored.deleted = v_deleted
                and v_stored.schema_version = v_schema
                and v_stored.payload is not distinct from v_payload then
                v_applied := v_applied || jsonb_build_array(jsonb_build_object(
                    'record_id', v_record_id,
                    'seq', v_stored.seq,
                    'edited_at_ms', v_stored.edited_at_ms
                ));
                continue;
            end if;
            if v_base_seq <> v_stored.seq then
                v_conflicts := v_conflicts || jsonb_build_array(jsonb_build_object(
                    'record_id', v_record_id,
                    'stored', jsonb_build_object(
                        'record_id', v_stored.record_id,
                        'seq', v_stored.seq,
                        'edited_at_ms', v_stored.edited_at_ms,
                        'device_id', v_stored.device_id,
                        'deleted', v_stored.deleted,
                        'schema_version', v_stored.schema_version,
                        'payload', v_stored.payload
                    )
                ));
                continue;
            end if;
            v_new_bytes := case when v_deleted then 0 else octet_length(v_payload) end;
            v_old_bytes := case when v_stored.deleted then 0 else octet_length(v_stored.payload) end;
            if v_bytes - v_old_bytes + v_new_bytes > 67108864 then
                raise exception 'quota_bytes';
            end if;
            v_bytes := v_bytes - v_old_bytes + v_new_bytes;
            v_next := v_next + 1;
            update public.records
            set seq = v_next,
                edited_at_ms = v_edited_at,
                device_id = v_device_id,
                deleted = v_deleted,
                schema_version = v_schema,
                payload = v_payload
            where user_id = v_uid and record_id = v_record_id;
            v_applied := v_applied || jsonb_build_array(jsonb_build_object(
                'record_id', v_record_id,
                'seq', v_next,
                'edited_at_ms', v_edited_at
            ));
        else
            if v_base_seq <> 0 then
                v_conflicts := v_conflicts || jsonb_build_array(jsonb_build_object(
                    'record_id', v_record_id,
                    'stored', null
                ));
                continue;
            end if;
            v_new_bytes := case when v_deleted then 0 else octet_length(v_payload) end;
            if v_rows + 1 > 20000 then
                raise exception 'quota_rows';
            end if;
            if v_bytes + v_new_bytes > 67108864 then
                raise exception 'quota_bytes';
            end if;
            v_next := v_next + 1;
            insert into public.records (
                user_id, record_id, seq, edited_at_ms,
                device_id, deleted, schema_version, payload
            ) values (
                v_uid, v_record_id, v_next, v_edited_at,
                v_device_id, v_deleted, v_schema, v_payload
            );
            v_rows := v_rows + 1;
            v_bytes := v_bytes + v_new_bytes;
            v_applied := v_applied || jsonb_build_array(jsonb_build_object(
                'record_id', v_record_id,
                'seq', v_next,
                'edited_at_ms', v_edited_at
            ));
        end if;
    end loop;

    update public.accounts set last_seq = v_next where user_id = v_uid;
    return jsonb_build_object(
        'applied', v_applied,
        'conflicts', v_conflicts,
        'last_seq', v_next
    );
end;
$$;

-- Ordered page of records strictly after p_after_seq.
create or replace function public.pull_records(p_after_seq bigint, p_limit integer)
returns jsonb
language sql
stable
security definer
set search_path = ''
as $$
    select coalesce(
        jsonb_agg(jsonb_build_object(
            'record_id', record_id,
            'seq', seq,
            'edited_at_ms', edited_at_ms,
            'device_id', device_id,
            'deleted', deleted,
            'schema_version', schema_version,
            'payload', payload
        ) order by seq),
        '[]'::jsonb
    )
    from (
        select record_id, seq, edited_at_ms, device_id, deleted, schema_version, payload
        from public.records
        where user_id = auth.uid()
          and seq > greatest(coalesce(p_after_seq, 0), 0)
        order by seq asc
        limit least(greatest(coalesce(p_limit, 200), 1), 500)
    ) page
$$;

-- Deletes the auth user; accounts and records cascade. Local device data is untouched.
create or replace function public.delete_account()
returns jsonb
language plpgsql
security definer
set search_path = ''
as $$
declare
    v_uid uuid := auth.uid();
begin
    if v_uid is null then
        raise exception 'unauthorized' using errcode = '28000';
    end if;
    delete from auth.users where id = v_uid;
    return jsonb_build_object('deleted', true);
end;
$$;

-- Explicit grants: only authenticated may read its own rows and call RPCs.
revoke all on schema public from anon;
revoke all on table public.accounts from public, anon, authenticated;
revoke all on table public.records from public, anon, authenticated;
revoke all on function public.get_account() from public, anon;
revoke all on function public.create_account(text, text, text, bigint, boolean) from public, anon;
revoke all on function public.push_records(jsonb) from public, anon;
revoke all on function public.pull_records(bigint, integer) from public, anon;
revoke all on function public.delete_account() from public, anon;

grant usage on schema public to authenticated;
grant select on table public.accounts to authenticated;
grant select on table public.records to authenticated;
grant execute on function public.get_account() to authenticated;
grant execute on function public.create_account(text, text, text, bigint, boolean) to authenticated;
grant execute on function public.push_records(jsonb) to authenticated;
grant execute on function public.pull_records(bigint, integer) to authenticated;
grant execute on function public.delete_account() to authenticated;
