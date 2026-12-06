# HRMS

**One trusted place for a small company's people, leave and payroll prep.** Employee records with an audit trail, leave that routes itself to the right approver, and light self-service from a phone, for companies of 10 to 200 people.

[![CI](https://github.com/jkingz/hrms/actions/workflows/ci.yml/badge.svg)](https://github.com/jkingz/hrms/actions/workflows/ci.yml)
[![Image](https://github.com/jkingz/hrms/actions/workflows/image.yml/badge.svg)](https://github.com/jkingz/hrms/actions/workflows/image.yml)
![Rust](https://img.shields.io/badge/Rust-Leptos%200.8%20%C2%B7%20axum-132038)
![PostgreSQL](https://img.shields.io/badge/PostgreSQL-19%20with%20RLS-2A55BD)

![A Manager's inbox: two leave requests from their team, the selected one showing dates, working days, who else is off and the balance after](docs/screenshots/manager-inbox.png)

## What it does

| For | What they get |
| --- | --- |
| **HR admins** | A setup checklist, the employee directory and records (S9) with field history and logged reveals of sensitive values, CSV import, invites, proposed changes to approve, leave on anyone's behalf, first-year Allowances and Adjustments, and the access log |
| **Managers** | An inbox of their team's leave, with overlaps and the balance after, and a team leave calendar |
| **Employees** | A phone-first home: their balances, a leave request that counts working days as they tap, their own profile, documents and notifications |

| | |
| --- | --- |
| ![The People directory with six employees, their job titles, managers and status](docs/screenshots/people.png) | ![An employee's profile: Job section with manager and start date, Pay, Personal](docs/screenshots/employee-profile.png) |
| **People**: search, filter by status, incomplete records first | **Employee profile (S9)**: every section editable by HR, every change in history |
| ![The team leave calendar for December 2026 with two pending requests](docs/screenshots/team-leave.png) | ![The public homepage](docs/screenshots/homepage.png) |
| **Team leave**: who's off when, weekends and Company holidays shaded | **Public homepage (P1)**, with Privacy and Terms |

<p>
  <img src="docs/screenshots/phone-home.png" width="260" alt="An employee's phone home: profile reminder, annual and sick balances, Request leave, and a pending request">
  &nbsp;
  <img src="docs/screenshots/phone-request-leave.png" width="260" alt="Request leave on a phone: leave type, a month calendar with the chosen days, 5 working days, annual balance 20 to 15">
</p>

*Employees use it from a phone: their balances, and a request that counts working days and shows the balance after before they send it.*

### Leave, end to end

![State machine of a leave request: pending with its approver, or approved when HR records it; then approved, declined, withdrawn, or cancelled with days returned](docs/diagrams/leave-lifecycle.svg)

- **Working days** exclude weekends and Company holidays, and are fixed when the request is sent. A request across months or years is split per month, so each Leave year and Pay period gets its own share.
- **Balance** = Allowance + Carried over + Adjustment − approved days. Days beyond it go as Unpaid days when the Leave type allows, or the request is blocked with the reason.
- **Approval** goes to the Manager on record, or to HR when there's none or the Manager's login is disabled. HR can decide instead (the Override) and re-date leave; both are in the request's history.
- **Carry-over** runs as an hourly job: on a new Leave year, unused days of a carry-over Leave type become Carried over. Run it again and nothing changes.

Domain words (Allowance, Leave year, Rehire …) mean exactly what [GLOSSARY.md](GLOSSARY.md) says.

## Status

Built in milestones ([implementation plan](docs/implementation-plan.md)); GitHub issues and pull requests are the live record.

| Milestone | |
| --- | --- |
| M0 Foundations · M1 Sign-up, sign-in, sessions · M2 Company setup · M2b Public pages | Done |
| M3 Employee records · M4 Import, invites, self-service | Done |
| M5 Leave | Finishing: the last issue is in review |
| M6 Payroll export · M7 Offboarding and retention · M8 Hardening · M9 UI polish | Next |

## How it's built

![Architecture: browser to HTTP layers to server functions, which check the session and permission, then read and write PostgreSQL inside one Company under row-level security; documents go to a file store; hourly jobs run per Company](docs/diagrams/architecture.svg)

Rust end to end, one binary ([ADR 0001](docs/adr/0001-rust-stack-leptos-axum-postgres.md)):

- **UI:** Leptos 0.8, server-rendered and then hydrated (WebAssembly, under 1 MB gzipped, checked in CI). Forms post and pages render without JavaScript, too.
- **Server:** axum, with a strict per-page CSP, same-origin checks on server functions, per-IP rate limits, and one JSON log line per request with no personal values.
- **Data:** PostgreSQL 19 via `sqlx`. Each request runs in one transaction with its Company set, and row-level security keeps every Company to its own rows. The server connects as `hrms_app`, which owns nothing and can't bypass RLS; it refuses to start otherwise.
- **Permissions:** one `authorize()` for every server function, one row per action in [TRD §3](docs/trd.md)'s table, tested cell by cell. A Manager is a relationship, never a role ([ADR 0003](docs/adr/0003-manager-is-a-relationship.md)).
- **Audit:** every change writes `field_change` rows in the same transaction; pay, bank and ID values are masked until revealed, and each reveal is logged before the value is returned. History rows can't be edited.
- **Documents:** a folder locally, any S3-compatible store (Cloudflare R2 on staging) in production.
- **Styling:** Tailwind CSS v4, generated from [`designs/tokens.css`](designs/tokens.css) ([ADR 0002](docs/adr/0002-tailwind-from-tokens-shadcn-behaviour-only.md)), to the [design system](docs/design-system.md).

The diagrams' sources are in [`docs/diagrams/`](docs/diagrams/) (open the `.html`; the `.svg` is exported from it).

## Quick start

With Docker, the whole app and its database:

```bash
docker compose up --build
```

It builds the production image from the [Dockerfile](Dockerfile), runs the migrations as the owner, and serves http://127.0.0.1:8080 as `hrms_app`. Sign up to create a Company and its first HR admin.

## Develop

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

### Configuration

| Variable | Needed by | What it is |
| --- | --- | --- |
| `APP_DATABASE_URL` | server | Postgres as `hrms_app`; the server refuses a role that owns tables or bypasses RLS |
| `OWNER_DATABASE_URL` | `server migrate` | Postgres as the table owner, for migrations only |
| `FILES_DIR` | server | Folder for Documents, when there's no bucket |
| `AWS_BUCKET`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_DEFAULT_REGION`, `AWS_ENDPOINT` | server | S3-compatible storage instead of `FILES_DIR` (`AWS_ENDPOINT` for a non-AWS store). The server won't start with neither |
| `DATABASE_URL` | tests | A Postgres 19 superuser; each database test makes its own database |
| `BASE_URL` | end-to-end tests | The server to test, `http://127.0.0.1:3000` by default |
| `LEPTOS_TAILWIND_VERSION` | build | The Tailwind CLI version, `v4.3.5` |

Secrets go in the environment or the deploy platform, never in git; the pre-commit hook refuses `.env*` files.

### Check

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

CI ([ci.yml](.github/workflows/ci.yml)) runs the chain, then the end-to-end tests against the release build and Postgres 19, on every push to `main` and every pull request, except when only docs change (Markdown, `docs/`, `designs/` apart from `tokens.css` and `shell.css`, `.gitattributes`, `.claude/`). It also runs `cargo sqlx prepare --check`, `cargo audit` and the WebAssembly size limit. When the visual test fails, the run's `playwright-results` artifact holds the expected, actual and diff images.

## Deploy

[image.yml](.github/workflows/image.yml) builds the container on every push to `main` (and on pull requests that change the `Dockerfile`, `.dockerignore`, `rust-toolchain.toml` or that workflow). On `main` it also:

1. pushes the image to `ghcr.io/jkingz/hrms`, tagged with the commit and `main`;
2. runs `server migrate` from that image, as the owner role;
3. calls Render's deploy hook for that commit's image.

Steps 2 and 3 each log a notice and skip until their secret exists. A migration is never edited once merged: every schema change is a new numbered file.

### Staging

Render runs the container, Neon holds Postgres and Cloudflare R2 holds Documents, all on free tiers ([ADR 0005](docs/adr/0005-staging-on-render-neon-r2.md)). Everything is in Singapore: Render's Singapore region, Neon's AWS Singapore (`ap-southeast-1`), and an R2 location hint of Asia-Pacific.

**One-time setup.**

1. **Neon:** create a project. Copy the owner's *direct* connection string (not `-pooler`) and set `sslmode=verify-full`, dropping `channel_binding`, which sqlx ignores.
2. **GitHub:** create an environment named `staging` with two secrets: `OWNER_DATABASE_URL` (that string) and `RENDER_DEPLOY_HOOK_URL` (from step 6). Merge to `main` (or re-run the workflow) so the migration creates `hrms_app`.
3. **Neon:** as the owner, run `alter role hrms_app password '<new password>'`. The password lives only in Neon and Render.
4. **Cloudflare:** create an R2 bucket, and an API token with read and write on that bucket only.
5. **GitHub:** create a token with `read:packages`, so Render can pull the private image.
6. **Render:** add that token as a registry credential for `ghcr.io`. Create a web service from the image `ghcr.io/jkingz/hrms:main` (port 8080, health check `/healthz`), then copy its deploy hook into the GitHub secret. Set these environment variables:

| Variable | Value |
| --- | --- |
| `APP_DATABASE_URL` | Neon direct string with user `hrms_app` and its password, `sslmode=verify-full` |
| `AWS_BUCKET` | the R2 bucket name |
| `AWS_ENDPOINT` | `https://<account-id>.r2.cloudflarestorage.com` |
| `AWS_DEFAULT_REGION` | `auto` |
| `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` | from the R2 token |

The free service sleeps after 15 minutes idle, and scheduled jobs don't run while it sleeps. An uptime check, if you add one, should hit `/`, never `/healthz`: that one queries the database and keeps Neon awake.

## Security

- **Tenancy:** row-level security on every Company table, as a backstop behind the app's own checks; the app role can't bypass it.
- **Sign-in:** argon2id passwords of 12+ characters, sessions that end after 8 hours idle or 14 days, lock-out after repeated failures per email and per address.
- **Sensitive data:** pay, bank, ID and tax numbers and sensitive documents are masked by default, even to their owner; each reveal is logged first, and Managers never receive them in any response.
- **Audit:** append-only field history and access log, written in the same transaction as the change.
- **Browser:** a per-page Content Security Policy, self-hosted fonts, same-origin checks on every server function.

The full rules are in [TRD §2–§5](docs/trd.md).
## Layout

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
| `scripts/` | `pr-assets.sh`, which publishes PR screenshots |
| `.github/workflows/` | CI and the image build |

## Docs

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

## Contributing

- One branch and one pull request per issue, from an up-to-date `main`; Conventional Commits; merge commits, never squash. The details are in [.claude/skills/git-workflow/SKILL.md](.claude/skills/git-workflow/SKILL.md).
- **Every pull request shows before and after.** A change anyone can see carries screenshots from the release build at desktop and phone size, side by side, and a short GIF for a flow; a change with nothing to see shows the failing then passing test. Publish images with `scripts/pr-assets.sh <pr> <files>` (they live on the `pr-assets` branch, never on `main`) and paste the Markdown it prints.
- Run the [checks](#check) before you push; CI runs them again.
