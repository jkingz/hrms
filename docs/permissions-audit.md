# Permissions audit (#220)

Every server function and HTTP route, with the `authorize()` action it checks (TRD §3), as of 2026-12-19. Most delegate to a helper (`crate::may`, `may_read`, `allowed`, `own`) that loads the target inside the caller's Company and then calls `authorize`. Re-run the audit when one is added.

## Server functions (74)

| Function | Where | Action |
|---|---|---|
| `payroll_readiness` | `app/src/payroll.rs:116` | PayrollExport |
| `payroll_columns` | `app/src/payroll.rs:237` | PayrollExport |
| `save_payroll_columns` | `app/src/payroll.rs:247` | PayrollExport |
| `reset_payroll_columns` | `app/src/payroll.rs:256` | PayrollExport |
| `payroll_due` | `app/src/payroll.rs:324` | PayrollExport, Offboard, UploadDocument (each inbox item its own) |
| `reveal_change` | `app/src/inbox.rs:63` | RevealSensitive, DecideChange |
| `rows_to_fix` | `app/src/inbox.rs:102` | Import |
| `fix_import_row` | `app/src/inbox.rs:113` | Import |
| `inbox_count` | `app/src/inbox.rs:138` | Import, DecideChange, DecideLeave, PayrollExport, Offboard, UploadDocument (each count its own) |
| `approvals` | `app/src/inbox.rs:161` | DecideChange |
| `decide_change` | `app/src/inbox.rs:172` | DecideChange |
| `import_job` | `app/src/import_page.rs:37` | Import |
| `offboard_plan` | `app/src/offboard.rs:79` | Offboard |
| `offboard` | `app/src/offboard.rs:97` | Offboard |
| `cancel_offboarding` | `app/src/offboard.rs:125` | Offboard |
| `leave_queue` | `app/src/decide_leave.rs:60` | DecideLeave, OverrideLeave, EditLeaveDates, CancelLeave |
| `leave_count` | `app/src/decide_leave.rs:69` | — counts only the caller's own leave queue (as approver, or as HR for unrouted leave); no other Employee is a target |
| `leave_request` | `app/src/decide_leave.rs:78` | DecideLeave, OverrideLeave, EditLeaveDates, CancelLeave |
| `decide_leave` | `app/src/decide_leave.rs:89` | EditLeaveDates, CancelLeave, OverrideLeave, DecideLeave |
| `change_password` | `app/src/account.rs:151` | ChangeOwnPassword |
| `my_leave` | `app/src/leave.rs:406` | RequestLeave |
| `leave_form` | `app/src/leave.rs:439` | RecordLeave, RequestLeave |
| `send_leave` | `app/src/leave.rs:509` | RequestLeave, RecordLeave |
| `sent_leave` | `app/src/leave.rs:556` | RequestLeave |
| `save_allowance` | `app/src/leave.rs:1057` | EditBalance |
| `adjust_balance` | `app/src/leave.rs:1069` | EditBalance |
| `my_home` | `app/src/phone.rs:83` | ViewPersonal, RevealSensitive |
| `my_profile` | `app/src/phone.rs:125` | ViewPersonal, RevealSensitive, ViewDocuments |
| `my_changes` | `app/src/phone.rs:157` | ProposePersonalEdit |
| `propose_edit` | `app/src/phone.rs:181` | ProposeSensitiveEdit, ProposePersonalEdit |
| `send_changes` | `app/src/phone.rs:216` | ProposePersonalEdit |
| `my_documents` | `app/src/phone.rs:252` | ProposeDocument, ViewDocuments, RevealSensitive |
| `my_notifications` | `app/src/phone.rs:288` | ViewOwnNotifications |
| `unread_count` | `app/src/phone.rs:329` | ViewOwnNotifications |
| `signed_in` | `app/src/lib.rs:147` | — reads only the caller's own session |
| `sign_up` | `app/src/lib.rs:165` | — creates the Company; no actor yet |
| `sign_in` | `app/src/lib.rs:196` | — before any Company is known |
| `sign_out` | `app/src/lib.rs:215` | — deletes the caller's own session |
| `company_settings` | `app/src/lib.rs:228` | ManageSettings |
| `company_history` | `app/src/lib.rs:280` | ViewFieldHistory |
| `access_log` | `app/src/lib.rs:308` | ViewAccessLog |
| `leave_policy` | `app/src/lib.rs:319` | ManageSettings |
| `save_leave_policy` | `app/src/lib.rs:335` | ManageSettings |
| `company_holidays` | `app/src/lib.rs:400` | ManageSettings |
| `save_company_holidays` | `app/src/lib.rs:416` | ManageSettings |
| `new_employee_form` | `app/src/lib.rs:643` | EditPersonal, EditPay |
| `add_employee` | `app/src/lib.rs:667` | EditPersonal, EditPay, Invite |
| `employee_profile` | `app/src/lib.rs:736` | ViewDirectory, then each section its own (ViewPersonal, RevealPay, RevealSensitive, ViewDocuments, ViewFieldHistory, ViewSensitiveFieldHistory, ViewRehireLink, ViewCompleteness, ViewTeamLeave and the Edit… actions for its buttons) |
| `reveal_pay` | `app/src/lib.rs:840` | RevealPay |
| `add_pay_rate` | `app/src/lib.rs:856` | EditPay |
| `reveal_sensitive` | `app/src/lib.rs:894` | RevealSensitive |
| `save_sensitive` | `app/src/lib.rs:909` | EditSensitive |
| `save_contact` | `app/src/lib.rs:997` | EditPersonal |
| `change_contact` | `app/src/lib.rs:1017` | EditPersonal |
| `save_profile` | `app/src/lib.rs:1061` | EditJob, EditPersonal |
| `people` | `app/src/lib.rs:1116` | ViewDirectory |
| `company_list` | `app/src/lib.rs:1145` | ManageSettings |
| `save_company_list` | `app/src/lib.rs:1162` | ManageSettings |
| `setup_status` | `app/src/lib.rs:1197` | ManageSettings |
| `save_company` | `app/src/lib.rs:1227` | ManageSettings |
| `invite_state` | `app/src/invites.rs:256` | Invite |
| `issue_invite` | `app/src/invites.rs:265` | Invite |
| `invite_team_list` | `app/src/invites.rs:279` | Invite |
| `invite_team` | `app/src/invites.rs:289` | Invite |
| `invite_info` | `app/src/invites.rs:323` | — the invite token is the credential |
| `accept_invite` | `app/src/invites.rs:340` | — the invite token is the credential |
| `ask` | `app/src/ask.rs:31` | AskEmployee |
| `ask_choices` | `app/src/ask.rs:50` | AskEmployee |
| `team_leave` | `app/src/team_leave.rs:47` | ViewTeamLeave |
| `payroll_exports` | `app/src/export_history.rs:27` | PayrollExport |
| `change_request` | `app/src/review.rs:56` | DecideChange |
| `decide_request` | `app/src/review.rs:69` | DecideChange |
| `session_left` | `app/src/session.rs:17` | — the caller's own session |
| `keep_session` | `app/src/session.rs:30` | — the caller's own session |

