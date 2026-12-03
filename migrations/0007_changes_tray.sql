-- The changes tray (#107): an Employee's unsent edits live on the server as one 'draft'
-- change request, which becomes 'pending' when sent.
-- Not used in this file: a new enum value can't be used in the transaction that adds it.
alter type request_status add value 'draft';

-- One proposed change per field in a request: editing a field already in the tray updates it.
create unique index on change_request_item (request_id, field);
