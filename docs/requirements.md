# HRMS — Requirements

## Summary
A responsive web HR system for small businesses (10–200 staff) that run HR on spreadsheets, email and chat today. It gives HR admins one trusted place for employee records, leave and payroll prep, with light self-service for employees and approvals for managers. It starts as a portfolio piece and internal tool used by a real team, and is designed multi-tenant so it can grow into a production product sold to clients.

## Problem framing
### Problem statement
HR admins at small businesses need one trusted place for employee records, leave and payroll prep, because spreadsheets, email and chat scatter sensitive data, cause errors and make every monthly payroll a manual chase.

### Primary user snapshot
The HR admin, often also the office manager or owner, at a 10–200 person company. Works at a desktop and juggles HR alongside other duties.
- **Jobs:** keep records accurate, onboard and offboard people, track leave, hand clean data to payroll.
- **Worries:** getting pay wrong, leaking salary or ID data, losing track of who changed what, the month-end chase.

### Key scenarios
1. **The update:** an employee gets a raise. HR opens their record, changes the pay with an effective date, and the change is logged and flows into next month's payroll export.
2. **The new hire:** someone starts Monday. HR creates the record, invites them, and the employee fills in their own personal, bank and emergency details from their phone.
3. **The leave request:** an employee requests 3 days on their phone. The manager sees the team calendar and approves, and the balance updates for everyone.
4. **Month-end:** HR exports the payroll CSV, which already includes this month's changes and unpaid leave, and sends it to the accountant with no spreadsheet work.
5. **Day one:** HR signs up, sets leave types and holidays, imports the old spreadsheet, fixes 4 flagged rows and invites the team.

### How might we
1. …make the employee record the single source of truth that people trust over their old spreadsheet?
2. …move data entry from the HR admin to the employees themselves without losing accuracy?
3. …make month-end payroll prep a quick check instead of a chase?
4. …let people see and change sensitive data only when they must, and make every change traceable?
5. …make leaving spreadsheets painless enough on day one that the team doesn't drift back?

## Problem
Small businesses keep HR data in Excel or Google Sheets, plus email and chat. Records are scattered and go out of date, sensitive data (salary, bank, ID) is shared loosely, leave is tracked by hand, and month-end payroll prep means chasing changes across sources. The first priority is a single trusted employee record, because leave and payroll both depend on it.

## Goals and success metrics
- **Internal stage (now):** every employee record lives in the app, every leave request goes through it, and at least one payroll export runs with no spreadsheet involved.
- **Portfolio:** real internal usage provides case-study evidence of the UX thinking.
- **Later:** production-ready for paying clients.
- **Business model (future):** per-employee monthly subscription.

## Users
### Primary user
HR admin (often also the office manager or owner).

### Secondary users
- **Manager:** approves leave and views their direct reports.
- **Employee:** light self-service.

### Roles and permissions
Two stored roles, HR admin and Employee. Manager is a relationship, not a role: anyone with direct reports, including an HR admin (ADR 0003). Terms follow [GLOSSARY.md](../GLOSSARY.md).

| Who | Can |
|---|---|
| HR admin | Everything in their company: records, pay, documents, setup, import/export, approvals and overrides, offboarding |
| Manager (relationship) | View direct reports only, **without salary**. Approve or decline their leave. See the team leave calendar. |
| Employee | View own profile, request leave, upload documents, send change requests for own details (HR approves), download own data |

Approvals: leave goes employee → manager, and HR can override. Employee profile edits go to HR for approval.

### Context of use
- HR admin: desktop, focused admin sessions, frequent record updates, monthly payroll prep.
- Employees: mostly on phones, short visits (request leave, check balance, update details).
- Accessibility: **WCAG 2.2 AA**.

## Core jobs (ranked)
1. Find and update an employee's record (role, pay, contact details, documents)
2. Add and onboard a new employee
3. Approve and track leave across the team
4. Prepare the monthly payroll export
5. Offboard someone who's leaving

