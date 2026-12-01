-- S20's CSV export (#75) is logged as a view of no one Employee: employee_id is null and
-- field = 'access_log_export'. The (company_id, employee_id) foreign key skips null rows.
alter table sensitive_view alter column employee_id drop not null;
