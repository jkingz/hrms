-- HRMS initial schema (PostgreSQL 19, applied by sqlx migrate).
-- Sources: docs/requirements.md, docs/ux-brief.md flows F1–F7, docs/adr/0001.
--
-- Rules every table follows:
--   * company_id on every row. HR data tables have row-level security keyed on
--     the per-request setting app.company_id (SET LOCAL in each transaction).
--   * Cross-table references carry company_id too (composite FKs), so a row can
--     never point at another tenant's employee even if app code has a bug.
--   * Money is numeric, never float. Leave days are numeric so half days fit later.
--   * Manager is not a stored role: a manager is any employee with direct reports (ADR 0003).
--   * Employment status and login status are derived, never stored (GLOSSARY.md):
--       employment: upcoming (today < start_date), employed, leaving (end_date set, not reached),
--                   archived (today > end_date)
--       login:      none (no app_user), invited (password_hash null), active, disabled (disabled_at set)

create extension if not exists citext;
create extension if not exists btree_gist; -- for the leave overlap constraint

-- ---------------------------------------------------------------- enums
create type user_role        as enum ('hr_admin', 'employee');
create type employment_type  as enum ('full_time', 'part_time', 'contractor', 'temporary', 'intern');
create type pay_frequency    as enum ('hourly', 'weekly', 'fortnightly', 'monthly', 'yearly');
create type change_source    as enum ('manual', 'import', 'self_service', 'system');
create type request_status   as enum ('pending', 'decided', 'withdrawn');          -- change_request
create type decision         as enum ('pending', 'approved', 'declined');          -- each proposed change
-- withdrawn = pulled back while pending; cancelled = approved leave called off (days return to balance)
create type leave_status     as enum ('pending', 'approved', 'declined', 'withdrawn', 'cancelled');
create type import_status    as enum ('mapping', 'previewed', 'imported');

-- ---------------------------------------------------------------- tenant
create table company (
    id               uuid primary key default gen_random_uuid(),
    name             text not null check (length(trim(name)) > 0),
    currency         char(3) not null default 'USD',          -- ISO 4217
    date_format      text not null default 'YYYY-MM-DD',
    number_format    text not null default '1,234.56',
    retention_months int  not null default 72 check (retention_months between 0 and 600),
    week_start       smallint not null default 1 check (week_start between 0 and 6),
    created_at       timestamptz not null default now()
);

create table department (
    id         uuid primary key default gen_random_uuid(),
    company_id uuid not null references company on delete cascade,
    name       text not null,
    unique (company_id, id),
    unique (company_id, name)
);

-- ---------------------------------------------------------------- people
create table employee (
    id                uuid primary key default gen_random_uuid(),
    company_id        uuid not null references company on delete cascade,
    -- personal (employee may propose edits; HR approves)
    first_name        text not null,
    last_name         text not null,
    preferred_name    text,
    work_email        citext not null,
    personal_email    citext,
    phone             text,
    address           text,
    date_of_birth     date,
    -- job (HR owns)
    job_title         text,
    department_id     uuid,
    manager_id        uuid,
    start_date        date not null,
    employment_type   employment_type,
    -- offboarding (F5)
    end_date          date,
    offboard_reason   text,
    delete_after      date,   -- end_date + company.retention_months, set when archived (purge date)
    -- last save wins, with a warning: clients send the version they opened; any
    -- section save (pay, bank, contacts…) bumps it.
    version           int not null default 1,
    -- a rehire is a new employee (ADR 0004); display-only link to the archived record
    previous_employee_id uuid,
    created_at        timestamptz not null default now(),
    unique (company_id, id),
    foreign key (company_id, department_id) references department (company_id, id),
    foreign key (company_id, manager_id)    references employee (company_id, id),
    foreign key (company_id, previous_employee_id) references employee (company_id, id) on delete set null (previous_employee_id),
    check (manager_id is distinct from id),
    check (end_date is null or end_date >= start_date)
);
create index on employee (company_id, manager_id);
-- work email is unique only until the record is archived (delete_after set), so a rehire can reuse it
create unique index on employee (company_id, work_email) where delete_after is null;
create index on employee (company_id, last_name, first_name);
create index on employee (delete_after) where delete_after is not null;