## Scope
### Must have
- Employee records: personal, job, pay, emergency contacts, documents
- Full audit trail of every record change (who, what, when)
- Roles: HR admin, manager, employee, with the permissions above
- Employee light self-service (profile view, leave requests, document upload, edits needing approval)
- Leave: configurable types, yearly allowance, carry-over on/off, company holidays, request and approval flow, balances
- Payroll prep: CSV export of pay, changes and unpaid leave for the period, with mappable columns
- CSV import of existing employee data, with a row-level error report
- Self-serve company setup and staff invites
- In-app notifications
- Offboarding: archive, retention period, then deletion
- Privacy baseline: strict role-based access, masked sensitive fields, logging of sensitive-data views, employee data download
- Multi-tenant data model (launches with one company)

- Public homepage at `/` (see [Public homepage](#public-homepage))

### Should have
- Team leave calendar
- Document expiry reminders (visas, contracts)

### Won't have (this version)
- Payroll calculation and payslips
- Time tracking, timesheets, clock-in
- Performance reviews, goals, training records
- Recruiting, benefits
- Native mobile apps
- Integrations, email notifications, calendar sync, SSO
- Multiple languages
- Country-specific labour or tax rules
- Org chart and HR reports (candidates for later)

## Content and data
- **Employee record:** personal details, job (title, department, manager, start date, employment type), pay (amount, frequency, effective date), bank details, ID numbers, emergency contacts, documents (PDF/images, max 10 MB each).
- **Leave:** types, allowances, carry-over setting, holidays, requests, balances.
- **Company settings:** date, currency and number formats, leave policy, holidays, retention period.
- **Created by:** HR admin (most data), employees (own personal, bank and emergency details, via approval), managers (approval decisions).
- **Sources:** manual entry and CSV import from existing spreadsheets.
- **Sensitive:** salary, bank details, ID numbers and personal documents get the strictest access, are masked until revealed, and every view is logged.
- **History:** every change is kept in an audit trail.

## Platform and integrations
- Responsive web app: desktop-first for HR, phone-friendly for employees.
- No integrations in v1. Data moves in and out by CSV only.
- In-app notifications only.

## Constraints
- No fixed deadline.
- Tech stack: Rust (Leptos, axum, Postgres). See docs/adr/0001 and docs/trd.md.
- Generic: no country rules. Leave types, holidays and the export format must be configurable.
- Must be credible as production-ready: multi-tenant, privacy baseline, WCAG 2.2 AA.
- Retention and deletion should satisfy privacy laws such as GDPR.

## Brand and tone
- Personality: calm, trustworthy, clear, efficient
- Must never feel: not specified. Implied: not careless with sensitive data, not cluttered for busy admins.
- References (liked / disliked): none given. Later phases will propose some for the user to react to.
- Competitors: none named. Known space: BambooHR, Gusto, Rippling, Deel.

## Lifecycle
- **Onboarding (company):** the first user signs up and becomes HR admin, sets up the company, leave types and holidays, imports the CSV, and invites staff.
- **Onboarding (employee):** invited by HR, completes their own details on a phone.
- **Returning use:** HR updates records and runs a monthly export. Employees make occasional leave requests and check balances.
- **Notifications:** in-app only (leave requests and decisions, change requests, expiring documents).
- **Leaving:** login revoked, record read-only for the retention period, then deleted.
- **Data rights:** employees can download their own data.

## Edge cases and states
- **Empty states:** every list and page explains what goes there and gives the next action.
- **CSV import errors:** row-by-row report. Valid rows import and the user fixes the rest.
- **Edit conflicts:** last save wins, with a warning if the record changed since it was opened. The audit trail records both.
- **Limits:** up to 200 employees per company, files up to 10 MB (PDF and images).
- **Formats:** English only. Date, currency and number formats are set per company.
- **Permissions:** managers never see salary. Sensitive fields are masked until revealed.

## Public homepage
Added 2026-11-24, after the product screens were approved. A single public page at `/` for signed-out visitors.

### Problem statement
HR admins at small companies who are evaluating tools need to see quickly and honestly what HRMS does with their people's data, because they're switching away from spreadsheets and the risk they fear most is getting pay or privacy wrong.

### Primary visitor snapshot
An HR admin, office manager or owner at a 10–200 person company, at a desk and often between other tasks, who arrived from a link or a search.
- **Jobs:** understand what it does in under a minute, judge whether it's safe, decide whether to try it.
- **Worries:** another tool that's hard to move into, sensitive data handled carelessly, hidden costs, being pushed into a sales call.

### Key scenarios
1. **The skim:** an admin opens the page from a link and sees the record, payroll and privacy story in real screens. They click Create account and land in S1.
2. **The sceptic:** an admin worried about salary and ID data scrolls to the privacy part, sees the masked fields and the audit trail, and reads what HRMS isn't. They decide it's honest.
3. **The cost check:** the admin wonders what it costs, sees "Free while in early access" beside the button, and signs up without having to look for a pricing page.
4. **The wrong door:** an invited employee arrives from a search, reads "Invited by your company? Use the link in your invite", and doesn't create a second company.
5. **The returning user:** a signed-in user opens `/` and sees S7 Inbox or E1 Employee home, as today.

### How might we
1. …show the product's value through its real screens rather than claims?
2. …make privacy something visitors see working, not something they're promised?
3. …be honest about the product's early stage and what it doesn't do, and turn that into trust?
4. …make the page feel like the first screen of the app, so signing up feels like stepping inside?

### Requirements
- **Audience:** HR admins evaluating the product. The page is a real product page, and it is itself the portfolio piece: nothing on it addresses reviewers.
- **Primary action:** Create account (leads to S1). A secondary Sign in link. Beside the button, a small note: "Free while in early access". No pricing section.
- **Messages (ranked):** 1. One trusted record instead of spreadsheets. 2. Month-end payroll export without the chase. 3. Privacy: masked salary and ID data, an audit trail, deletion after retention. Employee self-service, leave and the day-one import appear only as short supporting lines.
- **Honesty:** claims cover only what the product does. No customer logos, numbers, quotes or testimonials until real ones exist. A short "What HRMS isn't" list (no payroll calculation, no time tracking, and so on; see Won't have).
- **Visuals:** real screens from `designs/final/` with the fictional sample company and dates (Sat 22 Nov 2025). Salary and ID values are masked, as in the app.
- **Scope:** one page, plus footer links to a privacy policy and terms. No other marketing pages, changelog, FAQ page or "what's new" section.
- **Tone:** the app's personality (calm, trustworthy, clear, efficient). It must never feel like generic SaaS (gradients, stock photos, "revolutionise your HR") or pushy (countdowns, pop-ups, chat widgets).
- **Visual system:** the locked tokens (`designs/tokens.css`), with a larger, more expressive type scale allowed for marketing. Distinct from BambooHR, Gusto and Rippling.
- **Name:** "HRMS" as a placeholder wordmark, kept in one place so it is easy to rename.
- **Platform:** desktop first, fully responsive. Served by the Leptos app as a server-rendered `/` route, under the same CSP.
- **States:** `/` already shows a signed-in user their home (S7 or E1) and signed-out visitors a stub with Sign in and Create account links (`app/src/lib.rs` `HomePage`). The homepage replaces that stub; signed-in users are unchanged. Invited employees see a quiet line: "Invited by your company? Use the link in your invite".
- **Privacy:** no analytics, tracking or cookie banner.
- **Accessibility:** WCAG 2.2 AA, reduced motion respected, readable at 200% zoom.
- **Success:** not measured for now.
- **Copy:** drafted by the designer from this document, then edited by the owner.

## Assumptions (signed off)
- A1: The internal team is small (about 5–20 people, 1–3 managers). The design must still work for 200.
- A2: Empty states explain what goes there and give the next action.
- A3: Limits are 200 employees per company and 10 MB per file (PDF and images).
- A4: Leave rules are configurable types, yearly allowance, carry-over on/off and a holiday list. No accrual formulas.
- A5: Payroll export is a CSV of pay, changes and unpaid leave per period, with mappable columns.
- A6: Leave goes employee → manager, with HR override. Employee profile edits go to HR for approval.
- A7: No references given. Later phases propose some.

## Open questions
- Exact internal team size (assumed in A1).
- Privacy policy and terms text for the public homepage: who writes and reviews it before outside companies sign up. Until then, placeholder pages marked "Draft, not legal advice".
- Country of the first paying client, which will bring local leave, tax and payroll requirements.

## Decision log
| Decision | Options considered | Chosen | Why |
|---|---|---|---|
| Target market | Small biz / mid-size / internal / other | Small businesses, 10–200 staff | Clearest pain, smallest useful scope |
| Main daily user | HR & managers / employees / both | HR admins and managers | Admin workload decides success |
| v1 focus | Records / leave / payroll / all | Employee records | Leave and payroll depend on it |
| Payroll | Prep & export / full payroll / none | Prep and export only | Avoids tax rules and legal liability |
| Region | Own country / generic / target market | Generic, configurable | No country rules yet |
| Tenancy | Multi-tenant / single / later | Multi-tenant model, launch with one | Retrofitting tenant separation is painful |
| Success | Demo / real use / both | Real internal use plus portfolio | Real usage is case-study evidence |
| Roles | 3 roles / + owner / + accountant | HR admin, manager, employee (later: 2 roles + manager relationship, ADR 0003) | Smallest set covering approvals and self-service |
| Employee self-service | Light / none / full | Light, edits need HR approval | Takes data entry off the admin |
| Devices | Desktop HR + mobile staff / all desktop / all mobile | Desktop HR, mobile employees | Typical small-business pattern |
| Manager visibility | Reports no salary / with salary / everyone | Direct reports, no salary | Safest for sensitive data |
| Accessibility | AA / best effort / stricter | WCAG 2.2 AA | Production and client expectation |
| Record contents | Core / + performance / + training | Core plus documents | What small businesses actually keep |
| Change history | Full / job & pay / none | Full audit trail | Trustworthy pay data |
| Time tracking | Leave only / timesheets / clock-in | Leave only | Keeps v1 focused |
| Data migration | CSV / manual / both | CSV import | Sheets are today's workaround |
| Platform | Responsive web / web + native / desktop | Responsive web | One codebase fits both contexts |
| Integrations | None / email / calendar / SSO | None, CSV only | Generic and country-free |
| Personality | Calm-trustworthy / warm / bold | Calm, trustworthy, clear, efficient | Sensitive data, busy admins |
| Company setup | Self-serve / by hand / both | Self-serve | Fits a future product |
| Notifications | In-app / + email / none | In-app only | Matches no integrations |
| Import errors | Partial + report / reject all / import & flag | Partial import with row report | Partial success beats rejection |
| Edit conflicts | Last save + warning / locking / ignore | Last save wins with warning | Simple; audit trail covers the rest |
| Offboarding | Archive + retention / forever / delete | Archive, retain, then delete | Legal retention plus privacy law |
| Security | Strict baseline / RBAC only / minimal | Strict baseline | Credible production readiness |
| Language | English + per-company formats / multi / fixed | English, per-company formats | Generic without translation cost |
| Business model | Per-employee / flat / one-off / later | Per-employee monthly | Standard for small-business HR |
| Should-haves | Org chart / expiry reminders / leave calendar / reports | Leave calendar, expiry reminders | Cheap and remove real pain |
| Homepage audience | HR admins / portfolio reviewers / both | HR admins | Same story as the product; the page is the portfolio piece |
| Homepage action | Create account / demo / waitlist / none | Create account, with "Free while in early access" | Self-serve setup already exists; answers cost without a pricing page |
| Homepage proof | Product facts only / internal case study / placeholders | Product facts only | Invented social proof breaks a calm, trustworthy brand |
| Homepage visuals | Real screens / illustrations / words | Real screens, masked data | Honest, and shows the privacy promise in action |
| Homepage hosting | Leptos route / static site / later | `/` in the Leptos app | No second stack; same CSP and tokens |
