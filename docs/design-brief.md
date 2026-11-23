# HRMS — Design brief (handoff to UI)

Self-contained. Full detail lives in `requirements.md` and `ux-brief.md`.

## Product
A responsive web HR system for small businesses (10–200 staff) that run HR on spreadsheets, email and chat today. It gives HR admins one trusted place for employee records, leave and payroll prep. Managers approve leave for their direct reports, and employees do light self-service on their phones. It starts as a portfolio piece and internal tool, and is built multi-tenant so it can become a production product.

**Problem statement:** HR admins at small businesses need one trusted place for employee records, leave and payroll prep, because spreadsheets, email and chat scatter sensitive data, cause errors and make every monthly payroll a manual chase.

## Users and context
- **HR admin (primary):** at a desktop, often also the office manager or owner. Busy and interrupted, worried about pay mistakes and data leaks. Sees everything.
- **Manager:** desktop or phone. Approves leave and sees direct reports only, **never salary, bank or ID data**.
- **Employee:** mostly on a phone, short visits. Requests leave, checks balances, completes and proposes edits to their own details (HR approves).

## Concept: Inbox + Record Hub
- **Mental model:** "My inbox tells me what needs me. People is where the truth lives."
- **Home = Inbox:** every pending decision, resolvable in place, with the context needed to decide.
- **People = Record Hub:** the employee profile is the single source of truth, with history on every change.
- **Month-end** is a pinned inbox item that opens a payroll readiness check, then the CSV export.
- **Day one:** an empty inbox shows the setup checklist.

## Core flows (condensed)
1. **Update record:** search → profile → edit section inline → (pay: amount + effective date) → save → logged in history and queued for payroll. Shows a conflict warning if the record changed meanwhile. Sensitive fields are masked; Reveal is logged.
2. **Onboard:** Add employee (HR-owned fields only) → Save & invite → HR copies the invite link → the employee sets a password and completes details on their phone → the submission lands in the inbox → HR approves.
3. **Leave:** employee picks type and dates and sees the balance before → after → submits → the manager's inbox shows it with team overlap → approve inline, or decline with a reason. HR can override.
4. **Payroll export:** inbox item "Payroll export · [Month]" → readiness check (flags first, then pay changes, new hires, leavers, unpaid leave, back-dated adjustments) → Export CSV → column mapping the first time → download → history. Shows "changed since export" with re-export.
5. **Offboard:** profile → Offboard → last day, reason, remaining leave, reassign reports → confirm → login revoked, read-only and archived for the retention period, then deleted.
6. **Day one:** sign up → checklist: company & formats → leave policy → holidays → CSV import (auto-matched columns, valid rows import, error rows fixed inline) → invite team.
7. **Employee edit:** edit own details → "Pending HR review" → inbox shows before → after → approve or decline with a note.

## Navigation
- **HR admin (desktop):** persistent side nav: Inbox · People · Leave · Payroll · Settings. Global people search, inbox count, account menu. Profile sections are in-page tabs or anchors.
- **Manager:** Inbox · My team · Leave calendar · Me.
- **Employee (phone):** bottom tab bar: Home · Leave · Profile · Notifications. Account sits under Profile.

