-- The Company's IANA time zone (#56): which day "today" and each recorded change fall on.
-- Sign-up fills it from the browser; existing Companies start on UTC, as they ran before.
alter table company add column time_zone text not null default 'UTC';
