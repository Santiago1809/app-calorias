-- S47 Colombia only: account creation and free-AI consent are restricted to
-- requests whose Cloudflare country header is CO. Existing cloud account
-- holders keep access from any country; sync/delete/forget RPCs are untouched.

-- Private header helper: only cf-ipcountry counts. Missing, empty or malformed
-- headers are treated as not Colombia.
create or replace function public.soma_is_colombia()
returns boolean
language plpgsql
stable
set search_path = ''
as $$
declare
    v_headers text;
    v_country text;
begin
    v_headers := current_setting('request.headers', true);
    if v_headers is null or btrim(v_headers) = '' then
        return false;
    end if;
    begin
        v_country := (v_headers::jsonb) ->> 'cf-ipcountry';
    exception when others then
        return false;
    end;
    return coalesce(v_country = 'CO', false);
end;
$$;


-- Private orphan cleanup: removes an auth user with neither a cloud account nor
-- a free-AI row. Shared by the region and closed rejections.
create or replace function public.soma_delete_orphan_auth_user(p_uid uuid)
returns void
language plpgsql
security definer
set search_path = ''
as $$
begin
    delete from auth.users u
    where u.id = p_uid
      and not exists (
          select 1 from public.accounts a where a.user_id = p_uid
      )
      and not exists (
          select 1 from public.free_ai_users f where f.user_id = p_uid
      );
end;
$$;

-- S48: the free AI is closed. Reopening it is changing this function and the
-- app constant back to true.
create or replace function public.free_ai_open()
returns boolean
language sql
stable
set search_path = ''
as $$
    select false;
$$;

-- Authenticated users record or refresh their consent (18+ required). A
-- rejected region returns JSON instead of raising so the orphan cleanup stays
-- committed.
create or replace function public.free_ai_accept(p_version text, p_adult boolean)
returns jsonb
language plpgsql
security definer
set search_path = ''
as $$
declare
    v_uid uuid := auth.uid();
    v_version text := trim(coalesce(p_version, ''));
    v_now timestamptz := now();
begin
    if v_uid is null then
        raise exception 'unauthorized' using errcode = '28000';
    end if;
    if p_adult is not true then
        raise exception 'adult_required';
    end if;
    if char_length(v_version) not between 1 and 64 then
        raise exception 'invalid_consent';
    end if;
    if not public.soma_is_colombia() then
        perform public.soma_delete_orphan_auth_user(v_uid);
        return jsonb_build_object('accepted', false, 'reason', 'region');
    end if;
    if not public.free_ai_open() and not exists (
        select 1 from public.free_ai_users f where f.user_id = v_uid
    ) then
        perform public.soma_delete_orphan_auth_user(v_uid);
        return jsonb_build_object('accepted', false, 'reason', 'closed');
    end if;
    insert into public.free_ai_users (user_id, consent_version, adult, accepted_at)
    values (v_uid, v_version, true, v_now)
    on conflict (user_id) do update
        set consent_version = excluded.consent_version,
            adult = excluded.adult,
            accepted_at = excluded.accepted_at;
    return jsonb_build_object(
        'accepted', true,
        'consent_version', v_version,
        'adult', true,
        'accepted_at', v_now
    );
end;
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
    if not public.soma_is_colombia() then
        if exists (
            select 1 from public.accounts where user_id = v_uid
        ) then
            return jsonb_build_object('created', false);
        end if;
        perform public.soma_delete_orphan_auth_user(v_uid);
        return jsonb_build_object('created', false, 'reason', 'region');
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

revoke all on function public.soma_is_colombia() from public, anon, authenticated;
revoke all on function public.soma_delete_orphan_auth_user(uuid) from public, anon, authenticated;
revoke all on function public.free_ai_open() from public, anon, authenticated;
revoke all on function public.free_ai_accept(text, boolean) from public, anon;
revoke all on function public.create_account(text, text, text, bigint, boolean) from public, anon;
grant execute on function public.free_ai_accept(text, boolean) to authenticated;
grant execute on function public.create_account(text, text, text, bigint, boolean) to authenticated;
