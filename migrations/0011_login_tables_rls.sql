-- Login tables get the tenant backstop too (#219). Sign-in, accepting an invite and the session
-- lookup run before any Company is known, so with no Company set they still see every row; inside
-- a Company's transaction they see only that Company's logins, sessions and invites.
alter table app_user enable row level security;
create policy tenant on app_user using (
    nullif(current_setting('app.company_id', true), '') is null
    or company_id = nullif(current_setting('app.company_id', true), '')::uuid
);

alter table invite enable row level security;
create policy tenant on invite using (
    nullif(current_setting('app.company_id', true), '') is null
    or company_id = nullif(current_setting('app.company_id', true), '')::uuid
);

-- a session has no company_id: it's visible when its User is
alter table session enable row level security;
create policy tenant on session using (exists (select from app_user u where u.id = user_id));
