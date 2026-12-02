---
status: accepted
---

# Release builds erase component types to stay under the 1 MB WebAssembly budget

TRD §13 caps the WebAssembly bundle at 1 MB gzipped, and CI fails above it. `main` was at 1,013,467 bytes, 35 KB from the cap, when the HR inbox (#98) added about 38 KB and CI measured 1,051,837. We set `always-erase-components = true` in `[package.metadata.leptos]` (`Cargo.toml`). Release builds now type-erase every component, as dev builds already did. That brought the same code from 1,048,035 to 636,389 bytes gzipped (measured locally).

**What it costs.** Erased components render through dynamic dispatch instead of fully inlined generics. We measured that on local release builds: about 200 Employees, phone size (iPhone 13 profile), CPU slowed 4×, and 10 loads per page per run, taking each run's median. Two runs without erasure, three with:

| Page | Navigation until hydrated, off | On | `hydrate()` call alone, off | On |
| --- | --- | --- | --- | --- |
| S8 People | 249, 275 ms | 268, 253, 262 ms | 51, 59 ms | 62, 61, 65 ms |
| S9 Profile | 152, 174 ms | 148, 152, 166 ms | 51, 57 ms | 52, 55, 59 ms |

Time until a page is interactive doesn't change beyond run-to-run noise. The fetch and compile of a bundle 40% smaller offsets the slower hydrate call on S8, which is about 8 ms (around 14%).

**Rejected.**
- Code splitting the inbox (`#[lazy]`) saves only that screen's bytes, so the next screen would hit the cap again. It is also more code.
- Raising the budget moves the limit instead of shrinking the bundle, and the budget is about first load on phones.

## Consequences

- The 1 MB cap stays, and CI keeps printing the size on every run. There is no early warning; revisit at 900 KB.
- When a page feels slow to become interactive, re-run this measurement before blaming the erasure.
- Turning erasure off brings the bundle back to about 1 MB. Doing that needs a new ADR that supersedes this one.