-- Kept apart from employee so managers' queries can't reach it by accident and
-- grants/RLS can be tightened per table. Every read of these is logged (sensitive_view).
-- shortcut: stored as plain text under RLS; add app-side envelope encryption before the first paying client.
create table employee_sensitive (
    employee_id         uuid primary key,
    company_id          uuid not null,
    bank_account_name   text,
    bank_name           text,
    bank_account_number text,
    bank_routing_code   text,   -- sort code / routing / IFSC / BSB: generic, no country rules
    national_id         text,
    tax_id              text,
    foreign key (company_id, employee_id) references employee (company_id, id) on delete cascade
);

-- Pay is a dated series: the row in force on a date is the latest effective_date <= that date.
-- A back-dated row (effective_date earlier than created_at) is a back-dated adjustment in the export.
create table pay_rate (
    id             uuid primary key default gen_random_uuid(),
    company_id     uuid not null,
    employee_id    uuid not null,
    amount         numeric(14, 2) not null check (amount >= 0),
    frequency      pay_frequency not null,
    effective_date date not null,
    created_by     uuid,
    created_at     timestamptz not null default now(),
    unique (employee_id, effective_date),
    foreign key (company_id, employee_id) references employee (company_id, id) on delete cascade
);

create table emergency_contact (
    id           uuid primary key default gen_random_uuid(),
    company_id   uuid not null,
    employee_id  uuid not null,
    name         text not null,
    relationship text,
    phone        text not null,
    sort_order   smallint not null default 0,
    foreign key (company_id, employee_id) references employee (company_id, id) on delete cascade
);

-- Company-defined; a sensitive kind makes every document of that kind a sensitive document.
create table document_kind (
    id          uuid primary key default gen_random_uuid(),
    company_id  uuid not null references company on delete cascade,
    name        text not null,                 -- contract, visa, id scan …
    sensitive   boolean not null default true, -- download is a logged reveal
    archived_at timestamptz,
    unique (company_id, id),
    unique (company_id, name)
);

create table document (
    id          uuid primary key default gen_random_uuid(),
    company_id  uuid not null,
    employee_id uuid not null,
    kind_id     uuid not null,
    filename    text not null,
    mime_type   text not null check (mime_type in ('application/pdf', 'image/jpeg', 'image/png', 'image/webp', 'image/heic')),
    size_bytes  int  not null check (size_bytes between 1 and 10485760),   -- 10 MB
    storage_key text not null unique,          -- object storage key; bytes never live in Postgres
    expires_on  date,                          -- drives expiry reminders
    uploaded_by uuid,
    uploaded_at timestamptz not null default now(),
    foreign key (company_id, employee_id) references employee (company_id, id) on delete cascade,
    foreign key (company_id, kind_id)     references document_kind (company_id, id)
);
create index on document (company_id, expires_on) where expires_on is not null;

-- ---------------------------------------------------------------- auth
-- No RLS here: login and invite lookups happen before the tenant is known.
-- These tables hold only identity and hashes, never HR data.
create table app_user (
    id            uuid primary key default gen_random_uuid(),
    company_id    uuid not null references company on delete cascade,
    employee_id   uuid,
    email         citext not null,          -- one company per login in v1; unique among enabled users
    password_hash text,                     -- argon2id; null until the invite is accepted
    role          user_role not null default 'employee',
    disabled_at   timestamptz,              -- set on the last working day (F5)
    created_at    timestamptz not null default now(),
    unique (company_id, id),
    unique (employee_id),
    foreign key (company_id, employee_id) references employee (company_id, id) on delete cascade
);

create unique index on app_user (email) where disabled_at is null;

create table session (
    token_hash bytea primary key,           -- sha256 of the cookie token
    user_id    uuid not null references app_user on delete cascade,
    created_at timestamptz not null default now(),
    expires_at timestamptz not null
);
create index on session (user_id);

