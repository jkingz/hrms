# HRMS — UX brief

> Status: **Approved** (2026-11-22)
> Source: `requirements.md`. Requirement references appear in [brackets].

## Problem and user (from requirements)
HR admins at small businesses need one trusted place for employee records, leave and payroll prep, because spreadsheets, email and chat scatter sensitive data, cause errors and make every monthly payroll a manual chase. The primary user is the HR admin at a desktop, often also the office manager or owner. Secondary users are managers (approvals, direct reports, no salary) and employees (light self-service, mostly on phones).

## Concepts considered

| Concept | Idea | Outcome |
|---|---|---|
| A · Record Hub | Directory is home; everything lives on the person | **Used as the backbone (People)** |
| B · HR Inbox | Home is a queue of decisions | **Used as home** |
| C · Pay Period | The month is the frame; ends in close & export | **Rejected as the main model.** It over-indexed on the 4th-ranked job, and employees and managers don't think in periods. Its readiness check survives as the month-end inbox item. |

## Chosen concept: Inbox + Record Hub
- **Mental model:** "My inbox tells me what needs me. People is where the truth lives."
- **Home = Inbox:** every pending decision (leave requests, employee edits, expiring documents, import rows to fix, the month-end export) can be resolved in place.
- **People = Record Hub:** the employee profile is the single source of truth, with history on every change.
- **Month-end** is a pinned inbox item that opens a readiness check, then the export.
- **Day one:** an empty inbox shows the setup checklist, so it's never blank.

---

## 1. User journey map (HR admin)

| Stage | Goal | Actions | Thinks / feels | Pain points | Opportunities |
|---|---|---|---|---|---|
| 1. Sign up | Try it without a sales call | Create account, name the company | "Will this be another tool I abandon?" Cautious. | Long forms, card required | Two-field sign-up, straight into setup |
| 2. Setup (day one) | Get out of the spreadsheet | Set formats, leave types, holidays; import CSV; fix errors | "Please don't make me retype 40 people." Anxious. | Column mismatches, bad rows | Column auto-matching, partial import, row-level fixes [Edge: import] |
| 3. Invite team | Get people to do their own data entry | Invite staff; employees complete details on phone | "Will they actually fill it in?" Hopeful. | Chasing incomplete profiles | Completion status per person; inbox reviews their submissions |
| 4. Daily use | Keep things moving | Clear inbox; update records; check calendar | "What needs me today?" Busy, interrupted. | Context switching | Inline decisions with context; fast search |
| 5. Month-end | Hand clean data to payroll | Open export item; resolve flags; export CSV | "Did I miss a change?" Worried. | Missed changes, unpaid leave | Readiness check lists every change in the period [Job 4] |
| 6. Habit (day 100) | Trust it as the truth | Answer questions from the record; offboard; audit | "It's all here." Calm. | Stale data, forgotten expiries | Expiry reminders, history on every field [Should-have] |

Employee side (short): invite → complete profile on phone → request leave → see balance and decision → occasionally update details (HR approves) → download own data if needed.
Manager side (short): inbox shows team leave requests → check team calendar → approve or decline → view a direct report's profile (no salary).

---

## 2. User flows

### F1 · Update an employee record [Job 1, Scenario 1]
**Happy path**
1. HR searches by name (global search) or opens People.
2. Opens the profile and goes to the section (e.g. Pay).
3. Edits the section inline. For pay: new amount plus an **effective date**.
4. Saves. The change is confirmed in place ("Saved · effective 1 Dec").
5. The change appears in the field's history and is queued for the matching payroll period.

**Alternatives**
- 3a. The effective date is in the past: the change is marked as a back-dated adjustment in the export.
- 1a. HR arrives from an inbox item: the profile opens at the relevant section.

**Failure and recovery**
- Someone else changed the record since it was opened: a warning shows both values. HR keeps theirs or reloads [Edge: conflicts].
- Validation error (e.g. missing effective date): an inline message on the field, and nothing is lost.
- Sensitive field: it's masked. HR chooses **Reveal**, the reveal is logged, and the field re-masks when HR leaves the page [Privacy baseline].