## HTTP routes outside server functions (13)

`/healthz` reads nothing private and checks nothing.

| Route | Where | Action |
|---|---|---|
| `POST /api/documents/{id}` | `server/src/documents.rs:27` | UploadDocument |
| `POST /api/my-documents` | `server/src/documents.rs:102` | ProposeDocument |
| `GET /changes/{item}/file` | `server/src/documents.rs:159` | DecideChange or the Employee themselves; RevealSensitive for a sensitive kind |
| `GET /documents/{id}` | `server/src/documents.rs:268` | ViewDocuments; RevealSensitive for a sensitive kind (logged) |
| `POST /api/import` | `server/src/import.rs:25` | Import |
| `POST /api/import/{job}` | `server/src/import.rs:82` | Import |
| `POST /api/import/{job}/run` | `server/src/import.rs:115` | Import |
| `GET /import-template.csv` | `server/src/import.rs:129` | Import |
| `GET /access-log.csv` | `server/src/access_log.rs:14` | ViewAccessLog |
| `GET /payroll.csv` | `server/src/payroll.rs:18` | PayrollExport |
| `GET /payroll/exports.csv` | `server/src/payroll.rs:61` | PayrollExport |
| `GET /me/data.zip` | `server/src/account.rs:77` | DownloadOwnData |
| `GET /people/{id}/data.zip` | `server/src/account.rs:85` | DownloadEmployeeData |

## Findings

- Every function and route reaches `authorize`, except the ones marked —, which have no other Employee or Company action to check.
- The permission table test (`app/src/authorize.rs`) matches TRD §3 row by row. Six rows the code already enforced were missing from the TRD table; they are added there.
- The app role has no `TRUNCATE` grant (`0002_app_role.sql` grants select, insert, update, delete), so it can't empty the Access log (`sensitive_view`) or Field history (`field_change`) past their append-only row triggers. `server/tests/check.sql` proves it.