create table invite (
    token_hash  bytea primary key,
    company_id  uuid not null,
    employee_id uuid not null,
    created_by  uuid references app_user on delete set null,
    created_at  timestamptz not null default now(),
    expires_at  timestamptz not null,
    used_at     timestamptz,
    foreign key (company_id, employee_id) references employee (company_id, id) on delete cascade
);

-- created_by / uploaded_by point at users; added now that app_user exists.
alter table pay_rate add foreign key (created_by) references app_user on delete set null;
alter table document add foreign key (uploaded_by) references app_user on delete set null;

-- ---------------------------------------------------------------- self-service edits (F2, F7)
-- A change request: one submission from the phone's "changes tray". Each proposed change
-- (change_request_item) is decided on its own, so HR can approve the address and decline an
-- unreadable ID scan. The request becomes 'decided' once no item is pending.
create table change_request (
    id           uuid primary key default gen_random_uuid(),
    company_id   uuid not null,
    employee_id  uuid not null,
    submitted_by uuid references app_user on delete set null,
    submitted_at timestamptz not null default now(),
    status       request_status not null default 'pending',
    unique (company_id, id),
    foreign key (company_id, employee_id) references employee (company_id, id) on delete cascade
);
create index on change_request (company_id, status);

create table change_request_item (
    id          uuid primary key default gen_random_uuid(),
    company_id  uuid not null,
    request_id  uuid not null,
    field       text not null,        -- e.g. 'phone', 'sensitive.bank_account_number', 'document:<id>'
    old_value   text,
    new_value   text,
    status      decision not null default 'pending',
    decline_note text,
    decided_by  uuid references app_user on delete set null,
    decided_at  timestamptz,
    foreign key (company_id, request_id) references change_request (company_id, id) on delete cascade,
    check (status <> 'declined' or decline_note is not null)
);

-- ---------------------------------------------------------------- audit (append-only)
-- One row per changed field, written in the same transaction as the change.
-- Powers field history, the recent-change dot and "N changes since export".
create table field_change (
    id                bigint generated always as identity primary key,
    company_id        uuid not null,
    employee_id       uuid,             -- null for company-level changes (settings, leave policy)
    entity            text not null,    -- 'employee', 'pay_rate', 'leave_request', 'company' …
    entity_id         uuid,
    field             text not null,
    old_value         text,             -- sensitive values stay masked in the UI; reveal is logged
    new_value         text,
    source            change_source not null,
    changed_by        uuid references app_user on delete set null,
    approved_by       uuid references app_user on delete set null,
    -- names copied at write time so history keeps its authors after they are purged
    changed_by_name   text,
    approved_by_name  text,
    change_request_id uuid,
    -- true when a save overwrote a value someone else saved after this user opened the record
    overwrote_newer   boolean not null default false,
    changed_at        timestamptz not null default now(),
    foreign key (company_id, employee_id) references employee (company_id, id) on delete cascade
);
create index on field_change (company_id, employee_id, changed_at desc);
create index on field_change (company_id, changed_at);

-- Every reveal of a masked value, logged before the value is returned.
create table sensitive_view (
    id          bigint generated always as identity primary key,
    company_id  uuid not null,
    employee_id uuid not null,
    field       text not null,          -- 'pay', 'bank_account_number', 'document:<id>' …
    viewed_by   uuid references app_user on delete set null,
    viewed_by_name text not null,          -- copied at write time; survives the viewer's purge
    viewed_at   timestamptz not null default now(),
    foreign key (company_id, employee_id) references employee (company_id, id) on delete cascade
);
create index on sensitive_view (company_id, employee_id, viewed_at desc);

