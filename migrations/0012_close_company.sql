-- Closing a Company's account (#224, TRD §9): set 30 days ahead when an HR admin closes it, and
-- null while it's open. On that day, in the Company's time zone, the Company is deleted.
alter table company add column delete_on date;
