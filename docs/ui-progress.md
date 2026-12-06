# HRMS — UI progress

- **Canvas:** no Claude Design canvas is available here, so the fallback is HTML files. Open `designs/index.html` to compare rounds side by side (served by the `designs` preview in `.claude/launch.json`, port 4410). Each artboard is in `designs/round-N/`.
- **Design system:** `design-system.md` + `designs/tokens.css` (locked Round 4, 2026-11-22). Every new screen links `../tokens.css`.
- **Hero screen:** S9 Employee profile (HR admin, desktop 1440). Winner: `designs/round-3/winner.html` (views via `?role=manager`, `?from=inbox`, `?state=loading|error|editing|conflict|incomplete|archived`, `#salary`). S7 Inbox views: `?role=manager`, `?state=loading|empty|error`
- **Current round:** Workflow complete. Approved screens row approved by the user on 2026-11-22 (`designs/index.html#approved`).
- **Sample dates:** the story is set on Sat 22 Nov 2025 (moved back one year on 2026-11-22 so every weekday label matches its date).
- **Approved screens:** `designs/final/` (S3 Setup checklist, S5 CSV import, S7 Inbox, S9 Employee profile, S11 Add employee, S12 Review submission, S13 Offboard, S15 Leave request, S16 Payroll readiness, E1 Employee home, E2 Request leave, E3 My profile). Roll-out screens link `../tokens.css` and the shared `shell.css` (rail, top bar, buttons, chips) in `designs/`. From S6 on, screens also use `queue.css` (split queue) and `nav.js` (injects rail and top bar).
- **Preview:** if port 4410 is busy, the `designs-2` config serves the same folder on 4411.

## Public homepage (P1–P3), started 2026-11-24
- **Brief:** `docs/design-brief.md` § Public homepage. Hero: P1 Homepage. Files in `designs/homepage/` (shared `record.css`: a static copy of S9 and S16 with salary masked). Row in `designs/index.html#homepage`.
- **Current round:** Done 2026-11-24. P1–P3 approved; final copies in `designs/final/p1-homepage.html`, `p2-privacy.html`, `p3-terms.html`.
- **Polish, 2026-12-06:** P1 spacing snapped to the 4px scale, headline full stops dropped, softer hero-card shadow, tighter phone sections, closing band stacks under 1100px. Applied to the app and `designs/final/p1-homepage.html`.

| Round | Options | Pick | Why |
|---|---|---|---|
| 1 · Directions | A · Margin notes, B · Follow along, C · Reveal is logged | C | Visitor tests the privacy promise instead of reading it; answers the pay/privacy fear from phase 1 |
| 2 · Variations | C1 · Hierarchy, C2 · Signature, C3 · Craft | C3 + C2's manager switch | C3 is the strongest base; the switch proves "managers never see pay" (TRD §3) |
| 3 · Critique | 7 findings (2 major, 3 minor, 2 polish) | Applied 1–4, 6 | Removed duplicate payroll column; Reveal updates hero and record together; export label shortened; masked export cells say Hidden; breakpoint type fixed. Skipped 5 (Leave/Day one placement, per brief) and 7 (View as label) |
| 4 · Design system | 5 new patterns | Added marketing type and ink band (§12) | Reused by P2/P3; View as switch, salary card and access log stay homepage-only |
| 5 · Roll-out | P2 Privacy (draft), P3 Terms (draft) in `designs/homepage/round-5/` | Approved | One version each; text is placeholder, open items marked "to confirm" |

