<div align="center">

# HRMS

**One trusted place for a small company's people, leave and payroll prep, written in Rust.**

Employee records with an audit trail, leave that routes itself to the right approver, and light self-service from a phone, for companies of 10 to 200 people.

[![CI](https://github.com/jkingz/hrms/actions/workflows/ci.yml/badge.svg)](https://github.com/jkingz/hrms/actions/workflows/ci.yml)
[![Image](https://github.com/jkingz/hrms/actions/workflows/image.yml/badge.svg)](https://github.com/jkingz/hrms/actions/workflows/image.yml)
![Rust](https://img.shields.io/badge/Rust-Leptos%200.8%20%C2%B7%20axum-132038)
![PostgreSQL](https://img.shields.io/badge/PostgreSQL-19%20with%20RLS-2A55BD)

<img src="docs/screenshots/tour.gif" alt="A Manager's inbox with three leave requests from their team; they open Ruth's, approve it, then open Team leave, where Ruth's week now shows as approved beside Priya's and Marco's pending requests" width="900">

</div>

## Contents

- [Features](#features)
- [Status and roadmap](#status-and-roadmap)
- [Architecture](#architecture)
- [Quick start](#quick-start)
- [Configuration](#configuration)
- [Development](#development)
- [Security and privacy](#security-and-privacy)
- [Deploy](#deploy)
- [Contributing](#contributing)
- [License](#license)

## Features

| | |
| --- | --- |
| <img src="docs/screenshots/manager-inbox.png" alt="A Manager's inbox: two leave requests, the selected one showing dates, working days, who else is off and the balance after" width="440"> | **Inbox.** Everything waiting on you, most urgent first. A Manager decides their team's leave with the overlaps and the balance after in view; HR also gets proposed changes, import rows to fix and leave with no one else to decide it. |
| <img src="docs/screenshots/employee-profile.png" alt="An employee's profile with the Job, Pay and Personal sections" width="440"> | **Employee profile (S9).** Job, pay, personal, bank and ID, emergency contacts, documents and leave in one record. Every change lands in field history; sensitive values stay masked until revealed, and each reveal is logged. |
| <img src="docs/screenshots/people.png" alt="The People directory with six employees, their job titles, managers and status" width="440"> | **People.** Search, filter by status, incomplete records first. Import a spreadsheet, invite the team, and add a Rehire as a new record linked to the old one. |
| <img src="docs/screenshots/team-leave.png" alt="The team leave calendar for December 2026" width="440"> | **Team leave.** Who's off when, for a Manager's team or the whole Company, with weekends and Company holidays shaded. |
| <img src="docs/screenshots/phone-request-leave.png" alt="Request leave on a phone: a month calendar with five days chosen and the balance going from 20 to 15" width="200"> | **From a phone.** Employees see their balances, request leave with the working days counted as they tap, and keep their own details current; HR approves what they change. |

Also: a setup checklist, Settings (formats, leave policy, holidays, departments, document kinds, closing the account), the access log, HR recording leave on someone's behalf, first-year Allowances and Adjustments, carry-over into the new Leave year, notifications, and public Privacy and Terms pages.

<details>
<summary>Public homepage</summary>

<img src="docs/screenshots/homepage.png" alt="The public homepage" width="900">

</details>

The words used here (Allowance, Leave year, Balance, Rehire and the rest) mean exactly what [GLOSSARY.md](GLOSSARY.md) says.

## Status and roadmap

<img src="https://raw.githubusercontent.com/jkingz/hrms/readme-assets/roadmap.svg" alt="Roadmap in build order, generated from the implementation plan and GitHub issues: which milestones are shipped, in progress and planned" width="900">

This picture is generated, not drawn: [`scripts/readme-diagrams.mjs`](scripts/readme-diagrams.mjs) reads the milestones in [docs/implementation-plan.md](docs/implementation-plan.md) and counts each one's GitHub issues, and [readme-diagrams.yml](.github/workflows/readme-diagrams.yml) republishes it on every merge and every issue change. Each milestone's "done when" is in the plan; decisions are in [docs/adr/](docs/adr/); the work itself is in [GitHub Issues](https://github.com/jkingz/hrms/issues).

## Architecture

<img src="docs/diagrams/architecture.svg" alt="Architecture: browser to HTTP layers to server functions, which check the session and permission, then read and write PostgreSQL inside one Company under row-level security; documents go to a file store; hourly jobs run per Company" width="900">

One Rust binary serves everything ([ADR 0001](docs/adr/0001-rust-stack-leptos-axum-postgres.md)). Every request takes the same path: the session (`in_session`), the permission check (`authorize`, one row per action in [TRD §3](docs/trd.md)), then a transaction with its Company set (`in_company`), so row-level security keeps each Company to its own rows.

| Concern | Choice |
| --- | --- |
| UI | Leptos 0.8: server-rendered, then hydrated (WebAssembly under 1 MB gzipped, checked in CI); forms post and pages render without JavaScript |
| Server | axum, with a per-page CSP, same-origin checks on server functions, per-IP rate limits and one JSON log line per request |
| Data | PostgreSQL 19 through `sqlx`; the server connects as `hrms_app`, which owns nothing and can't bypass RLS, and refuses to start otherwise |
| Permissions | One `authorize()` for every server function, tested cell by cell; a Manager is a relationship, never a role ([ADR 0003](docs/adr/0003-manager-is-a-relationship.md)) |
| Audit | `field_change` rows in the same transaction as each change; history can't be edited |
| Documents | A folder locally, any S3-compatible store (Cloudflare R2 on staging) in production |
| Jobs | Hourly, one runner at a time (advisory lock), once per Company: clean-up and carry-over |
| Styling | Tailwind CSS v4 from [`designs/tokens.css`](designs/tokens.css) ([ADR 0002](docs/adr/0002-tailwind-from-tokens-shadcn-behaviour-only.md)), to the [design system](docs/design-system.md) |

### Data model

<img src="https://raw.githubusercontent.com/jkingz/hrms/readme-assets/data-model.svg" alt="Data model generated from the migrated schema: every table grouped by area, with the tables it references and whether row-level security applies" width="900">

<img src="https://raw.githubusercontent.com/jkingz/hrms/readme-assets/erd.svg" alt="Entity-relationship diagram generated from the migrated schema: every table with its primary and foreign keys, and a line from each foreign key to the table it references" width="900">

Both are generated from the migrated schema by the same script, so a new migration shows up here on its own. The ERD leaves out `company_id`, which every table carries for row-level security.

### A leave request

<img src="docs/diagrams/leave-lifecycle.svg" alt="State machine of a leave request: pending with its approver, or approved when HR records it; then approved, declined, withdrawn, or cancelled with days returned" width="900">

- **Working days** exclude weekends and Company holidays and are fixed when the request is sent; a request across months or years is split per month.
- **Balance** = Allowance + Carried over + Adjustment − approved days. Days beyond it go as Unpaid days when the Leave type allows, or the request is blocked with the reason.
- **Approval** goes to the Manager on record, or to HR when there's none or the Manager's login is disabled. HR can decide instead (the Override) and re-date leave; both are in the request's history.

The architecture and leave diagrams are drawn by hand: their sources are in [`docs/diagrams/`](docs/diagrams/).

## Quick start

With Docker, the app and its database:

```bash
docker compose up --build
```

It builds the production image from the [Dockerfile](Dockerfile), runs the migrations as the owner, and serves http://127.0.0.1:8080 as `hrms_app`. Sign up to create a Company and its first HR admin.

## Configuration


| Variable | Needed by | What it is |
| --- | --- | --- |
| `APP_DATABASE_URL` | server | Postgres as `hrms_app`; the server refuses a role that owns tables or bypasses RLS |
| `OWNER_DATABASE_URL` | `server migrate` | Postgres as the table owner, for migrations only |
| `FILES_DIR` | server | Folder for Documents, when there's no bucket |
| `AWS_BUCKET`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_DEFAULT_REGION`, `AWS_ENDPOINT` | server | S3-compatible storage instead of `FILES_DIR` (`AWS_ENDPOINT` for a non-AWS store). The server won't start with neither |
| `SENTRY_DSN` | server | The error tracker's DSN (Sentry, or any service that speaks its protocol, such as GlitchTip). Unset: nothing is sent. Errors and panics go with their message and the request, User and Company ids only |
| `SENTRY_ENVIRONMENT` | server | Optional: the environment name events carry, such as `staging` |
| `DATABASE_URL` | tests | A Postgres 19 superuser; each database test makes its own database |
| `BASE_URL` | end-to-end tests | The server to test, `http://127.0.0.1:3000` by default |
| `LEPTOS_TAILWIND_VERSION` | build | The Tailwind CLI version, `v4.3.5` |

Secrets go in the environment or the deploy platform, never in git; the pre-commit hook refuses `.env*` files.

## Development

### Setup (macOS)

1. Install the Rust toolchain manager and Postgres:
   ```bash
   brew install rustup postgresql@19
   ```
2. Put rustup's `cargo` ahead of any Homebrew `rust`, and pin the Tailwind CLI that cargo-leptos downloads. Add these to `~/.zshrc`:
   ```bash
   export PATH=/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH
   export LEPTOS_TAILWIND_VERSION=v4.3.5
   ```
   The Rust version, `clippy`, `rustfmt` and the `wasm32-unknown-unknown` target come from [rust-toolchain.toml](rust-toolchain.toml) and install on first build.
3. Install the build and test runners:
   ```bash
   cargo install --locked cargo-leptos cargo-nextest
   ```
4. Turn on the repo's git hooks. [.githooks/pre-commit](.githooks/pre-commit) refuses `.env*` files and unformatted Rust; [.githooks/commit-msg](.githooks/commit-msg) refuses a subject that isn't Conventional Commits:
   ```bash
   git config core.hooksPath .githooks
   ```

### Run

The server needs Postgres with the migrations applied. It connects as `hrms_app`, a restricted database role, so row-level security applies; migrations run separately as the table owner (TRD §2, §15).

```bash
docker compose up -d db
OWNER_DATABASE_URL=postgres://postgres@127.0.0.1/hrms cargo run -p server -- migrate
APP_DATABASE_URL=postgres://hrms_app@127.0.0.1/hrms FILES_DIR=files cargo leptos watch
```

Opens on http://127.0.0.1:3000 and rebuilds on save. `/healthz` answers 200 while the database does, 503 otherwise.

### Checks


The same chain CI runs:

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo nextest run && cargo leptos build --release
```

`cargo nextest run` includes database tests (the schema self-check among them), which need `DATABASE_URL` set to a Postgres 19 superuser, e.g. `postgres://postgres@127.0.0.1/hrms` from `docker compose up db`. A throwaway alternative is in [AGENTS.md](AGENTS.md#schema).

End-to-end tests (Playwright, with axe at a desktop and a phone size) run against a running server. Once, install them and their browser; then, with the server up, run them:

```bash
npm ci --prefix end2end && npx --prefix end2end playwright install chromium
npm test --prefix end2end
```

`tests/visual.spec.ts` compares each page at 360, 768 and 1280 with a baseline in `end2end/tests/visual.spec.ts-snapshots/`. Fonts differ between machines, so it runs only in Playwright's Linux image (needs Docker, and skips in a plain `npm test`). After an intended visual change, with the release server up:

```bash
npm run test:visual --prefix end2end          # compare
npm run test:visual:update --prefix end2end   # re-render, then commit the PNGs
```

The load test ([load-test.mjs](scripts/load-test.mjs)) signs up Companies of 20 and 200 Employees, then checks each page and server function against the targets in [TRD §13](docs/trd.md). Run it by hand with the release server up, on a throwaway Postgres started with `-c shared_preload_libraries=pg_stat_statements`:

```bash
OWNER_DATABASE_URL=postgres://postgres@127.0.0.1/hrms node scripts/load-test.mjs
```

CI ([ci.yml](.github/workflows/ci.yml)) runs the chain, then the end-to-end tests against the release build and Postgres 19, on every push to `main` and every pull request, except when only docs change (Markdown, `docs/`, `designs/` apart from `tokens.css` and `shell.css`, `.gitattributes`, `.claude/`). It also runs `cargo sqlx prepare --check`, `cargo audit` and the WebAssembly size limit. When the visual test fails, the run's `playwright-results` artifact holds the expected, actual and diff images.

### Project layout


| Path | Holds |
| --- | --- |
| `app/` | Pages, components and server functions, shared by server and browser |
| `server/` | The axum binary: HTTP layers, scheduled jobs, file storage, migrations |
| `frontend/` | The WebAssembly entry point that hydrates the page |
| `style/` | Tailwind input; `theme.css` is generated from `designs/tokens.css` by `cargo nextest run` |
| `migrations/` | SQL schema (`sqlx migrate`); its self-check is `server/tests/check.sql` |
| `end2end/` | Playwright end-to-end tests, with axe |
| `designs/` | HTML design prototypes: `final/` is approved, `round-*` is history |
| `docs/` | Requirements, technical design, plan, decisions, diagrams and screenshots |
| `scripts/` | `readme-diagrams.mjs` (the live roadmap and data model), `load-test.mjs` and `check-readme-touched.sh` |
| `.github/workflows/` | CI, the image build, and the README diagrams |

### Docs


| Doc | What it answers |
| --- | --- |
| [GLOSSARY.md](GLOSSARY.md) | What each domain word means |
| [docs/requirements.md](docs/requirements.md) | What to build and why |
| [docs/ux-brief.md](docs/ux-brief.md) | Flows F1–F7 and the screen inventory |
| [docs/design-brief.md](docs/design-brief.md) | The design direction |
| [docs/design-system.md](docs/design-system.md) | Tokens, components and accessibility rules |
| [docs/ui-progress.md](docs/ui-progress.md) | How the designs were chosen, round by round |
| [docs/trd.md](docs/trd.md) | How it's built: architecture, security, data rules |
| [docs/implementation-plan.md](docs/implementation-plan.md) | Build order, milestones M0–M9 |
| [docs/adr/](docs/adr/) | Decisions and why they were made |
| [AGENTS.md](AGENTS.md) | Rules for coding agents working here |
| [docs/agents/](docs/agents/) | How agent skills use the issue tracker, labels and domain docs |

## Security and privacy

- **Tenancy:** row-level security on every Company table, as a backstop behind the app's own checks; the app role can't bypass it.
- **Sign-in:** argon2id passwords of 12+ characters, sessions that end after 8 hours idle or 14 days, lock-out after repeated failures per email and per address.
- **Sensitive data:** pay, bank, ID and tax numbers and sensitive documents are masked by default, even to their owner; each reveal is logged first, and Managers never receive them in any response.
- **Audit:** append-only field history and access log, written in the same transaction as the change.
- **Browser:** a per-page Content Security Policy, self-hosted fonts, same-origin checks on every server function.
- **Supply chain:** `cargo audit` on every CI run and weekly ([audit.yml](.github/workflows/audit.yml)); weekly Dependabot update PRs for Cargo, npm and GitHub Actions ([dependabot.yml](.github/dependabot.yml)); secrets never enter git (pre-commit hook).
- **GitHub settings for the owner** (Settings → Advanced Security): turn on Dependabot alerts, Dependabot security updates, secret scanning and push protection. Each is a repository setting, so no file here can turn it on.

The full rules are in [TRD §2–§5](docs/trd.md).

## Deploy

[image.yml](.github/workflows/image.yml) builds the container on every push to `main` (and on pull requests that change the `Dockerfile`, `.dockerignore`, `rust-toolchain.toml` or that workflow). On `main` it also:

1. pushes the image to `ghcr.io/jkingz/hrms`, tagged with the commit and `main`;
2. runs `server migrate` from that image, as the owner role.

Step 2 logs a notice and skips until its secret exists. A migration is never edited once merged: every schema change is a new numbered file.

Vercel deploys `main` on its own: its Git integration builds the `Dockerfile` on each push to `main` (about 26 to 33 minutes) and cancels the build for every other branch ([vercel.json](vercel.json), `ignoreCommand`). It runs beside step 2, so the migration usually lands first but isn't guaranteed to.

On SIGTERM the server stops taking connections and gives requests in flight and the job round 30 s, so the platform's stop timeout must be at least 35 s (`stop_grace_period` in [compose.yaml](compose.yaml)).

### Staging

Vercel runs the container, Neon holds Postgres and Cloudflare R2 holds Documents, all on free tiers ([ADR 0008](docs/adr/0008-staging-on-vercel-neon-r2.md)). Everything is in Singapore: Vercel's `sin1`, Neon's AWS Singapore (`ap-southeast-1`), and an R2 location hint of Asia-Pacific.

**One-time setup.**

1. **Neon:** create a project. Copy the owner's *direct* connection string (not `-pooler`) and set `sslmode=verify-full`, dropping `channel_binding`, which sqlx ignores.
2. **GitHub:** create an environment named `staging` with the secret `OWNER_DATABASE_URL` (that string). Merge to `main` (or re-run the workflow) so the migration creates `hrms_app`.
3. **Neon:** as the owner, run `alter role hrms_app password '<new password>'`. The password lives only in Neon and Vercel.
4. **Cloudflare:** create an R2 bucket, and an API token with read and write on that bucket only.
5. **Vercel:** from a checkout, run `vercel link --project hrms`, which connects the GitHub repository. Set these environment variables for Production (`vercel env add <name> production`), then deploy once with `vercel deploy --prod`:

| Variable | Value |
| --- | --- |
| `PORT` | `8080`, the port the server listens on |
| `APP_DATABASE_URL` | Neon direct string with user `hrms_app` and its password, `sslmode=verify-full` |
| `AWS_BUCKET` | the R2 bucket name |
| `AWS_ENDPOINT` | `https://<account-id>.r2.cloudflarestorage.com` |
| `AWS_DEFAULT_REGION` | `auto` |
| `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` | from the R2 token |

Instances scale down after 5 minutes idle, so the first visit after waits for a cold start, and scheduled jobs run only while an instance is up. Requests are capped at 4.5 MB, so staging rejects Documents over that size. An uptime check, if you add one, should hit `/`, never `/healthz`: that one queries the database and keeps Neon awake.

### Monitoring

- **Errors:** set `SENTRY_DSN` (Configuration). Every `error`-level log line and every panic becomes an event. It carries the message, the request, User and Company ids, the release and the environment, and nothing else: no names, emails, Sensitive values, cookies, headers or query strings (`server/src/http.rs`, tested there). Turn on the tracker's alert for new issues.
- **Uptime (production):** point an uptime monitor (the tracker's own, or any other) at `https://<host>/healthz` every minute. Alert after 2 failures in a row, by email to the owner. `/healthz` answers 503 when the database doesn't, so the alert covers the app and its database. On staging, check `/` instead (above).

## Contributing

Read [AGENTS.md](AGENTS.md) first: working rules, the skill for each stage, and the checks. In short:

- Use the words in [GLOSSARY.md](GLOSSARY.md) in code, UI copy and docs. Decisions are in [docs/adr/](docs/adr/); reversing one needs a new ADR.
- One issue, one branch, one pull request, merged with a merge commit ([git workflow](.claude/skills/git-workflow/SKILL.md)).
- **Every pull request shows its evidence:** the failing then passing test or command output. One that adds a screen or changes a layout also carries a before and after screenshot at desktop size (and phone, if that layout changes), in a `ui-evidence` artifact on the pull request's Artifacts tab ([how](AGENTS.md#workflow)).
- A pull request that changes setup, build or deploy updates this README; CI checks it (`scripts/check-readme-touched.sh`), except on Dependabot's version bumps.

## License

No license has been chosen yet. All rights reserved until one is added.
