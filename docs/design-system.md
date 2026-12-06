# Brightwell HR — Design system

Locked in Phase 3, Round 4 (2026-11-22) from the approved Employee profile, `designs/round-3/winner.html`.
Tokens: `designs/tokens.css`. Every new screen links it and uses its variables, with no raw hex or px values for anything the tokens cover.

**Character:** a calm operations workbench. Dense but quiet: one ink, one action colour, and colour that is used only to mean something. It should feel trustworthy and efficient, never decorative.

---

## 1. Colour

| Role | Token | Hex | Use for | Never for |
|---|---|---|---|---|
| Page | `--color-bg` | #F2F4F7 | Page background | Cards on cards |
| Surface | `--color-surface` | #FFFFFF | Sheets, cards, inputs, dialogs | — |
| Ink | `--color-ink` | #141C29 | Values, headings, primary text | — |
| Ink 2 | `--color-ink-2` | #3F4A5C | Sub-lines, secondary text | — |
| Ink 3 | `--color-ink-3` | #5B6576 | Labels, meta, timestamps | Body text over 2 lines |
| Lines | `--color-line` / `--color-line-2` | #E1E5EC / #EDF0F4 | Surface borders / row dividers | — |
| Input line | `--color-line-input` | #C5CCD8 | Input borders | Decorative borders |
| Rail | `--color-rail` | #132038 | Global nav only | Anything else |
| **Action** | `--color-action` | #2A55BD | Primary button, links, focus ring, "recent change" dot, selected row | Status |
| **Pending** | `--color-pending` | #855000 | Waiting for a decision, expiring, missing data | Warnings that need no action |
| **OK** | `--color-ok` | #1D7349 | Active status, completeness, "in payroll export" note | Primary buttons |
| **Danger** | `--color-danger` | #B42318 | Errors, conflicts, destructive confirmation | Declined leave (use ink) |

Each role has a `-tint` (background) and, where needed, a `-line` (border).

**Rules**
- **Colour carries meaning, never decoration.** If something is amber, it needs the user. If it's blue, the user can act on it or it's selected.
- **Never rely on colour alone.** Every status also has a word ("1 change to review", "Expires … in 54 days", "Active").
- **One filled blue button per view region.** On a profile that's Approve while something is pending, and otherwise none. Edit stays outlined.
- **Contrast (checked):** ink-3 on white is 5.9:1, pending on pending-tint 6.5:1, action on white 6.3:1, rail-ink on rail about 10:1. All pass WCAG 2.2 AA.
- **Text on a filled role colour** (a primary button, the toast, a count dot) is `--color-surface`, never a literal white, so it flips with the theme.

