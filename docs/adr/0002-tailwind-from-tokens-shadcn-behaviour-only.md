---
status: accepted
---

# Tailwind v4 themed from our tokens; shadcn only for behaviour, never its look

Styling uses Tailwind v4 with its `@theme` built from `designs/tokens.css`, so every utility class maps to the locked design system (`docs/design-system.md`). shadcn/ui is React-only; if the community Leptos port (`leptos-shadcn-ui`) is used, it is only for component behaviour such as dialog focus and keyboard navigation, and every component is restyled with our tokens. shadcn's defaults (grey palette, shadows, one radius everywhere) contradict the system: flat surfaces, radii that follow hierarchy (6/8/10), one action blue, and amber only for "needs you". Don't "fix" components back to shadcn defaults.

## Considered options

- **Plain CSS with the tokens:** equally valid, since the system is small (about 14 components). Tailwind was chosen because utility classes are the preferred way of working, at the cost of a build step and long class lists in `view!`.
- **shadcn port as-is:** rejected for its look. Its maturity and Leptos 0.8 support were not checked when this was decided.
