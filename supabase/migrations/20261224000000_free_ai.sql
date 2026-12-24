-- S45 free AI: per-user consent and daily quota, accessed only through RPCs.
-- Day boundary is America/Bogota. Direct table access is denied to anon and
-- authenticated; service RPCs are for the Edge Function's service key only.

create table if not exists public.free_ai_users (
    user_id uuid primary key references auth.users(id) on delete cascade,
    consent_version text not null check (char_length(consent_version) between 1 and 64),
    adult boolean not null check (adult is true),
    accepted_at timestamptz not null default now()
);

create table if not exists public.free_ai_usage (
    user_id uuid not null references auth.users(id) on delete cascade,
    day date not null,
    used integer not null default 0 check (used >= 0),
    primary key (user_id, day)
);

alter table public.free_ai_users enable row level security;
alter table public.free_ai_users force row level security;
alter table public.free_ai_usage enable row level security;
alter table public.free_ai_usage force row level security;

-- Authenticated users record or refresh their consent (18+ required).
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

-- Deletes the caller's consent and usage. Users without a cloud accounts row
-- are fully removed from auth.users; cloud account holders keep their account.
create or replace function public.free_ai_forget()
returns jsonb
language plpgsql
security definer
set search_path = ''
as $$
declare
    v_uid uuid := auth.uid();
    v_has_account boolean;
    v_rows integer := 0;
begin
    if v_uid is null then
        raise exception 'unauthorized' using errcode = '28000';
    end if;
    delete from public.free_ai_usage where user_id = v_uid;
    delete from public.free_ai_users where user_id = v_uid;
    select exists(
        select 1 from public.accounts where user_id = v_uid
    ) into v_has_account;
    if not v_has_account then
        delete from auth.users where id = v_uid;
        get diagnostics v_rows = row_count;
    end if;
    return jsonb_build_object(
        'forgotten', true,
        'user_deleted', v_rows > 0
    );
end;
$$;

-- Service-only quota consumption. The advisory lock serializes the day so
-- parallel calls cannot exceed either limit; old usage rows are purged.
create or replace function public.free_ai_consume(
    p_user uuid,
    p_user_limit integer,
    p_global_limit integer
)
returns jsonb
language plpgsql
security definer
set search_path = ''
as $$
declare
    v_day date := (now() at time zone 'America/Bogota')::date;
    v_user_limit integer := coalesce(p_user_limit, 40);
    v_global_limit integer := coalesce(p_global_limit, 1500);
    v_consented boolean := false;
    v_global_used bigint := 0;
    v_user_used integer := 0;
begin
    if p_user is null then
        return jsonb_build_object('result', 'consent_required', 'day', v_day);
    end if;
    perform pg_advisory_xact_lock(
        hashtextextended('free_ai_usage:' || v_day::text, 0)
    );
    delete from public.free_ai_usage
    where day < v_day - 30;
    select exists(
        select 1 from public.free_ai_users where user_id = p_user
    ) into v_consented;
    if not v_consented then
        return jsonb_build_object('result', 'consent_required', 'day', v_day);
    end if;
    select coalesce(sum(used), 0)
    into v_global_used
    from public.free_ai_usage
    where day = v_day;
    if v_global_limit <= 0 or v_global_used >= v_global_limit then
        return jsonb_build_object('result', 'paused', 'day', v_day);
    end if;
    select used into v_user_used
    from public.free_ai_usage
    where user_id = p_user and day = v_day;
    v_user_used := coalesce(v_user_used, 0);
    if v_user_limit <= 0 or v_user_used >= v_user_limit then
        return jsonb_build_object('result', 'daily_limit', 'day', v_day);
    end if;
    insert into public.free_ai_usage (user_id, day, used)
    values (p_user, v_day, 1)
    on conflict (user_id, day) do update
        set used = public.free_ai_usage.used + 1;
    return jsonb_build_object('result', 'ok', 'day', v_day);
end;
$$;

-- Service-only refund; never drops below zero.
create or replace function public.free_ai_refund(p_user uuid, p_day date)
returns jsonb
language plpgsql
security definer
set search_path = ''
as $$
declare
    v_rows integer := 0;
begin
    if p_user is null or p_day is null then
        return jsonb_build_object('refunded', false);
    end if;
    update public.free_ai_usage
    set used = used - 1
    where user_id = p_user and day = p_day and used > 0;
    get diagnostics v_rows = row_count;
    return jsonb_build_object('refunded', v_rows > 0);
end;
$$;

revoke all on table public.free_ai_users from public, anon, authenticated;
revoke all on table public.free_ai_usage from public, anon, authenticated;
revoke all on function public.free_ai_accept(text, boolean) from public, anon;
revoke all on function public.free_ai_forget() from public, anon;
revoke all on function public.free_ai_consume(uuid, integer, integer)
    from public, anon, authenticated;
revoke all on function public.free_ai_refund(uuid, date)
    from public, anon, authenticated;

grant usage on schema public to authenticated, service_role;
grant execute on function public.free_ai_accept(text, boolean) to authenticated;
grant execute on function public.free_ai_forget() to authenticated;
grant execute on function public.free_ai_consume(uuid, integer, integer) to service_role;
grant execute on function public.free_ai_refund(uuid, date) to service_role;