-- Audit rows are never edited. The retention purge (SET LOCAL app.purge = 'on') may
-- delete the purged employee's rows, and null the actor ids on other employees' rows
-- when the purged person's user goes (the *_name snapshots keep the author).
create function forbid_audit_change() returns trigger language plpgsql as $$
begin
    if current_setting('app.purge', true) = 'on' then
        if tg_op = 'DELETE' then
            return old;
        end if;
        if to_jsonb(new) - array['changed_by', 'approved_by', 'viewed_by']
         = to_jsonb(old) - array['changed_by', 'approved_by', 'viewed_by'] then
            return new;
        end if;
    end if;
    raise exception '% is append-only', tg_table_name;
end $$;

create trigger field_change_append_only before update or delete on field_change
    for each row execute function forbid_audit_change();
create trigger sensitive_view_append_only before update or delete on sensitive_view
    for each row execute function forbid_audit_change();

-- ---------------------------------------------------------------- leave
create table leave_type (
    id                 uuid primary key default gen_random_uuid(),
    company_id         uuid not null references company on delete cascade,
    name               text not null,
    paid               boolean not null default true,
    yearly_allowance   numeric(6, 2),           -- null = unlimited / not tracked (e.g. sick)
    carry_over         boolean not null default false,
    -- when balance runs out: send the rest as unpaid (true) or block the request (false)
    overflow_as_unpaid boolean not null default false,
    archived_at        timestamptz,
    unique (company_id, id),
    unique (company_id, name)
);

create table holiday (
    company_id uuid not null references company on delete cascade,
    day        date not null,
    name       text not null,
    primary key (company_id, day)
);

-- Allowance per person per type per leave year. Used days are summed from
-- approved requests, so the balance is never stored twice.
create table leave_allowance (
    company_id    uuid not null,
    employee_id   uuid not null,
    leave_type_id uuid not null,
    year          smallint not null,
    allowance     numeric(6, 2) not null,
    carried_over  numeric(6, 2) not null default 0,
    adjustment    numeric(6, 2) not null default 0,   -- HR manual correction, audited in field_change
    primary key (employee_id, leave_type_id, year),
    foreign key (company_id, employee_id)   references employee   (company_id, id) on delete cascade,
    foreign key (company_id, leave_type_id) references leave_type (company_id, id)
);

create table leave_request (
    id              uuid primary key default gen_random_uuid(),
    company_id      uuid not null,
    employee_id     uuid not null,
    leave_type_id   uuid not null,
    start_date      date not null,
    end_date        date not null,
    days            numeric(6, 2) not null check (days >= 0),  -- working days, excl. weekends and holidays, fixed at submit
    unpaid_days     numeric(6, 2) not null default 0 check (unpaid_days >= 0 and unpaid_days <= days),
    note            text,
    status          leave_status not null default 'pending',
    approver_id     uuid,   -- the manager at submit time; null means it went to HR (no manager)
    decided_by      uuid references app_user on delete set null,
    decided_at      timestamptz,
    decision_reason text,
    created_by      uuid references app_user on delete set null,  -- differs from the employee when HR records it
    created_at      timestamptz not null default now(),
    unique (company_id, id),
    foreign key (company_id, employee_id)   references employee   (company_id, id) on delete cascade,
    foreign key (company_id, leave_type_id) references leave_type (company_id, id),
    foreign key (company_id, approver_id)   references employee   (company_id, id) on delete set null (approver_id),
    check (end_date >= start_date),
    check (status <> 'declined' or decision_reason is not null),
    -- "Overlaps an existing request: blocked" (F3)
    exclude using gist (
        employee_id with =,
        daterange(start_date, end_date, '[]') with &&
    ) where (status in ('pending', 'approved'))
);
create index on leave_request (company_id, status);

-- A request's days split by calendar month, fixed at submit like leave_request.days.
-- Months roll up to leave years (balances) and to pay periods (unpaid days in the export),
-- so 29 Dec – 2 Jan and 30 May – 2 Jun both count where their dates fall.
create table leave_request_month (
    company_id  uuid not null,
    request_id  uuid not null,
    month       date not null check (extract(day from month) = 1),   -- first day of the month
    days        numeric(6, 2) not null check (days >= 0),
    unpaid_days numeric(6, 2) not null default 0 check (unpaid_days >= 0 and unpaid_days <= days),
    primary key (request_id, month),
    foreign key (company_id, request_id) references leave_request (company_id, id) on delete cascade
);
create index on leave_request (company_id, start_date, end_date);

