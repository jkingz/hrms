# HRMS — Technical requirements (TRD)

How v1 is built. It covers the *how* behind [requirements.md](requirements.md) (the PRD) and the flows in [ux-brief.md](ux-brief.md). Decisions already recorded live in [ADR 0001](adr/0001-rust-stack-leptos-axum-postgres.md) (stack), [ADR 0002](adr/0002-tailwind-from-tokens-shadcn-behaviour-only.md) (styling) and [ADR 0003](adr/0003-manager-is-a-relationship.md) (manager). Terms follow [GLOSSARY.md](../GLOSSARY.md). The data model is [migrations/0001_initial.sql](../migrations/0001_initial.sql).

Words used here: **must** is required for v1, **should** is expected unless there's a recorded reason not to.

## 1. Architecture

One deployable binary, one database, one file store.

| Part | Choice | Why |
|---|---|---|
| UI | Leptos 0.8, server-rendered then hydrated | Pages work before WebAssembly loads; one language end to end |
| Server | axum via `cargo-leptos` (`start-axum` template) | Leptos' standard host |
| Actions | Leptos server functions | Typed calls; no separate REST API in v1 |
| Database | PostgreSQL 19 with `sqlx` (compile-checked SQL, `sqlx migrate`) | Audit, history and payroll comparisons are SQL-shaped |
| Files | S3-compatible object storage; local folder in development | Documents never live in Postgres |
| Background work | In-process scheduled tasks (tokio), one runner at a time via a Postgres advisory lock | Five small jobs (§10) don't justify a queue |
| Styling | Tailwind v4 themed from `designs/tokens.css` (`style/theme.css` is generated from it by a test) | ADR 0002 |

- **Must** pin exact versions of Leptos, axum and sqlx in `Cargo.toml` (`=x.y.z`). cargo-leptos downloads the Tailwind CLI itself (no `package.json`); its version is pinned with `LEPTOS_TAILWIND_VERSION` (README).
- **Must** keep business logic in server functions so it never ships in the WebAssembly bundle.
- No public API, websockets, email, or third-party integrations in v1 (PRD: CSV only, in-app notifications only).

### Request lifecycle
1. The session cookie is resolved to `(user_id, company_id, role, employee_id)`. Disabled users are rejected.
2. A transaction opens and runs `SET LOCAL app.company_id = '<company_id>'`.
3. The server function checks permission (§3), does the work, and writes audit rows (§5) **in the same transaction**.
4. Commit. Any error rolls back the change and its audit rows together.

## 2. Tenancy

- Every table has `company_id`. References between tables include it (composite foreign keys), so a row can't point at another company's data.
- Row-level security (RLS) is a backstop behind the app's own checks. The app **must** connect as a role that doesn't own the tables (`hrms_app`), so RLS applies to it. Migrations run as a separate owner role.
- With no `app.company_id` set, HR tables return nothing.
- **Exception:** `app_user`, `session` and `invite` show every row while no company is set, because sign-in, accepting an invite and the session lookup happen before the company is known. Inside a company's transaction RLS limits them to that company, like every other table. They hold no HR data. Queries outside a company's transaction **must** filter by token hash or email, and never list rows. `sign_in_failure` has no company and no RLS.
- **Sign-up** generates the company id, sets `app.company_id` to it, then inserts the company, the first `hr_admin` user and their employee record in one transaction.
- One company per login in v1 (email is unique among enabled users). Work email is unique per company among employees that aren't archived, so a **rehire** (ADR 0004) is a new employee with the same email and a display-only "previously employed" link (`previous_employee_id`), shown to HR only. v1 launches with one company. The 200-employee limit is checked by the app on create and import.

## 3. Authentication and authorisation

