-- Failed sign-ins of the last 15 minutes, for login throttling (TRD §3). They're checked
-- before any Company is known, so like session this table has no company_id and no RLS.
-- Rows older than the window are deleted as new failures come in.
create table sign_in_failure (
    email citext      not null,
    ip    inet        not null,
    at    timestamptz not null default now()
);
create index on sign_in_failure (email, at);
create index on sign_in_failure (ip, at);
