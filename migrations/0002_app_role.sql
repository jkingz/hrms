-- The role the server connects as (TRD §2). It doesn't own the tables, so row-level
-- security applies to it. Migrations run as the owner role, which runs this file.
-- The password is set outside migrations, from the host's secret store (TRD §15):
--   alter role hrms_app password '…';

-- Roles are per cluster, not per database, so this must tolerate an existing role,
-- including one created at the same moment by a parallel test database.
do $$
begin
    if not exists (select from pg_roles where rolname = 'hrms_app') then
        create role hrms_app login;
    end if;
exception when duplicate_object or unique_violation then null;
end $$;

grant usage on schema public to hrms_app;
grant select, insert, update, delete on all tables in schema public to hrms_app;
-- tables added by later migrations (run by the same owner role) get the same grants
alter default privileges in schema public grant select, insert, update, delete on tables to hrms_app;

-- Scheduled jobs (TRD §10) run once per Company, but RLS hides every company row until
-- app.company_id is set. This lists the ids only, and only the app role may call it.
create function company_ids() returns setof uuid
    language sql stable security definer set search_path = public
    as 'select id from company';
revoke execute on function company_ids() from public;
grant execute on function company_ids() to hrms_app;