### Sign-in
- Passwords: argon2id (OWASP-recommended parameters), at least 12 characters, no composition rules, and rejected if on a common-password list.
- Session: 32 random bytes in a cookie (`HttpOnly`, `Secure`, `SameSite=Lax`, `__Host-` prefix). Only its SHA-256 hash is stored. Sessions expire after 8 hours idle and 14 days at most. Signing out deletes the row.
- Login throttling: after 5 failures per email from one IP, 20 per IP, or 100 per email from any IP in 15 minutes, further attempts are refused with the usual message, even with the right password, until those failures are 15 minutes old. The IP is the last `X-Forwarded-For` entry (Vercel overwrites the header with the client's address), else the peer. Error messages never say whether an email exists. Each attempt counts before its password is checked, so attempts sent at once can't all get through.
- Rate limits on server functions, per IP: sign-in and sign-up 100 an hour each, any other call 600 a minute (an office may share one IP); over a limit is `429`. A local connection with no forwarded address isn't limited (development and end-to-end tests); a forwarded loopback address is. Each limit counts at most 10,000 addresses a window, and new ones past that share one count. At most 4 Argon2 hashes run at once (19 MiB each); the rest wait.
- Cross-site request forgery: `SameSite=Lax` plus an `Origin` header check on every server-function call.
- **Invites** (F2): a single-use token, valid 7 days, shown to HR as a link to copy. Resending one revokes the old one.
- **Forgotten password:** there's no email in v1, so HR issues a reset link the same way as an invite. HR admins reset each other. A sole HR admin who is locked out needs operator help (a support runbook item).
- **The last HR admin:** an HR admin can't be offboarded or changed to the Employee role while they are the only HR admin whose login isn't disabled.
- Offboarding: once the last working day is over, the scheduled job sets `disabled_at` and deletes the person's sessions.

### Permissions
One function, `authorize(actor, action, target)`, decides every permission. Every server function calls it first. UI hiding is a convenience, never the control.

| Data / action | HR admin | Manager (anyone with direct reports) | Employee |
|---|---|---|---|
| Directory and job details | All in company, edit | Direct reports | Self |
| Personal and emergency details | All, edit | Direct reports, read-only | Self: propose edits |
| Pay | Reveal (logged), edit | **Never** | Self: reveal (logged), read-only |
| Bank and ID numbers, sensitive documents | Reveal (logged), edit | **Never** | Self: reveal (logged), propose edits |
| Documents (any kind; a sensitive kind's download is a logged reveal) | All, upload | **Never** | Self, read-only; send one to HR as a proposed change |
| Proposed changes | Approve, decline, undo | No | Self: propose |
| Leave requests | All: record, override, edit dates | Direct reports: approve, decline | Self: request, cancel |
| Team leave calendar | All | Direct reports | No |
| Balances: first-year Allowance, Adjustments | Edit | No | No |
| Field history | All | Direct reports, without pay or sensitive fields | Self |
| A Rehire's "previously employed" link (ADR 0004) | Yes | No | No |
| Completeness (what is missing, including pay and bank and ID) | Yes | No | No |
| Access log (who revealed which sensitive value of whom) | Yes | No | No |
| Settings, closing the account, import, export, invites, offboarding | Yes | No | No |
| Download own data | Yes | Yes | Yes |
| Change own password | Yes | Yes | Yes |
| An archived Employee's data download | Yes | No | No |
| Own notifications | Self | Self | Self |
| Ask an Employee for a missing detail or document | Yes | No | No |

- "Manager" is computed from `employee.manager_id`, not stored, so it can never go out of date.
- Leave goes to the manager on record when it's submitted (`leave_request.approver_id`). With no manager, it goes to HR and the inbox flags it. A later change of manager doesn't re-route pending leave. When an approver's login is disabled, their pending leave moves to HR with the same flag.
- Managers **must not** receive pay or sensitive values in any response, including SSR HTML, hydration data and errors. Their queries don't join `pay_rate` or `employee_sensitive` at all.

## 4. Sensitive data

Sensitive data means pay, bank details, ID and tax numbers, and documents whose document kind is marked sensitive.

- **Masked by default.** This holds for an employee's own values too. Sensitive values are never in a page's first render or hydration data. The UI shows a mask (`•••• 4821`).
- **Reveal** is its own server function. It writes a `sensitive_view` row and commits before it returns the value. If the log write fails, nothing is returned.
- Revealed values live only in the client's state for that page and are dropped when the user leaves the page.
- Document downloads go through the app (authorised, logged, `Content-Disposition: attachment`), never through public or long-lived storage links.
- **Never** write sensitive values to application logs, traces, error reports or URLs.
- **At rest:** v1 stores them as plain text under RLS, with disk encryption from the hosting provider. Before the first paying client, values in `employee_sensitive` **must** also be encrypted by the app (AES-256-GCM with a per-company key wrapped by a key-management service). `field_change` never holds pay amounts or Bank and ID values: those rows record only that the field changed (the amount stays in `pay_rate`), so a reader of history can't leak them. This is flagged as a `shortcut:` in the migration.

## 5. Audit trail (field history and access log) and edit conflicts

- Every change to an employee, pay, leave or settings record writes one `field_change` row per changed field, in the same transaction. Each row records who changed it, who approved it, and the source (manual, import, self-service or system). The actor's display name is copied into the row (`changed_by_name`, `approved_by_name`, `viewed_by_name`) so history keeps its authors after they are purged. The privacy notice must say so.
- `field_change` and `sensitive_view` can't be updated or deleted (enforced by a database trigger). The only exceptions are the retention purge (§9), which may delete the purged person's rows and clear the actor ids on other people's rows, and the deletion of a closed company (§9), which deletes all of its rows.
- A **change request** is `pending`, `decided` (no proposed change still pending; each one is approved or declined) or `withdrawn`. If a field's current value no longer matches the old value a proposed change was made against, approving it shows the conflict callout, and approving anyway sets `overwrote_newer`.
- **Conflicts** (PRD: last save wins, with a warning): the client sends the `employee.version` it opened.
  - If the version has changed since, the server returns both values and the UI shows the conflict callout. Saving anyway sets `overwrote_newer = true` on the history rows.
  - Any section save bumps `version`.
- **Pay** is a dated series in `pay_rate`. A row whose `effective_date` falls in an already exported period is a back-dated adjustment.

## 6. Leave

- **Working days:** weekdays minus company holidays. The weekend is fixed at Saturday and Sunday in v1. The day count is fixed when the request is submitted and stored in `leave_request.days`. Whole days only in v1.
- **A request across months** stays one request. Its working days and unpaid days are stored per calendar month in `leave_request_month` at submit. Months roll up to each leave year's balance (29 Dec – 2 Jan) and to each pay period's unpaid days (30 May – 2 Jun). The app keeps the month rows summing to the request's totals.
- **Balance for a year:** `allowance + carried_over + adjustment − approved days`. Pending days are shown separately.
  - Leave years are calendar years in v1.
  - Carry-over runs on 1 January: if the type allows it, any unused balance becomes the next year's `carried_over`. There's no carry-over cap in v1 (PRD A4: no accrual formulas).
- **Not enough balance:** if the type allows it, the rest is booked as `unpaid_days`. Otherwise the request is blocked with an explanation.
- **Untracked leave types** (`yearly_allowance` null, such as sick leave) have no balance, carry-over or unpaid overflow. They only count days taken. If the type isn't paid, all its days are unpaid days in the export.
- **First-year allowance:** the type's yearly allowance is the default. HR can edit a starter's allowance for their first leave year (no pro-rata maths in v1).
- **A rehire's balances start fresh.** Nothing carries over from the earlier employment; HR can add an adjustment.
- **Overlaps:** blocked by the database (an exclusion constraint on pending and approved requests). The app catches the violation and links to the existing request.
- Declining needs a reason. Overrides (an HR admin deciding or re-dating leave whose approver on record is someone else) write to field history.
- **Withdrawn** = the employee pulls back a pending request. **Cancelled** = approved leave called off; its days return to the balance.
- Adding a company holiday later doesn't change the day count of existing requests. HR fixes those by editing the dates.

## 7. Payroll export (F4)

- **Period:** a calendar month in v1, stored as a date range so other periods can be added later.
- **Readiness check:** the system builds the period's data from the database:
  - pay in force
  - pay changes: one row per employee with the rate in force at period end, plus a pay-change column (old rate, new rate, effective date). The accountant prorates.
  - new starters and leavers
  - unpaid leave days
  - back-dated adjustments: a pay change dated in an already exported period appears as an adjustment line in the next export. The old period's "N changes since export" counter shows it for information only. A rate is back-dated when an Export of the period holding its effective date was made before the rate was entered; a first rate is not a change. The line is an extra CSV row after the Employees' rows (name, job title, how paid, old pay, new pay, effective date; "Pay" empty), written by the first Export of a later period and kept by re-exports of that period (`payroll_export.adjustments`). A mapping without "New pay" writes no line and leaves it pending. An Employee who has since left is listed on S16 as "Left".

  It also raises flags, such as missing bank details, no pay on record, or a pending leave request inside the period. Each flag links to its fix.
- **Column mapping (S17):** saved per company in `column_mapping` as an ordered list of `{source, header}`: which of the 16 fields the file holds, under which header, in which order. The first export redirects to `/payroll/columns` until one is saved; Reset to default saves the 16 defaults. Every save writes a `field_change` row (`column_mapping`, field `columns`) in the same transaction. The preview row shows pay, bank and ID cells as `••••`. A header HR types is escaped like any other cell.
- **Every export saves its column set and exact rows** in `payroll_export`, with the field behind each column (`sources`) and the employee behind each row (`employee_ids`; exports made before `0009` have none and are not compared).
- **Comparison (S16):** the Pay period is compared cell by cell with its baseline, the latest export of that period, else the latest of an earlier one (the design's "compared with October"). A cell is changed when the saved value differs from the one the file would hold now; an employee not in the baseline is new. "N changes since export" counts changed cells as S16 shows them (name or job title, pay, bank and ID, start or leave date, unpaid days; one per employee) plus new rows, so it never counts a `field_change` the file can't show. Pay, bank and ID cells only say "Changed"; other cells show old and new. Re-exporting shows the same differences before it runs.
- **Export history (S18):** `/payroll/exports` lists the newest 50 exports with their change count (only the newest export of a period is compared; older ones read "Replaced by a later Export"). `GET /payroll/exports.csv?id=<export>` (HR admin only, `PayrollExport`) returns the saved columns and rows, and writes a `sensitive_view` row (`payroll_export_again`, no employee) first.
- **CSV output:** RFC 4180, UTF-8 with a byte-order mark (so Excel opens it correctly), and numbers and dates in the company's format.
  - **Must** neutralise spreadsheet formula injection: any cell starting with `=`, `+`, `-`, `@`, tab or carriage return gets a leading `'`.
- **Sensitive values:** the screen (S16) stays masked; only the file holds full pay, bank and ID values. The Export is written to the access log (`sensitive_view`, field `payroll_export`, no employee) and to `field_change` in the same transaction as the saved `payroll_export` row, before the file is returned. The route is `GET /payroll.csv?m=YYYY-MM`, HR admin only (`authorize()`: `PayrollExport`), with no values in the URL or the application logs. With unresolved flags it redirects to S16's confirmation; `confirm=1` saves them in `flags_ignored`.
## 8. CSV import (F6)

- Upload limit: 2 MB and 1,000 rows. UTF-8 or UTF-8 with a byte-order mark. Comma or semicolon separators are detected automatically.
- Headers are matched to fields automatically (by name and common aliases), and HR confirms or fixes the matches.
- Each row is checked independently. Problems include missing required fields, bad dates or amounts, duplicate emails (within the file and against existing employees), unknown managers, and going over the 200-employee limit.
- Valid rows are imported in one transaction with `source = 'import'` in the history. Error rows stay in `import_row` and are fixed inline from the inbox.
- Managers referenced by name or email are linked after all valid rows are inserted, so file order doesn't matter.
- A downloadable template lists every field.

## 9. Offboarding, retention and data rights

- **Employment status is derived from dates, never stored:** `upcoming` before `start_date`, `employed`, `leaving` once `end_date` is set, `archived` after `end_date`. **Login status** is derived from `app_user`: none, invited (no password yet), active, disabled. There are no draft employees: a record exists once name, work email and start date are saved.
- **Offboarding** sets `end_date` and the reason (status becomes `leaving`). Cancelling it, through the last day, clears them; leave it cancelled and direct reports it moved stay as they are. HR can't confirm it while the person still has direct reports. Confirming cancels any pending or approved leave after the end date (written to field history); S13 lists it first. Leave that starts by the end date and ends after it blocks the confirm until its dates change, and no leave can be requested past the end date. S13 moves each direct report to a new manager (or none) as it confirms; leave already waiting on the leaver stays with them until their login is disabled, then goes to HR (§6). The end date is today or later. An HR admin who is leaving doesn't count as the one who stays (§3). The remaining balance is shown for HR to settle by hand.
- **Once the last working day is over** (scheduled job, in the company's time zone): login disabled, sessions ended, the record becomes read-only, and `delete_after = end_date + company.retention_months`. A missed day is caught up. Only HR can open an archived record. Every edit to it is refused, including changing or cancelling its leave; leave still pending then can be approved or declined, since the last pay period waits on it. Proposed changes still pending drop out of the inbox.
- **Purge** (scheduled job; a missed day is caught up):
  - From 30 days ahead, the HR inbox shows each upcoming deletion (§11), with a link to download the person's data.
  - On the date, in the company's time zone: runs `SET LOCAL app.purge = 'on'` and deletes the employee. Their history, documents, leave and user account are removed by cascade; their rows of imported files and their approver's notifications about them are deleted too. A direct report archived earlier but kept longer loses the link to them.
  - It then deletes their files from storage: the hourly sweep removes every stored file over a day old that no record points at. A storage failure is retried; it never blocks the database delete.
  - Past `payroll_export.rows` keep what was sent (a payroll record). They're deleted when the export is older than the retention period, except this and last month's, which the next export still needs.
- **Data download:** any user can download their own data as a zip containing JSON of their record, history, leave and requests, plus their documents. It's generated on request and streamed, never stored. An HR admin can generate the same download for an archived employee who asks for their data after leaving; it's logged in the access log.
- **Backups:** daily, with point-in-time recovery. The retention period isn't decided yet (§17); 35 days is the working target. A purged person disappears from backups when those age out. The decided period **must** be stated in the privacy notice.
- **Closing an account** (stated on P2): an HR admin closes it from S19 by typing the company's name, with the deletion date shown. In one transaction, `company.delete_on` is set 30 days ahead in the company's time zone, every login is disabled and every session ended. It can't be reopened in the app. On the date, a scheduled job deletes the company, its history included, and all its rows by cascade, then its files, and only then commits: nothing would find the files once the company's id is gone, so a storage failure keeps the company until the next hourly round. A missed day is caught up.

## 10. Scheduled jobs

These run hourly, take a Postgres advisory lock (so only one copy runs), and are safe to repeat.

| Job | Does |
|---|---|
| Last day | Disables logins and archives records once `end_date` is over |
| Retention purge | Deletes archived employees on their purge date, and exports past retention (§9) |
| Closed companies | Deletes a company and its files 30 days after its account is closed (§9) |
| Clean-up | Deletes expired sessions, invites and unfinished import jobs older than 30 days |
| Carry-over | Sets this Leave year's `carried_over` from last year's unused balance (§6); writes only what changed, so a late change to last year is carried too |

Each job runs once per company, with that company's `app.company_id` set.

## 11. Notifications and inbox

- The **inbox** is computed by a query over open work waiting on that person. HR admins: change requests, leave to decide, import rows to fix, Pay periods to export, current employees' documents whose `expires_on` is within 30 days (until that date passes), and employees to be purged within 30 days. Managers: leave from their direct reports. It isn't stored, so it can't drift. A Pay period is pinned from 5 days before its last day (in the Company's time zone) until it has an Export; only this month's and last month's, and none whose 5-day window opened before the Company was founded.
- **`notification`** is the per-person feed (decisions, declines, reminders). It's read when a page loads and on navigation. There's no push in v1.

## 12. Files

- Allowed types: PDF, JPEG, PNG, WebP and HEIC, up to 10 MB. The type is checked from the file's contents, not the extension or the browser's claim.
- Files are stored under random keys (`company_id/uuid`), never the uploaded filename. The original name is kept in the database for display.
- Antivirus scanning: should be added before the first paying client. In v1, files are only downloaded, never opened inside the app.

## 13. Non-functional requirements

| Area | Requirement |
|---|---|
| Performance | With 200 employees, server time at p95 under 300 ms for pages and server functions. The directory loads in one query and the inbox in a fixed number, with no N+1 queries. Measured by `scripts/load-test.mjs`: results below. |
| First load | Pages are readable and links work before WebAssembly finishes loading. WebAssembly bundle under 1 MB compressed. Release builds erase component types to stay under it ([ADR 0006](adr/0006-erase-components-in-release.md)). |
| Phones | Employee screens are usable on a mid-range phone on a slow 4G connection |
| Browsers | Last two versions of Chrome, Edge, Firefox and Safari (including iOS Safari) |
| Accessibility | WCAG 2.2 AA: automated axe checks in end-to-end tests, plus a manual keyboard and screen-reader pass for every key screen (design-system.md §8) |
| Security headers | Strict CSP (no inline scripts except those Leptos tags with the per-response nonce: hydration and streaming), HSTS, `X-Content-Type-Options`, `Referrer-Policy: same-origin`, `frame-ancestors 'none'` |
| Availability | Single region, one app instance, managed Postgres. Restart without data loss. No uptime target in the internal stage. |
| Shutdown | On SIGTERM the server takes no new connections and gives requests in flight and the job round 30 s to finish, then exits. The platform's stop timeout must be longer (35 s). |
| Time limits | A request gets 30 s, an upload or import 120 s, then a 503 and its transaction rolls back. A database statement gets 15 s (`statement_timeout`). |
| Database pool | Up to 10 connections, none kept open when idle (min 0), each closed after 5 minutes idle or 30 minutes in all, and 3 s to get one before the request fails. |
| Recovery | Recovery point under 5 minutes (point-in-time recovery); recovery time under 4 hours |

**Load test, 23 December 2026 (#225).** `scripts/load-test.mjs` against the release build, on a laptop with Postgres on the same machine: 200 Employees, 200 requests per endpoint, 10 at once. All 39 pages and server functions are within target, and none makes more queries at 200 Employees than at 20. The slowest, p95:

| As | Page or server function | p95 |
|---|---|---|
| HR admin | `/settings` | 122 ms |
| HR admin | `/payroll/exports` | 64 ms |
| HR admin | `/payroll.csv` | 45 ms |
| HR admin | `/` (inbox: 20 leave requests, 20 Proposed changes) | 29 ms |
| Manager | `/` (inbox: 19 leave requests) | 20 ms |

A host with its database across a network adds a round trip per query (the HR inbox makes 71), so run it again on the production host once it is chosen (§17).

## 14. Observability

- `tracing` with structured JSON logs. Each request has an id and records user id and company id, **never** names, emails or sensitive values.
- An error tracker (any Sentry-protocol service, `SENTRY_DSN`) receives scrubbed errors only: each error log line and panic, with its message and the request, user and company ids.
- An uptime monitor on `/healthz` alerts when it fails (README, Monitoring).
- Health endpoint `/healthz` checks the database connection.

## 15. Environments and deployment

- **Environments:** local (Postgres in Docker, files in a local folder), staging, and production.
- **Build:** `cargo leptos build --release` produces one container image.
- **Migrations:** `server migrate` (the sqlx migrator embedded in the binary) runs as the owner role before the new version starts.
- **Configuration:** environment variables only (database URLs for the app and owner roles, storage settings, session secret). Secrets come from the host's secret store and are never committed.
- **Hosting:** staging runs on Vercel (container), Neon (Postgres) and Cloudflare R2 (files), on free tiers ([ADR 0008](adr/0008-staging-on-vercel-neon-r2.md)). CI pushes the image to `ghcr.io` and migrates as the owner; Vercel builds and deploys `main` itself. Production plans are not chosen yet.

## 16. Testing

- **Unit:** leave day counting, balances, CSV parsing and escaping, permission rules (`authorize` gets a table-driven test for every row of §3).
- **Database:** `#[sqlx::test]` against real Postgres, including the RLS checks in `server/tests/check.sql`.
- **End to end:** Playwright for flows F1–F7 at desktop and phone sizes, with axe checks.
- **Runner:** `cargo nextest run` for unit and database tests (doctests, if any, still need `cargo test --doc`).
- **CI:** format, clippy, `cargo nextest run`, `sqlx prepare --check`, the end-to-end tests against the release build, and a dependency audit with `cargo audit`.

## 17. Open decisions

| Decision | Needed by |
|---|---|
| Production hosting provider and region (affects GDPR data residency), stated on P2; staging is Vercel, Neon and R2 in Singapore (ADR 0008) | Before the first paying client; soon |
| Backup retention period (§9), stated in the privacy notice. Check what the chosen production host keeps | Before the draft banner comes off P2 (#49) |
| Company responsible for the data, and its privacy contact address (P2, P3) | Before the draft banner comes off P2 and P3 (#49) |
| Notice given before early access ends (P3) | Before the draft banner comes off P3 (#49) |
| Liability and governing law (P3) | Before the draft banner comes off P3 (#49) |
| Key-management service for at-rest encryption (§4) | Before the first paying client |
| Antivirus scanning service (§12) | Before the first paying client |
| Configurable weekend and leave-year start | When a client outside Saturday/Sunday or calendar-year norms signs up |
| Whether `leptos-shadcn-ui` supports Leptos 0.8 well enough for dialogs and focus handling (ADR 0002) | First build sprint |