## Screen inventory (journey order)
| # | Screen | Primary action | Content priority | Type |
|---|---|---|---|---|
| S1 | Sign up / Sign in | Create account / Sign in | Email, password, company | supporting |
| S2 | Accept invite (mobile) | Set password & continue | Company, inviter, password | supporting |
| S3 | Setup checklist (inbox day one) | Next unfinished step | 5 steps, status, progress | KEY |
| S4 | Company / leave policy / holidays | Save & continue | Formats, retention; types, allowance, carry-over; holidays | supporting |
| S5 | CSV import | Import N valid rows | Column matches → valid / error counts → row errors | KEY |
| S6 | Invite team | Invite selected | People without logins, links | supporting |
| S7 | **Inbox** (home) | Resolve selected item | Pinned payroll → blockers → approvals → reminders; each with decision context | KEY |
| S8 | People directory | Add employee | Name, title, dept, manager, status | supporting |
| S9 | **Employee profile** | Edit (per section) | Header (identity, status, completeness) → Overview → Job → Pay → Personal → Bank & ID (masked) → Emergency → Documents → Leave → History | KEY · **HERO** |
| S10 | History panel (in S9) | — | Who, when, before → after, approver, effective date | supporting |
| S11 | Add employee | Save & invite | HR-owned fields, pay + effective date | KEY |
| S12 | Review submission / edit | Approve | Field before → after, documents | KEY |
| S13 | Offboard | Confirm offboarding | Last day, reason, leave left, reports to reassign, consequences | KEY |
| S14 | Team leave calendar | Open request | Who's off, pending vs approved, holidays | supporting |
| S15 | Leave request detail | Approve / Override | Dates, days, balance before → after, overlap, history | KEY |
| S16 | Payroll readiness check | Export CSV | Flags → counts → changes by type | KEY |
| S17 | Export column mapping | Save mapping & export | Field → column, preview row | supporting |
| S18 | Export history | Download again | Period, by, date, rows, changed-since | supporting |
| S19 | Settings | Save | Company, leave, holidays, users & roles, retention | supporting |
| S20 | Access log | — | Who revealed what, of whom, when | supporting |
| E1 | Employee home | Request leave | Tasks → balances → my requests → holidays | KEY |
| E2 | Request leave | Submit request | Type, dates, days counted, balance after | KEY |
| E3 | My profile | Submit for review | Sections, pending fields, returned with notes | KEY |
| E4 | Documents | Upload | Docs, expiry | supporting |
| E5 | Notifications | — | Decisions, tasks | supporting |
| E6 | Account & my data | Download my data | — | supporting |

**States every screen must design:** empty (says what goes there and the next step), loading, error (what happened and what to do), success. Profile-specific states: incomplete, proposed changes marked on fields, editing, conflict warning, archived read-only. Manager variant: no Pay or Bank & ID.

## Hero screen: S9 Employee profile (design first)
It carries job #1 and the core promise of one trusted record, and it holds the hardest problems: dense data, masked sensitive fields, inline editing, pending and history states. It sets the language for density, typography, forms and trust signals. Design the Inbox (S7) second.

**Must be obvious at a glance:** the data is current, where each value came from and when it changed, what's hidden, and what's pending or incomplete.

## UX principles
1. **The record is the truth.** Every value shows when it last changed and by whom. Nothing changes silently.
2. **Decide in place.** Inbox items carry enough context to decide without navigating away.
3. **Sensitive by default.** Salary, bank and ID are hidden until deliberately revealed, and every reveal is logged.
4. **Never a blank page.** Every empty state gives the next step.
5. **Confirm only what can't be undone.** Saves are instant (history makes them reversible). Offboarding, declining and exporting with flags ask first.

**Voice:** calm, plain, specific, second person. Exact dates, amounts and counts. No HR jargon and no exclamation marks. Errors say what to do next and never blame the user.

## Brand and tone
- **Personality:** calm, trustworthy, clear, efficient
- **Must never feel:** careless with sensitive data, cluttered for busy admins, corporate-grey legacy software, or so playful it seems untrustworthy
- **References:** none given. Propose some for the user to react to.
- **Competitors:** BambooHR, Gusto, Rippling, Deel (differentiate: an operations inbox rather than a passive directory)
- **Existing brand assets:** none. The design system starts from scratch.

## Platform and accessibility
- Responsive web. HR is desktop-first (design at 1440 and 1280 wide, usable down to 1024). Employees are phone-first (design at 375, scaling to tablet 768).
- **WCAG 2.2 AA:** contrast, visible focus, full keyboard support, targets at least 24px (44px on touch), status never shown by colour alone, and masked fields that work with screen readers.
- English only. Date, currency and number formats are set per company. Up to 200 employees, files up to 10 MB.

## Scope guard
**Must have:** records (personal, job, pay, emergency, documents) · full audit trail · 3 roles · employee light self-service with HR approval · leave (configurable types, allowance, carry-over, holidays, approvals, balances) · payroll CSV export with mappable columns · CSV import with row errors · self-serve setup and invites (copy link) · in-app notifications · offboarding with retention · privacy baseline (masking, reveal logging, access log, data download) · multi-tenant model.
**Should have:** team leave calendar · document expiry reminders.
**Won't have (do not design):** payroll calculation or payslips · time tracking · performance reviews, goals, training · recruiting, benefits · native apps · email, calendar sync, SSO or any integration · multiple languages · country-specific rules · org chart · HR reports.

---

# Public homepage (added 2026-11-24)
Self-contained handoff for the homepage UI round. Source: `requirements.md` § Public homepage and `ux-brief.md` § Public homepage. The product screens above are approved and unchanged.