### F2 · Add and onboard a new employee [Job 2, Scenario 2]
**Happy path**
1. HR chooses Add employee (from People).
2. Enters the minimum HR owns: name, work email, job title, department, manager, start date, employment type, pay.
3. Chooses Save & invite.
4. The employee gets an in-app invite link (shared by HR in v1, because there's no email) and opens it on their phone.
5. The employee sets a password and completes their personal, bank, ID and emergency details, then uploads documents.
6. The submission lands in HR's inbox: "Ana completed her profile". HR reviews and approves.
7. The profile shows as complete.

**Alternatives**
- 3a. Save without inviting: the record exists and the invite can be sent later.
- 5a. The employee skips some fields: the profile shows as incomplete, with what's missing.

**Failure and recovery**
- Invite link expired: the employee sees "Ask HR for a new link", and HR can resend from the profile.
- HR declines a proposed change (e.g. an unreadable ID scan): it goes back to the employee with a note, and they see it on their home screen.

> Decision: in-app notifications only, so HR delivers the invite link (copy link) in v1.

### F3 · Leave request and approval [Job 3, Scenario 3]
**Happy path (employee → manager)**
1. On their phone, the employee opens Request leave.
2. Picks the type and dates, and sees their balance before and after. Holidays and weekends aren't counted.
3. Adds an optional note and submits. The status shows as Pending.
4. The manager's inbox shows the request with context: dates, balance, and who else on the team is off.
5. The manager approves inline. The employee is notified and the balance updates.

**Alternatives**
- 5a. Manager declines, with a required reason, and the employee is notified.
- 5b. HR overrides (approves or declines, or edits the dates) from the leave request detail. The change is logged.
- 1a. HR records leave on someone's behalf from their profile.
- 3a. The employee cancels a pending or future request, and the balance is restored.

**Failure and recovery**
- Not enough balance: shown before submitting. The request can still be sent as unpaid leave if the policy allows; otherwise it's blocked with an explanation.
- Overlaps an existing request: blocked, with a link to the existing one.
- No manager assigned: the request goes to HR, and HR's inbox flags the missing manager.

### F4 · Month-end payroll export [Job 4, Scenario 4]
**Happy path**
1. A pinned inbox item appears near period end: "Payroll export · November".
2. HR opens the readiness check: pay changes, new hires, leavers, unpaid leave and back-dated adjustments in the period.
3. Flags are listed first (e.g. "2 people missing bank details") and each links to the fix.
4. HR reviews the summary and chooses Export CSV.
5. The first time, HR maps columns to their accountant's format. The mapping is saved for next time.
6. The CSV downloads, the period is recorded in export history, and the inbox item clears.

**Alternatives**
- 4a. Export with unresolved flags: allowed after a confirmation that lists them.
- 6a. Re-export a past period from export history. Changes since the last export are highlighted.

**Failure and recovery**
- A change arrives after export: the period shows "1 change since export" and offers a re-export.

### F5 · Offboard an employee [Job 5]
**Happy path**
1. From the profile, HR chooses Offboard.
2. Enters the last working day and reason, and sees remaining leave (for final pay).
3. Confirms. On the last day the login is revoked and the record becomes read-only, archived for the retention period.
4. Their final changes appear in that period's payroll export.

**Alternatives**
- 3a. Cancel offboarding before the last day.
- After the retention period, the record is scheduled for deletion. The inbox notifies HR in advance [Lifecycle].

**Failure and recovery**
- The person manages others: HR must reassign their reports before confirming.

### F6 · Day one setup and import [Scenario 5]
**Happy path**
1. Sign up (name, email, password, company name). The user becomes HR admin.
2. The inbox shows the setup checklist: company & formats → leave policy → holidays → import people → invite team.
3. Company & formats: currency, date and number format, retention period.
4. Leave policy: leave types, yearly allowance, carry-over on/off.
5. Holidays: add the company holiday list.
6. Import: upload a CSV → columns are matched to fields automatically, HR confirms or fixes the matches → preview shows valid rows and rows with errors.
7. Import the valid rows. Error rows stay in the inbox as "4 rows to fix", each fixable inline.
8. Invite: select people and send invites (copy links).

**Alternatives**
- Skip any step; it stays on the checklist.
- 6a. Add people manually instead.

**Failure and recovery**
- Wrong file type or empty file: a clear error and a downloadable template.
- Duplicate people (same email): flagged as errors in step 6.

### F7 · Employee proposes a profile edit [HMW 2, Approvals A6]
1. The employee edits their phone, address, bank or emergency details on their phone.
2. Submits. The profile shows "Pending HR review" on those fields.
3. The HR inbox shows the change as before → after. HR approves inline, or declines with a note.
4. The employee is notified and the history records who changed and who approved it.

---

## 3. Information architecture

### HR admin (desktop-first)
- **Global:** primary nav (Inbox, People, Leave, Payroll, Settings) · global search (people) · notifications indicator (the Inbox count) · account menu
- **Inbox** (home)
  - Setup checklist (day one)
  - Items: leave requests, change requests (including first-time profile details), expiring documents, import rows to fix, payroll export, deletion notices
- **People**
  - Directory (search, filter by department / status)
  - Add employee
  - Import
  - Employee profile → sections: Overview · Personal · Job · Pay · Bank & ID · Emergency · Documents · Leave · History
    - Contextual: Edit section, Reveal, Invite / Resend, Offboard
- **Leave**
  - Team calendar [Should-have]
  - Requests (all, filterable)
  - Request detail
- **Payroll**
  - Current period readiness check
  - Export (column mapping, download)
  - Export history
- **Settings**
  - Company & formats · Leave policy · Holidays · Users & roles · Data retention · Access log · Export column mapping

### Manager
Same app, with nav reduced to: **Inbox** (team requests) · **My team** (direct reports, no salary) · **Leave calendar** · **Me** (their own employee view).

### Employee (mobile-first)
- **Home:** leave balance, my requests, tasks ("Complete your profile", "Fix your ID scan")
- **Request leave**
- **My profile:** view, propose edits, pending states
- **Documents:** view, upload
- **Notifications**
- **Account:** download my data, sign out

Navigation model: HR and managers get a persistent side nav on desktop. Employees get a bottom tab bar on phones (Home · Leave · Profile · Notifications). Profile sections are in-page navigation (tabs or anchors), not separate pages.

---

## 4. Screen inventory (journey order)

Legend: **KEY** = a core job happens or a big decision is made · supporting = everything else

### Access and setup
**S1 · Sign up / Sign in** · supporting
- Purpose: get in. Serves Lifecycle.
- Primary: Create account / Sign in. Secondary: forgot password.
- Content: email, password, company name (sign up only).
- States: error (wrong credentials, email in use), loading.
- Obvious at a glance: it's quick, with no card required.

**S2 · Accept invite & set password** (employee, mobile) · supporting
- Primary: Set password & continue. Secondary: none.
- Content: company name, who invited you, password.
- States: expired link ("Ask HR for a new link"), error.
- Obvious: which company this is and that it's legitimate.

**S3 · Setup checklist** (the inbox's day-one state) · KEY
- Purpose: get out of the spreadsheet on day one. Serves Scenario 5 and HMW 5.
- Primary: the next unfinished step. Secondary: skip a step.
- Content: 5 steps with status, progress, time estimate per step.
- States: first-time (all open), partial, done (it collapses and the inbox takes over).
- Obvious: what's next and how close you are.

**S4 · Company, leave policy & holidays setup** (three short steps) · supporting
- Primary: Save & continue. Secondary: back, skip.
- Content: formats and retention; leave types, allowance, carry-over; holiday list.
- States: validation error, saved.
- Obvious: defaults are sensible and can be changed later.

**S5 · CSV import** (upload → match columns → review → done) · KEY
- Purpose: move existing data in. Serves Edge: import, Scenario 5.
- Primary: Import N valid rows. Secondary: download template, fix rows, re-upload.
- Content: matched columns (auto and needing attention), counts of valid and error rows, row-level errors.
- States: empty (drop zone + template), loading (parsing), error (bad file), partial success, success.
- Obvious: how many rows will import and exactly what's wrong with the rest.

**S6 · Invite team** · supporting
- Primary: Invite selected. Secondary: copy individual links.
- Content: people without logins, selection, link per person.
- States: empty ("Everyone's invited"), success.
- Obvious: who has and hasn't been invited.

### HR daily work
**S7 · Inbox** (home) · KEY
- Purpose: show and resolve everything that needs HR. Serves Job 3, Job 4, HMW 2 and 3.
- Primary: resolve the selected item (Approve / Review / Fix). Secondary: open the full record, filter by type.
- Content, in priority order: the pinned payroll export (when due) → items blocking others (missing manager, import errors) → approvals (leave, edits, profiles) → reminders (expiring documents, deletions).
- Each item: who, what, when, and the context needed to decide (e.g. balance and team overlap for leave; before → after for edits).
- States: first-time (setup checklist), empty ("You're up to date" + what's coming next), loading, error on action (item stays and is marked failed).
- Obvious: how many things need me, and which one first.

**S8 · People directory** · supporting
- Primary: Add employee. Secondary: import, search, filter, open profile.
- Content: name, job title, department, manager, status (active, incomplete, invited, offboarding, archived).
- States: empty (import or add), no search results, loading.
- Obvious: who is incomplete or needs attention.

**S9 · Employee profile** · KEY (hero)
- Purpose: the single source of truth for a person. Serves Job 1, HMW 1 and 4.
- Primary: Edit (per section). Secondary: Reveal sensitive field, view history, invite/resend, offboard, record leave.
- Content, in priority order: identity header (name, title, department, manager, status, completeness) → Overview (key facts, pending items) → Job → Pay → Personal → Bank & ID (masked) → Emergency → Documents (with expiry) → Leave (balances, upcoming) → History.
- States: incomplete (what's missing), proposed changes from the employee (marked on the field), editing, saved, conflict warning, archived (read-only banner, deletion date), loading, error.
- Obvious: this is current, where each value came from and when it last changed, and what's hidden.
- Manager variant: no Pay, no Bank & ID, read-only.

**S10 · Field / record history** (panel within S9) · supporting
- Primary: none (read). Secondary: filter by section.
- Content: each change with who, when, before → after, approved by, and effective date.
- States: empty ("No changes since created on …").
- Obvious: an unbroken trail.

**S11 · Add employee** · KEY
- Primary: Save & invite. Secondary: Save without invite, cancel.
- Content: name, work email, title, department, manager, start date, employment type, pay + effective date.
- States: validation, duplicate email, success (with the invite link to copy).
- Obvious: HR enters only what HR owns, and the employee does the rest.

**S12 · Review change request** (detail opened from the inbox) · KEY
- Primary: Approve. Secondary: decline with a note, open profile.
- Content: field-by-field before → after, uploaded documents preview.
- States: approved, declined, already handled by someone else.
- Obvious: exactly what changes if I approve.

**S13 · Offboard** · KEY
- Primary: Confirm offboarding. Secondary: cancel.
- Content: last working day, reason, remaining leave, direct reports to reassign, what will happen (login revoked, archived until [date]).
- States: blocked (reports not reassigned), scheduled, error.
- Obvious: the consequences and the dates.

### Leave
**S14 · Team leave calendar** · supporting [Should-have]
- Primary: open a request. Secondary: filter by team, switch month.
- Content: who's off when, pending vs approved, holidays.
- States: empty month, loading.
- Obvious: overlaps and coverage.

**S15 · Leave request detail** · KEY
- Primary: Approve (manager) / Override (HR). Secondary: decline with reason, edit dates (HR).
- Content: person, type, dates, days counted, balance before → after, note, team overlap, status history.
- States: pending, approved, declined, cancelled, overridden.
- Obvious: whether approving causes a problem.

### Payroll
**S16 · Payroll readiness check** · KEY
- Purpose: make month-end a quick check. Serves Job 4, HMW 3.
- Primary: Export CSV. Secondary: fix a flag, view a change.
- Content, in priority order: flags to fix → summary counts → changes by type (pay changes, new hires, leavers, unpaid leave, back-dated adjustments) with people and amounts.
- States: no changes ("Nothing changed in November"), flags present, ready, exported, changed since export.
- Obvious: is this period clean, and what's different from last month.

**S17 · Export column mapping** (first export, editable later) · supporting
- Primary: Save mapping & export. Secondary: reset to default.
- Content: our fields → their column names, order, preview row.
- States: first-time, saved mapping.
- Obvious: what the accountant will receive.

**S18 · Export history** · supporting
- Primary: Download again. Secondary: view changes since export.
- Content: period, exported by, date, row count, changed-since flag.
- States: empty ("No exports yet").

### Settings
**S19 · Settings** (company & formats, leave policy, holidays, users & roles, retention) · supporting
- Primary: Save (per section). Under Company & formats: Close account, confirmed by typing the company's name, with the deletion date shown (#224).
- States: saved, validation error, change affects existing balances (warning).
- Obvious: what each change affects.

**S20 · Access log** · supporting [Privacy baseline]
- Primary: none (read). Secondary: filter by person or viewer, export.
- Content: who revealed which sensitive field of whom, when.
- States: empty.

### Employee (mobile)
**E1 · Employee home** · KEY
- Primary: Request leave. Secondary: open a task, view a request.
- Content: tasks (complete profile, fix document) → leave balances → my requests and their status → upcoming holidays.
- States: first-time (complete your profile), empty requests, loading.
- Obvious: my balance and anything I need to do.

**E2 · Request leave** · KEY
- Primary: Submit request. Secondary: cancel.
- Content: type, dates, days counted, balance after, note.
- States: insufficient balance, overlap, submitted.
- Obvious: how many days this uses and what's left.

**E3 · My profile** (view and propose edits, including first-time completion) · KEY
- Primary: Submit for review. Secondary: upload document.
- Content: my details by section, fields pending review, fields returned by HR with notes.
- States: incomplete, pending, declined with note, approved.
- Obvious: what's pending and what HR needs from me.

**E4 · Documents** · supporting
- Primary: Upload. Secondary: view.
- States: empty, uploading, too large / wrong type, expiring soon.

**E5 · Notifications** · supporting
- Content: decisions on leave and edits, tasks.
- States: empty.

**E6 · Account & my data** · supporting
- Primary: Download my data. Secondary: sign out, change password.

### Requirement trace
- All must-haves are served: records (S9), audit trail (S10), roles (IA), self-service (E1–E6), leave (S14, S15, E2), payroll export (S16–S18), CSV import (S5), setup and invites (S3, S4, S6), notifications (S7, E5), offboarding (S13), privacy baseline (S9 reveal, S20, E6), conflicts (S9).
- Should-haves: team calendar (S14), expiry reminders (S7, S9, E4).
- **Additions approved:** (1) "changed since export" and re-export, (2) back-dated pay adjustments flagged in the export, (3) auto-matching columns on import.
- **Invite delivery:** copy link, decided by HR (see F2).

---

## 5. Hero screen
**Chosen: S9 · Employee profile.** It carries job #1 and the core promise ("one trusted record"). It also holds the hardest design problems: dense data, masked sensitive fields, inline editing, pending states and history. Solving it sets the design language for density, typography, forms and trust signals that every other screen reuses.

The alternative is **S7 · Inbox**: it's home and the hybrid's distinctive idea, but it's mostly a list, so it would set less of the language. Design it second.

## 6. UX principles
1. **The record is the truth.** Every value shows when it last changed and by whom. Nothing changes silently.
2. **Decide in place.** Every inbox item carries the context needed to decide without leaving the inbox.
3. **Sensitive by default.** Salary, bank details and ID are hidden until deliberately revealed, and every reveal is logged.
4. **Never a blank page.** Every empty state says what goes there and offers the next step.
5. **Confirm only what can't be undone.** Saves are instant and reversible through history. Offboarding, declining and exporting with flags ask first.

### Voice and tone
Calm, plain and specific. Use second person ("You're up to date"). Give exact dates, amounts and counts ("2 people are missing bank details", not "Some issues found"). Avoid HR jargon and exclamation marks. Errors say what happened and what to do next, and never blame the user.

## Public homepage (added 2026-11-24)
From `requirements.md` § Public homepage. Screens P1–P3, flows F8–F9.

### Concepts considered
| Concept | Idea | Outcome |
|---|---|---|
| A · The Month | Follow one month of HR day by day: import, raise, leave, export | Rejected: the long scroll flattens the ranked messages and buries payroll; most sections to build |
| B · The Record | The page is one real employee record (S9), annotated with three callouts | **Chosen** |
| C · Sheets → HRMS | Before/after pairs against the visitor's spreadsheet | Rejected: the "before" images would be invented, which breaks honest proof, and the pain framing drifts pushy. Its spreadsheet line is kept in words |

**Chosen: B + C's line.** The headline names the spreadsheet in words; the real S9 record carries the three messages (record, privacy, payroll).

### Journey map (visitor)
| Stage | Goal | Actions | Thinks / feels | Pain | Opportunity |
|---|---|---|---|---|---|
| Arrive | "What is this?" | Reads headline | Wary: "another HR tool" | Generic SaaS fog | A spreadsheet line they recognise, plus the real record |
| Inspect | "Would I trust it?" | Scans record and callouts | Curious, then relieved | Can't tell if it's real | Real screen, salary masked in the picture |
| Doubt | "What's the catch?" | Looks for price and limits | Sceptical | Hidden costs, sales calls | "Free while in early access", What HRMS isn't |
| Decide | "Try it" | Create account | Low commitment | Long forms | S1 is short; setup comes later in S3 |
| Return | Get to work | Opens `/` | — | A landing page in the way | Signed in → S7 or E1, as today |

### F8 · Evaluate and sign up [Homepage scenarios 1–3]
1. Open `/` signed out.
2. Headline: one record instead of spreadsheets.
3. S9 record, callout 1 (one trusted record).
4. Callout 2: salary masked, every change logged.
5. Callout 3: changes flow into the month-end export (S16 rows).
6. Create account, with "Free while in early access" beside it.
7. S1 sign up → S3 setup.
- **Alternatives:** Create account straight from the hero at step 2; scroll to What HRMS isn't, then the final Create account; open Privacy (P2) and return; existing users take Sign in → S1 in sign-in mode.
- **Failure:** screenshots don't load → each has alt text saying what it shows, and the callout text stands alone. No JavaScript → the page is server-rendered and every link works.

### F9 · Wrong door [Homepage scenarios 4–5]
- Invited employee: the line "Invited by your company? Use the link in your invite" tells them not to sign up. If they sign up anyway, S1's existing behaviour applies (out of scope).
- Signed-in user at `/`: sees S7 or E1 directly, as today.

### Information architecture
- `/`: signed out → **P1**; signed in → S7 or E1 (unchanged).
- Global header (P1–P3): wordmark (→ `/`), Sign in, Create account.
- Footer: Privacy (P2), Terms (P3), Sign in.
- No other navigation. P1 is one scroll, short enough to need no in-page menu.

### Screen inventory
**P1 · Homepage** · KEY
- Purpose: understand, trust, sign up (F8).
- Primary: Create account (hero and end). Secondary: Sign in, Privacy.
- Content, in priority order: 1. headline with the spreadsheet line, Create account and "Free while in early access"; 2. the S9 record, large, salary and ID masked; 3. callout 1, the record: one place per person, employees fill in their own details from their phone; 4. callout 2, privacy: masked fields, audit trail, deletion after retention; 5. callout 3, payroll: S16 export rows with changes marked; 6. supporting lines: leave requests and approvals, day-one spreadsheet import; 7. What HRMS isn't; 8. "Invited by your company?" line; 9. final Create account; 10. footer.
- States: server-rendered, so it arrives complete; images reserve their space (no layout shift). Image failure → alt text and callout carry the point. No empty or success state. First-time and returning visitors see the same page; signed-in users never see it.
- Obvious at a glance: a real product, careful with salary data, free to try.

**P2 · Privacy policy** · supporting
- Primary: back to the homepage. Content: "Draft, not legal advice" banner, what's stored, who sees it, retention and deletion, no tracking. State: draft until reviewed (open question in requirements).

**P3 · Terms** · supporting
- Same as P2, also marked draft.

### Requirement trace
Every homepage requirement maps to P1–P3 or F8–F9; none is unserved. Deliberately absent: feature grid, testimonials, pricing table (out of scope).

### Hero screen
**P1.** It's the only key screen, and its centrepiece is S9, which already set the design language, so P1 extends that language rather than inventing one.

### UX principles (homepage)
1. **Show the real screen, not a claim.** Every message points at something you can see in the app.
2. **Privacy is visible.** Masked values appear in every screenshot.
3. **Say what it isn't.** Limits are stated as plainly as features.
4. **One way in.** The only invitation is Create account; no secondary sales paths.
5. **The page is the app's first screen.** Same tokens and voice, so stepping into S1 feels continuous.

**Voice:** the app's voice (above). Short, second person, no superlatives, no exclamation marks, no "revolutionise". Placeholder headline for the owner to edit: *"Your people's records, in one place you can trust. Not three spreadsheets and a chat thread."*
