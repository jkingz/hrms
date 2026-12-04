-- An Ask (#114): HR asks an Employee for a missing detail or a Document of a kind. It is open
-- until the Employee sends what it names, then done.
create table ask (
    id            uuid primary key default gen_random_uuid(),
    company_id    uuid not null references company on delete cascade,
    employee_id   uuid not null,
    -- a tray field ('phone', 'bank_account_number', 'contact:new.name') or 'document:<kind id>'
    field         text not null,
    note          text,
    asked_by      uuid references app_user on delete set null,
    -- copied at write time, as in field_change, so the task keeps its author after a purge
    asked_by_name text not null,
    asked_at      timestamptz not null default now(),
    done_at       timestamptz,
    foreign key (company_id, employee_id) references employee (company_id, id) on delete cascade
);
-- one open Ask per thing: asking again while it's open changes nothing
create unique index on ask (employee_id, field) where done_at is null;

alter table ask enable row level security;
create policy tenant on ask using (company_id = nullif(current_setting('app.company_id', true), '')::uuid);
