-- Self-check for the migrations, run by schema.rs under `cargo nextest run` on a freshly
-- migrated database. It lives outside migrations/ because sqlx reads every .sql file there.
-- Runs as the app role so RLS applies, then rolls everything back.
begin;
set local role hrms_app;

do $$
declare
    a uuid := gen_random_uuid();
    b uuid := gen_random_uuid();
    ea uuid; eb uuid; lt uuid; dk uuid; n int;
begin
    -- the app role can't skip RLS, change tables or create them
    assert not (select rolsuper or rolbypassrls from pg_roles where rolname = current_user),
        'app role must not be superuser or bypass RLS';
    begin
        alter table employee add column x int;
        assert false, 'app role should not alter tables';
    exception when insufficient_privilege then null;
    end;
    begin
        create table hrms_app_owned ();
        assert false, 'app role should not create tables';
    exception when insufficient_privilege then null;
    end;
    -- row triggers keep the Access log and Field history append-only, but TRUNCATE skips them
    begin
        truncate sensitive_view;
        assert false, 'app role should not truncate the Access log';
    exception when insufficient_privilege then null;
    end;
    begin
        truncate field_change;
        assert false, 'app role should not truncate Field history';
    exception when insufficient_privilege then null;
    end;

    perform set_config('app.company_id', a::text, true);
    insert into company (id, name) values (a, 'A');
    insert into employee (company_id, first_name, last_name, work_email, start_date) values (a, 'Ana', 'A', 'ana@a.test', '2026-01-05') returning id into ea;
    insert into leave_type (company_id, name) values (a, 'Annual') returning id into lt;

    perform set_config('app.company_id', b::text, true);
    insert into company (id, name) values (b, 'B');
    insert into employee (company_id, first_name, last_name, work_email, start_date) values (b, 'Bo', 'B', 'bo@b.test', '2026-01-05') returning id into eb;

    -- tenant B cannot see tenant A
    select count(*) into n from employee;
    assert n = 1, 'RLS: B should see only its own employee';

    -- cannot point at another tenant's employee as manager
    begin
        update employee set manager_id = ea where id = eb;
        assert false, 'cross-tenant manager should fail';
    exception when foreign_key_violation then null;
    end;

    -- no tenant set: nothing visible
    perform set_config('app.company_id', '', true);
    select count(*) into n from employee;
    assert n = 0, 'RLS: no tenant should see nothing';

    perform set_config('app.company_id', a::text, true);

    -- changes tray (0007): a draft request holds one proposed change per field
    declare r uuid;
    begin
        insert into change_request (company_id, employee_id, status) values (a, ea, 'draft') returning id into r;
        insert into change_request_item (company_id, request_id, field, new_value) values (a, r, 'phone', '1');
        begin
            insert into change_request_item (company_id, request_id, field, new_value) values (a, r, 'phone', '2');
            assert false, 'a second change to one field of a request should fail';
        exception when unique_violation then null;
        end;
    end;

    -- an Ask (0008): one open per field, another once it's done
    insert into ask (company_id, employee_id, field, asked_by_name) values (a, ea, 'phone', 'Hal H');
    begin
        insert into ask (company_id, employee_id, field, asked_by_name) values (a, ea, 'phone', 'Hal H');
        assert false, 'a second open Ask for one field should fail';
    exception when unique_violation then null;
    end;
    update ask set done_at = now() where employee_id = ea;
    insert into ask (company_id, employee_id, field, asked_by_name) values (a, ea, 'phone', 'Hal H');
    -- RLS: another tenant can't see it
    perform set_config('app.company_id', b::text, true);
    select count(*) into n from ask;
    assert n = 0, 'RLS: B should see no Asks of A';
    perform set_config('app.company_id', a::text, true);

    -- overlapping pending/approved leave is blocked; withdrawn and cancelled are ignored
    insert into leave_request (company_id, employee_id, leave_type_id, start_date, end_date, days)
        values (a, ea, lt, '2026-12-01', '2026-12-03', 3);
    begin
        insert into leave_request (company_id, employee_id, leave_type_id, start_date, end_date, days)
            values (a, ea, lt, '2026-12-03', '2026-12-04', 2);
        assert false, 'overlapping leave should fail';
    exception when exclusion_violation then null;
    end;
    update leave_request set status = 'withdrawn' where employee_id = ea;
    insert into leave_request (company_id, employee_id, leave_type_id, start_date, end_date, days)
        values (a, ea, lt, '2026-12-03', '2026-12-04', 2);

    -- leave split by month: one row per month, keyed on the first day
    insert into leave_request_month (company_id, request_id, month, days)
        select a, id, '2026-12-01', days from leave_request where employee_id = ea and status = 'pending';
    begin
        insert into leave_request_month (company_id, request_id, month, days)
            select a, id, '2026-12-15', 1 from leave_request where employee_id = ea and status = 'pending';
        assert false, 'month must be the first day';
    exception when check_violation then null;
    end;

    -- audit is append-only, except during purge
    insert into field_change (company_id, employee_id, entity, field, new_value, source)
        values (a, ea, 'employee', 'job_title', 'Designer', 'manual');
    begin
        update field_change set new_value = 'x';
        assert false, 'audit update should fail';
    exception when raise_exception then null;
    end;
    begin
        delete from employee where id = ea;
        assert false, 'deleting with history outside purge should fail';
    exception when raise_exception then null;
    end;
    perform set_config('app.purge', 'on', true);
    delete from employee where id = ea;
    select count(*) into n from field_change;
    assert n = 0, 'purge should remove the history too';

    -- purging someone who authored other employees' history keeps that history and its author name
    declare hr uuid; eh uuid; u uuid; o uuid;
    begin
        perform set_config('app.purge', 'off', true);
        insert into employee (company_id, first_name, last_name, work_email, start_date) values (a, 'Hal', 'H', 'hal@a.test', '2020-01-06') returning id into eh;
        insert into app_user (company_id, employee_id, email, role) values (a, eh, 'hal@a.test', 'hr_admin') returning id into u;
        insert into employee (company_id, first_name, last_name, work_email, start_date) values (a, 'Olu', 'O', 'olu@a.test', '2021-01-04') returning id into o;
        insert into field_change (company_id, employee_id, entity, field, new_value, source, changed_by, changed_by_name)
            values (a, o, 'employee', 'job_title', 'Lead', 'manual', u, 'Hal H');
        perform set_config('app.purge', 'on', true);
        delete from employee where id = eh;
        select count(*) into n from field_change where employee_id = o and changed_by is null and changed_by_name = 'Hal H';
        assert n = 1, 'purge should keep others'' history with the author name';

    -- rehire: an archived employee's email can be reused; two live records cannot share it
    perform set_config('app.purge', 'off', true);
    update employee set end_date = '2026-03-31', delete_after = '2032-03-31' where id = o;
    insert into employee (company_id, first_name, last_name, work_email, start_date, previous_employee_id)
        values (a, 'Olu', 'O', 'olu@a.test', '2026-09-01', o);
    begin
        insert into employee (company_id, first_name, last_name, work_email, start_date) values (a, 'Dup', 'D', 'olu@a.test', '2026-09-01');
        assert false, 'duplicate live work email should fail';
    exception when unique_violation then null;
    end;
    end;

    -- an access-log export is logged with no Employee (0006)
    insert into sensitive_view (company_id, field, viewed_by_name) values (a, 'access_log_export', 'Hal H');

    -- file size limit
    begin
        insert into employee (id, company_id, first_name, last_name, work_email, start_date) values (ea, a, 'Ana', 'A', 'ana@a.test', '2026-01-05');
        insert into document_kind (company_id, name) values (a, 'contract') returning id into dk;
        insert into document (company_id, employee_id, kind_id, filename, mime_type, size_bytes, storage_key)
            values (a, ea, dk, 'big.pdf', 'application/pdf', 10485761, 'k1');
        assert false, 'file over 10 MB should fail';
    exception when check_violation then null;
    end;

    -- login tables (0011): a Company sees only its own logins, sessions and invites;
    -- with no Company set (sign-in, accepting an invite) every one is visible
    declare ub uuid;
    begin
        perform set_config('app.company_id', b::text, true);
        insert into app_user (company_id, employee_id, email) values (b, eb, 'bo@b.test') returning id into ub;
        insert into session (token_hash, user_id, expires_at) values ('\x02', ub, now() + interval '1 hour');
        insert into invite (token_hash, company_id, employee_id, expires_at) values ('\x03', b, eb, now() + interval '1 day');
        perform set_config('app.company_id', a::text, true);
        select (select count(*) from app_user where id = ub) + (select count(*) from session where user_id = ub)
             + (select count(*) from invite where company_id = b) into n;
        assert n = 0, 'RLS: A should see none of B''s logins, sessions or invites';
        begin
            insert into app_user (company_id, email) values (b, 'sly@b.test');
            assert false, 'A should not add a login to B';
        exception when insufficient_privilege then null;
        end;
        perform set_config('app.company_id', '', true);
        select (select count(*) from app_user where id = ub) + (select count(*) from session where user_id = ub)
             + (select count(*) from invite where company_id = b) into n;
        assert n = 3, 'no Company set: sign-in still sees every login';

        -- a closed Company's deletion (#224) takes its rows by cascade, and leaves the others'
        perform set_config('app.company_id', b::text, true);
        perform set_config('app.purge', 'on', true);
        delete from company where id = b;
        perform set_config('app.purge', 'off', true);
        perform set_config('app.company_id', a::text, true);
        assert exists (select from company), 'and no other Company';
        perform set_config('app.company_id', '', true);
        select (select count(*) from app_user where company_id = b) + (select count(*) from session where user_id = ub)
             + (select count(*) from invite where company_id = b) into n;
        assert n = 0, 'deleting a Company should remove its logins, sessions and invites';
    end;

    raise notice 'schema check: all passed';
end $$;
rollback;