## Product and problem
HRMS is a responsive web HR system for 10–200 person companies moving off spreadsheets: one trusted employee record, leave, and a month-end payroll CSV. The homepage is a single public page at `/` for signed-out visitors. It is a real product page, and it is itself the portfolio piece.

**Problem:** HR admins at small companies who are evaluating tools need to see quickly and honestly what HRMS does with their people's data, because they're switching away from spreadsheets and the risk they fear most is getting pay or privacy wrong.

## Visitor and context
An HR admin, office manager or owner, at a desk between other tasks, arriving from a link or a search. Wants to understand it in under a minute, judge whether it's safe, and decide whether to try it. Wary of hidden costs, sales calls and careless handling of salary and ID data.

## Concept: The Record
The page is one real employee record (approved screen S9, `designs/final/s9-employee-profile.html`), shown large and annotated with three callouts. The headline names the spreadsheet in words; there are no invented "before" images.

## Flows (condensed)
- **F8 · Evaluate and sign up:** `/` → headline → S9 record with callouts (record → privacy → payroll) → Create account with "Free while in early access" → S1 sign up → S3 setup. Sign in goes to S1 in sign-in mode.
- **F9 · Wrong door:** an invited employee reads "Invited by your company? Use the link in your invite". A signed-in user at `/` sees S7 Inbox or E1 Employee home, never P1.

## Navigation and screens (journey order)
Header on P1–P3: wordmark (→ `/`), Sign in, Create account. Footer: Privacy, Terms, Sign in. No other navigation.

| # | Screen | Primary action | Content priority | Type |
|---|---|---|---|---|
| P1 | Homepage | Create account (hero and end) | Headline + spreadsheet line + CTA + "Free while in early access" → S9 record, salary/ID masked → callout 1 one record (employees fill in their own details) → callout 2 privacy (masked fields, audit trail, deletion after retention) → callout 3 payroll (S16 export rows, changes marked) → supporting lines (leave, day-one import) → What HRMS isn't → "Invited by your company?" → final CTA → footer | **KEY** |
| P2 | Privacy policy | Back to homepage | "Draft, not legal advice" banner, what's stored, who sees it, retention and deletion, no tracking | supporting |
| P3 | Terms | Back to homepage | Draft banner, terms text | supporting |

States: P1 is server-rendered and arrives complete; images reserve space; every screenshot has alt text, and each callout's text stands alone if the image fails.

## Hero screen: P1 Homepage (design first)
The only key screen. Its centrepiece is S9, so it extends the locked design language rather than inventing one.

## UX principles
1. **Show the real screen, not a claim.**
2. **Privacy is visible:** masked values in every screenshot.
3. **Say what it isn't:** limits stated as plainly as features.
4. **One way in:** Create account is the only invitation.
5. **The page is the app's first screen:** same tokens and voice into S1.

## Brand and tone
- **Personality:** calm, trustworthy, clear, efficient (same as the app).
- **Must never feel:** generic SaaS (gradients, stock photos of people at laptops, "revolutionise your HR") or pushy (countdowns, pop-ups, chat widgets).
- **Visual system:** the locked tokens in `designs/tokens.css` and `docs/design-system.md`; a larger, more expressive type scale is allowed for marketing.
- **Competitors:** BambooHR, Gusto, Rippling. Stand apart: no feature grid, no testimonials, no stock imagery.
- **Voice:** short, second person, no superlatives or exclamation marks. Placeholder headline for the owner to edit: *"Your people's records, in one place you can trust. Not three spreadsheets and a chat thread."*
- **Name:** "HRMS" is a placeholder wordmark, kept in one place.
- **Sample data:** the fictional company and dates of the approved screens (Sat 22 Nov 2025).

## Platform and accessibility
Desktop first: design at 1440 and 1280, fully responsive down to 375. Server-rendered Leptos route, same CSP (no third-party scripts or fonts beyond what the app loads). WCAG 2.2 AA, `prefers-reduced-motion` respected, readable at 200% zoom. No analytics, tracking or cookie banner.

## Scope guard (homepage)
**Must have:** P1 with the content above, P2 and P3 as drafts.
**Won't have (do not design):** pricing section or table, feature grid, testimonials, customer logos or numbers, FAQ, changelog or "what's new", other marketing pages, newsletter or waitlist, chat widget, analytics.
