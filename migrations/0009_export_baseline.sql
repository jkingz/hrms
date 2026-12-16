-- S16 compares a Pay period with the last Export cell by cell, and S18 flags an Export whose data
-- changed since (#192): each Export keeps which field fills each column and whose row is each row.
-- Exports saved before this have empty lists and are not compared.
alter table payroll_export
    add column sources text[] not null default '{}',
    add column employee_ids uuid[] not null default '{}';
