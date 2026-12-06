---
status: accepted
---

# The phone primary button is a raised pill

On phone screens (< 768) the one filled button per region (`.pbtn.pri`, `designs/phone.css`) is a raised pill: 48px tall, 24px side padding, 17px weight 600, radius 50, a lit top edge and a shadow that falls down, and a 1px press-in over 100ms (`--motion-press`). Desktop buttons are unchanged (design-system §6: 32px, radius 6, flat).

The aim is a thumb target that reads as pressable at a glance. 48px and the ≥ 4.5:1 label and ≥ 3:1 edge contrast were already the rule; the new parts are the shape, the depth and the faster press feedback.

**Trial.** This goes to staging to be judged on a real phone. Keeping it needs nothing more; dropping it is a new ADR that supersedes this one.

**Rejected.**
- The same look on desktop: 48px buttons would make dense rows (inbox, field rows, tables) about 1.5× taller, and shadows there mean "floats above the page" (dialog, drawer).

## Consequences

- This is the one exception to "flat by default; shadow only for things floating above the page" (`designs/tokens.css`).
- Compact rows that hold a primary button (task callout, changes tray, leave strip) keep their 44px height and 14px text but take the pill shape and depth.