## Rounds
| Round | Options | Pick | Why |
|---|---|---|---|
| 1 · Directions | A · Dossier, B · Workbench, C · Veil | **B · Workbench** | User's choice: a dense operations tool with inline decisions, the closest fit for the busy admin and the Inbox model (A was recommended for its provenance margin) |
| 2 · Variations | B1 · Hierarchy, B2 · Signature, B3 · Craft | **B3 + B2 field inspector** | B3's craft is the best base for a design system; the inspector makes "the record is the truth" visible per field |
| 3 · Critique | 10 issues (3 high, 4 medium, 3 low) | **All 10 applied** | User approved all |
| 5 · S1, S2 | One version each (supporting) | Built | S1 `?mode=signin`, `?state=error|loading`; S2 phone, `?state=expired|error|loading` |
| 5 · S3 Setup checklist | A · Queue, B · Checklist, C · Company so far | **A · Queue** | User's choice: day one uses the same split as the Inbox, so setup and daily work feel like one tool (C was recommended for the record building up) |
| 5 · S4 | One version (supporting) | Built | Forms open in the S3 queue pane. `?step=company|leave|holidays`, `?state=error` |
| 5 · S5 CSV import | A · Steps, B · One page, C · Your spreadsheet | **A · Steps** | User's choice: import stays inside the setup queue as three calm steps (C was recommended for showing the user's own file). Pinned action bar fixed to sit on the pane's bottom edge (also in S7) |
| 5 · S6, S8 | One version each (supporting) | Built | S6 `?state=done|empty`; S8 `?state=loading|empty|noresults` |
| 5 · S11 Add employee | A · Drawer, B · New record, C · Consequences | **B · New record** | User's choice, as recommended: the form takes the profile's shape, the header follows the name as you type, and a side panel explains the copy-link invite |
| 5 · S12 Review submission | A · In the inbox, B · On her profile, C · Check against documents | **C · Check against documents** | User's choice, as recommended: each field is checked against the uploaded document beside it. Under 1100 the document stays beside the list, scaled down |
| 5 · S13 Offboard | A · Panel on the profile, B · Checklist page, C · Timeline | **C · Timeline** | User's choice, as recommended: each choice sits on the date it affects, from today to deletion |
| 5 · S14 | One version (supporting) | Built | `?role=manager`, `?state=loading`. Grid and styles shared in `round-5/leave-data.js` and `round-5/calendar.css` |
| 5 · S15 Leave request | A · Split, B · Page, C · On the calendar | **C · On the calendar** | User's choice, as recommended: the request opens over the month, so overlaps and holidays are visible. The calendar scrolls to the request when narrow; 1–2 day bars drop their label and keep a tooltip |
| 5 · S16 Payroll readiness | A · Split, B · Report, C · Compared with October | **C · Compared with October** | User's choice, as recommended: the export shown as rows with every change from October marked. Narrow layout added for 1024 |
| 5 · S17–S20 | One version each (supporting) | Built | S17 `?state=error`; S18, S20 `?state=empty`; S19 `?state=saved` |
| Consistency pass (after S16) | All approved screens | Fixed | Weekday labels matched 2025, not 2026: shifted sample years back one. Remaining drift: S3, S4, S5, S7 carry inline copies of the queue styles (shortcut noted in `queue.css`) |
| 5 · E1 Employee home | A · Stack, B · Leave forward, C · Coming up | **C · Coming up** | User's choice, as recommended: one dated list of what's next (holidays, her leave, deadlines) after the task and a compact balance row |
| 5 · E2 Request leave | A · One form, B · Pick on a calendar, C · Three steps | **B · Pick on a calendar** | User's choice, as recommended: tap first and last day on a month that already shows holidays, weekends and booked leave |
| 5 · E3 My profile | A · Section list, B · Cards, C · Changes tray | **C · Changes tray** | User's choice, as recommended: edits collect in a tray and go to HR together as one submission |
| 5 · E4–E6 | One version each (supporting) | Built | E4 `?state=uploading|empty`; E5 `?state=empty`; E6 `?state=preparing|ready` |
| 5 · Approved screens | 25 screens in journey order | **Approved** | Prototype links: People → Add employee and profile, Leave calendar → request, Employee home → Request leave |
| 5 · S7 Inbox | A · Split, B · Stack, C · Focus | **A · Split** | User's choice: a grouped queue with a decision pane keeps the whole queue in view while each item gets full context (B was recommended for its closeness to the profile). Added the manager view (`?role=manager`, team leave only) after the pick |

## Round 3 fixes applied
1. Breakpoints: one field column under 1280; side panel below and history as a drawer under 1100
2. Header completeness meter; Overview follows brief order (Job, Pay, Personal, Bank and ID, Emergency, Documents, Leave)
3. Edit is an outlined button per section; filled blue only for Approve
4. States: loading, approve error, editing, conflict, incomplete, archived, no-history field
5. Manager view: no Pay, Bank and ID, salary history or edit actions; nav is Inbox, My team, Leave, Me
6. Reveal and Edit at least 28px tall
7. Hidden values labelled "Hidden, ends in 4412"; history fields announce "Show history"
8. From Inbox: breadcrumb says Inbox, pending field highlighted and scrolled into view
9. Shortcut hints only for keyboard users, "?" list, off while typing
10. History hint moved into the Job header and hidden after first use

## Round 4 · System locked
- Tokens extracted from the approved screen; the winner now uses `tokens.css` (no local colour values).
- Guide covers colour roles, type scale, 4px spacing, radii, elevation, icons, 14 components with states, voice, accessibility checklist, role variants.

## Round 5 · Roll-out queue (journey order)
Key (3 variations each): S3 Setup checklist · S5 CSV import · S7 Inbox · S11 Add employee · S12 Review submission · S13 Offboard · S15 Leave request detail · S16 Payroll readiness · E1 Employee home · E2 Request leave · E3 My profile
Supporting (one version each): S1, S2, S4, S6, S8, S10 (done inside S9), S14, S17, S18, S19, S20, E4, E5, E6
Suggested order: S7 Inbox first (second most important screen), then the rest in journey order.
