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
