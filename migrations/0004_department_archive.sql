-- Departments are archived, not deleted, so Employees and Field history that name one keep it
-- (S19, #39). Like an archived Leave type, its name stays taken.
alter table department add column archived_at timestamptz;