**Dark** ([style/dark.css](../style/dark.css), #127). The OS setting picks it; there's no in-app switch. Every token above except the rail and badge has a dark value, each pairing still AA (lowest: input line on surface 3.6:1, text 4.5:1 and up). The signed-out homepage and legal pages stay light. **Print** ([style/print.css](../style/print.css)) is always light and drops the rail, top bar, tab bar and every button, so the S9 record and the leave pages print as their content.

## 2. Typography

One family, **IBM Plex Sans** (400 / 500 / 600), with tabular numerals everywhere (`font-variant-numeric: tabular-nums`) so amounts and dates line up.

| Token | Size / line | Weight | Use |
|---|---|---|---|
| `--text-xl` | 24 / 28 | 600 | Page title (person's name), inspector current value |
| `--text-lg` | 16 / 24 | 600 | Section headings |
| `--text-md` | 14 / 20 | 400–500 | Body; field values at 500; buttons at 500 |
| `--text-sm` | 13 / 20 | 400–500 | Field labels, section meta, card titles |
| `--text-xs` | 12 / 16 | 400–600 | Sub-lines under values, chips, kbd, timestamps |

**Rules**
- Use sentence case everywhere. No all-caps labels and no letter-spaced eyebrows.
- Values are weight 500 and labels are 400 in ink-3. The value always outweighs its label.
- Weight 600 is only for headings, the name, and amounts that are the point of a row (e.g. a salary change).
- Write exact numbers: "USD 4,850.00 per month", "in 54 days", "12 of 20 days left".

## 3. Spacing and layout

4px base: `--space-1` (4) to `--space-12` (48). Use only the scale.

| Measure | Value |
|---|---|
| Page gutter | 24 |
| Gap between main column and side panel | 24 |
| Section padding (sides) | 24 |
| Section header height | 56 (heading vertically centred) |
| Field row padding | 10 top and bottom, with a `line-2` divider |
| Label column | 132 |
| Column gap between field columns | 40 |
| Top bar | 52 |
| Global rail | 64 |

**Layout pattern: the workbench.** Global rail → top bar (breadcrumb, search, shortcuts) → person header with tabs → body: **main sheet** (sections stacked in the brief's order) plus a **side panel** (Needs you, Recent changes, or the field inspector).

**Breakpoints**
| Width | Behaviour |
|---|---|
| ≥ 1280 | Two field columns, 320px side panel |
| 1100–1279 | One field column, 288px side panel |
| < 1100 | Side panel moves below the sheet, and field history opens as a 380px drawer with a scrim |
| < 768 | Phone layout on every page, HR and employee (§13); employee shell defined in §11 |

## 4. Shape and elevation

- **Radius:** 4 kbd · 6 controls, inputs, chips and selectable rows · 8 inline callouts (pending diff, conflict) · 10 sheets, cards and dialogs. Radius follows the hierarchy; don't use one value everywhere.
- **Elevation:** flat. Surfaces are separated by a 1px `line` border on the `bg`. Shadows are only for things that float above the page: the drawer (`--shadow-drawer`) and dialogs (`--shadow-dialog`).

## 5. Icons

- 24px grid, drawn at 20px in the rail and 14px inline. Outline style, 1.7px stroke (2–2.2 at 14px), round joins, `currentColor`.
- Icons always sit next to a text label (rail labels, "Reveal"), and are never the only way to tell what something does.
- Decorative icons get `aria-hidden="true"`.

## 6. Components

### Button
| Variant | Look | Use |
|---|---|---|
| Primary | Filled action, white text | The one decision in a region: Approve, Save, Change salary |
| Edit (outlined) | Surface, action text, action-line border | Section actions: "Edit pay", "Upload document", "Record leave" |
| Default | Surface, ink text, line border | Secondary actions: Decline, Cancel, Review, Offboard |
| Reveal | Like Edit, 28px tall, eye icon | Showing a hidden sensitive value only |

- Height 32 (Reveal 28; never below 24). Radius 6. Padding 0 12. Weight 500.
- **States:** hover (default and edit: tinted bg) · focus-visible (2px action ring, 2px offset) · disabled (ink-3 text, line border, no hover) · loading (label stays, spinner replaces the kbd hint).
- Labels say exactly what happens, with the verb plus the object where it's ambiguous: "Edit pay", not "Edit"; "Approve", not "OK". The confirmation echoes the same verb.

### Field row (read)
Label (13, ink-3) | value (14, 500, ink) with an optional sub-line (12, ink-3). Divider `line-2` on top.
- **With history:** the whole row is a button (`aria-expanded`, `aria-controls`). It shows an action dot after the label when the field changed in the last 30 days. States: hover (surface-hover), selected (action-tint with a 1.5px action inset ring).
- **Hidden (sensitive):** shows the last 4 characters, letter-spaced, with `role="img"` and an `aria-label` of "Hidden, ends in 4412", followed by a Reveal button. Revealing is logged; the section meta says so.
- **Missing:** value in pending colour: "Missing. Asked Marisol on 2 Nov".

### Pending change (diff)
A full-width callout in a section: pending-tint background, pending-line border, radius 8. It holds the label (pending, 600), old value struck through → new value (600), who and when, then Decline and Approve. An error appears inside it as a danger line. **Don't use a coloured side bar.**

### Section
Header (56px): heading · meta (ink-3, or pending when it needs action, e.g. "1 change to review") · actions on the right. The body is a field grid.

### Inputs (edit state)
Label above (13, 500, ink-2), input 36px tall, input-line border, radius 6, focus = 2px action outline. Validation errors sit below the field in danger colour and say how to fix it. Save and Cancel are right-aligned below the form.

### Conflict callout
Danger-tint background, danger-line border, radius 8. A bold sentence says what happened, then the other person's version, then a choice of two buttons.

### Chip (status)
12px, 500, radius 6, padding 4 8, tint background, a leading 6px dot in currentColor. Variants: ok (Active), neutral (Archived), pending.

### Navigation
- **Global rail** (64px, rail colour): a 20px icon over an 11px label. Active = a light overlay. The count badge uses the badge colour.
- **Tabs:** 14px/500, ink-3; active = ink with a 2px ink underline. A count in pending colour shows when something needs action.
- **Breadcrumb:** shows where you came from (People / Inbox / My team).

### Cards (side panel)
Surface, line border, radius 10, padding 16. Title 13/500 ink-3. Used only in the side panel; the main content is one sheet, not a grid of cards.

### Timeline (Recent changes, field history)
An 8px ring dot (action) joined by a 2px line. Current = filled. Each entry is the value or event (500–600) with who, when and why underneath (12, ink-3).

### Inspector / drawer
Side panel content that replaces Needs you while a field is selected: section name, field name, current value (24/600), status note (ok tint), history timeline, then actions. Below 1100 wide it's a fixed drawer with a scrim. Esc, Close or the scrim closes it, and focus returns to the field.

### Dialog
Native `<dialog>`, radius 10, padding 20 24, dialog shadow, scrim backdrop. Title 16/600. One primary action at most.

### Loading
Skeleton bars (12px tall, radius 6) in place of labels and values, with a gentle shimmer that stops with `prefers-reduced-motion`. `aria-busy` is set on the region.

### Keyboard
Hints (`kbd`) only show after the user presses Tab. "?" opens the shortcuts list. Shortcuts are off while typing or with a dialog open. Current shortcuts: Ctrl K or ⌘ K the command palette, / find a person or page (the same palette), E edit the first section, A approve, ? the list, Esc close a dialog ([app/src/keys.rs](../app/src/keys.rs), #128).

**Command palette.** A dialog with one filter box over the rail's pages, a few actions (Add employee and Import people for HR, Request leave for everyone) and, for HR and Managers, the people they can see. Arrow keys move the choice, Enter opens it. The top bar's "Find a person or page" and "?" buttons open the palette and the list (hidden below 768).

**"Last updated by" stamps.** Each S9 section head shows "Updated 18 Nov by Jordan Lee" from its newest Field history row since the Employee was added (the approver when someone approved it), only for sections the viewer sees.

## 7. Content and voice
- Calm, plain, specific, in second person. "You're up to date." "Nothing needs you for Marisol."
- Exact dates, amounts and counts. Dates as "18 Nov", or "14 Mar 2022" when the year differs.
- Errors say what happened, that nothing was lost (if true), and what to do: "Couldn't approve: the connection dropped. Nothing was changed. Select Approve to try again."
- Every empty state gives the next step.
- No exclamation marks, no HR jargon, and no "Submit".

## 8. Accessibility checklist (every screen)
- [ ] AA contrast using the tokens only
- [ ] Visible focus on every interactive element; logical tab order
- [ ] Targets ≥ 24px (desktop controls are 28–32), ≥ 44px on phone screens
- [ ] Status shown by text as well as colour
- [ ] Hidden values have accessible labels; reveals are announced
- [ ] Drawers and dialogs move focus in and back out; Esc closes
- [ ] Motion respects `prefers-reduced-motion`
- [ ] Usable at 360, 768 and 1280 wide and at 200% zoom; no horizontal scroll except the wide tables in §13
- [ ] Has its skeleton, empty and error states (§13)
- [ ] Deletion pass: every visible label, hint and box earns its place; drop what the layout already says, keep the accessible name

## 9. Role variants
- **Manager:** the same components, read-only. Pay, Bank and ID, and salary history are removed entirely (not hidden behind a reveal). The nav is Inbox · My team · Leave · Me.
- **Archived record:** a neutral banner with the deletion date, an Archived chip, and no edit actions.

## 10. Patterns introduced by the hero screen
Field inspector, pending diff, conflict callout, Reveal, completeness meter, recent-change dot, keyboard hints. Reuse these on later screens rather than inventing new ones; add to this file when a screen needs something new.

## 11. Patterns added in roll-out
- **Phone screens (< 768, from S2):** surface background, 20px side padding, 44px inputs at 16px text (no zoom on focus), full-width 48px primary button, raised pill (ADR 0007): 17px/600, 24px side padding, radius 50, lit top edge and a falling shadow, pressing in over 100ms (`--motion-press`). Compact rows (task, tray, leave strip) keep 44px and 14px text with the same look. Show/hide password is a 44px text button inside the field.
- **Split queue (from S7 Inbox):** 400px queue (340 under 1280, 300 under 1100) with grouped items, plus a decision pane whose action bar ends with the one filled button. Selected item uses the action-tint row with the 1.5px inset ring.
- **Undo toast (from S7):** ink background, bottom centre, 6 seconds, says what was done ("Approved Marisol's new mobile") and offers Undo.
- **Field hint class:** use `.fhint` for help text under inputs; `.help` is the top bar's "?" button.
- **Shared prototype files:** `designs/queue.css` holds the split queue; `designs/nav.js` injects the rail and top bar from `data-app`, `data-crumb` and `data-badge`.
- **Directory filters (from S8):** status buttons with counts, ink fill when selected. "Needs attention" carries its count in pending colour and lists those people first.
- **Leave bars (from S14):** approved leave is a solid ink-2 bar; pending is a pending-tint bar with a 1.5px dashed pending border and the word "Pending". Weekends use `bg`, holidays `surface-muted` with the holiday name. A "team" means a manager's reports, not a department.
- **Danger button (from S13):** filled danger colour, only inside a confirmation dialog for something hard to undo ("Offboard Lina").
- **Employee phone shell (from E1):** `designs/phone.css`. Bottom tab bar Home · Leave · Profile · Notifications, 56px tall; tasks use the pending callout with a full-width 44px button; one filled button per region.
- **Changes tray (from E3):** on phone, edits to your own details collect in an ink tray above the tab bar ("2 changes to send") and go to HR as one submission. Changed fields show action-tint and "Changed, not sent yet". Pending fields show a neutral "With HR" chip; things the employee must do show a pending "To do" chip.

## 12. Public pages (from P1 Homepage)
Signed-out pages (homepage, Privacy, Terms) use the same tokens and components, plus two patterns. Reference: `designs/homepage/round-3/homepage.html`.
- **Marketing type:** page headline 64/68px weight 600, letter-spacing −0.032em, `text-wrap: balance`; 46/52 under 1100px, 34/40 under 640px. Section headings 36/44 weight 600. Body 17–19px at line-height 1.6. Headlines and headings end without a full stop. App screens keep §2.
- **Sections:** spacing on the 4px scale; section padding 96–112px, 64px under 640px. Two-column bands (hero, closing call to action) stack under 1100px.
- **Ink band:** full-width `--color-ink` background for the opening and the closing call to action only. Text on it is white, secondary text `#C9D1DE`; the primary button turns white with ink text, and focus rings turn white. One ink band per end of the page, never mid-page.
Homepage-only, not for reuse: the "View as" HR admin / Manager switch, the large revealable salary card and its access log.

## 13. Responsive, motion, loading, errors, footer (hardening)

**Every page is responsive.** Test at 360, 768 and 1280, and at 200% zoom.
- Below 768 the 64px rail becomes a bottom tab bar (4–5 items, the rest in a "More" sheet). Employee shell keeps §11.
- Dense lists (inbox, directory) become stacked cards. Wide tables (import, access log) keep horizontal scroll with a sticky first column.
- 44px targets and 16px input text on phone.

**Motion is functional only.** 150–200ms, ease-out, CSS only (Tailwind), no animation library. Allowed: toast, dialog, drawer, row expand, skeleton shimmer, button pending, the homepage's new-entry highlight. No page transitions, scroll effects or decoration. `prefers-reduced-motion` disables all of it (shimmer becomes a static tint), through the one switch in `designs/shell.css`.
- Transitions take their duration from `--motion-fast` or `--motion-base` and animate opacity, transform, colour or shadow, never size or position.
- Motion never moves focus or blocks the keyboard; the state change reads the same with motion off.
- `app/tests/motion_rules.rs` checks the CSS and the Tailwind `animate-*` classes; a new animation is added there and to the list above together.

**Loading.**
- Pages stream the shell at once and show a skeleton (§6 Loading) per slow region. No full-page spinner.
- No top progress bar during navigation: the current page stays until the next one is ready.
- A submit button shows a pending state and is disabled while pending.

**Errors.**
- Each page has an error boundary: §7 wording plus a Retry button; the shell stays.
- Dedicated 403, 404 and 500 pages inside the shell.
- A failed submit keeps what the user typed.
- An "You're offline" banner appears when the connection drops and clears when it returns. Writes are never queued offline.
- Unsaved-changes guard on forms; session-timeout warning two minutes before expiry with "Stay signed in", and drafts survive re-login.

**Signed-in footer.** One slim row at the bottom of the main area. It scrolls with the page, is never fixed, and sits above the bottom tab bar on phone. Left: "© HRMS · <company name>". Right: Privacy · Terms · Help · version (build SHA). Add a Status link only once a status page exists. No marketing links.

**Also in scope** (see M9): dark mode tokens, print/PDF styles, command palette on top of §6 Keyboard, "last updated by" stamps, locale-aware dates/numbers/currency, installable PWA.