-- ---------------------------------------------------------------- payroll (F4)
-- Column mapping: which fields fill which export columns, and how.
create table column_mapping (
    company_id uuid primary key references company on delete cascade,
    -- ordered list of {"source": "pay.amount", "header": "Gross", "format": "..."}
    columns    jsonb not null default '[]',
    updated_at timestamptz not null default now()
);

-- One row per export run. A period can be exported again; the latest run is the baseline
-- for "changes since export" (field_change.changed_at > exported_at within the period).
create table payroll_export (
    id           uuid primary key default gen_random_uuid(),
    company_id   uuid not null references company on delete cascade,
    period_start date not null,
    period_end   date not null,
    exported_by  uuid references app_user on delete set null,
    exported_at  timestamptz not null default now(),
    columns      jsonb not null,   -- mapping used, so a re-export of an old period is reproducible
    rows         jsonb not null,   -- exact rows sent, for the comparison with the next export
    flags_ignored jsonb not null default '[]',   -- unresolved flags confirmed at export (4a)
    check (period_end >= period_start)
);
create index on payroll_export (company_id, period_start desc);

-- ---------------------------------------------------------------- import (F6)
create table import_job (
    id         uuid primary key default gen_random_uuid(),
    company_id uuid not null references company on delete cascade,
    filename   text not null,
    header_matching jsonb not null default '{}',   -- csv header -> field
    status     import_status not null default 'mapping',
    created_by uuid references app_user on delete set null,
    created_at timestamptz not null default now(),
    unique (company_id, id)
);

-- Error rows stay here until fixed inline ("4 rows to fix").
create table import_row (
    company_id  uuid not null,
    job_id      uuid not null,
    row_number  int  not null,
    data        jsonb not null,
    errors      jsonb not null default '[]',   -- [{"field": "work_email", "message": "Duplicate"}]
    employee_id uuid,                           -- set once the row became an employee
    primary key (job_id, row_number),
    foreign key (company_id, job_id) references import_job (company_id, id) on delete cascade,
    foreign key (company_id, employee_id) references employee (company_id, id) on delete set null (employee_id)
);

-- ---------------------------------------------------------------- notifications
-- In-app only. The inbox itself is a query over pending work (change requests,
-- leave, import rows, export readiness); this table is the per-person feed.
create table notification (
    id           uuid primary key default gen_random_uuid(),
    company_id   uuid not null references company on delete cascade,
    user_id      uuid not null references app_user on delete cascade,
    kind         text not null,     -- 'leave_decided', 'edit_declined', 'document_expiring' …
    subject_type text,
    subject_id   uuid,
    body         text not null,
    created_at   timestamptz not null default now(),
    read_at      timestamptz
);
create index on notification (user_id, created_at desc) where read_at is null;

-- ---------------------------------------------------------------- row-level security
-- Backstop behind the app's own checks (ADR 0001). The app connects as a role that
-- does not own the tables and runs SET LOCAL app.company_id = '<uuid>' per transaction;
-- with no setting, these tables return nothing.
do $$
declare t text;
begin
    foreach t in array array[
        'company', 'department', 'employee', 'employee_sensitive', 'pay_rate',
        'emergency_contact', 'document_kind', 'document', 'change_request', 'change_request_item',
        'field_change', 'sensitive_view', 'leave_type', 'holiday', 'leave_allowance',
        'leave_request', 'leave_request_month', 'column_mapping', 'payroll_export', 'import_job', 'import_row',
        'notification'
    ] loop
        execute format('alter table %I enable row level security', t);
        execute format(
            'create policy tenant on %I using (%I = nullif(current_setting(''app.company_id'', true), '''')::uuid)',
            t, case when t = 'company' then 'id' else 'company_id' end);
    end loop;
end $$;
