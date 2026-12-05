# HRMS

A responsive web HR system for small businesses (10–200 staff): one trusted place for employee records, leave and payroll prep, with light self-service for employees and leave approvals for managers.

**Status:** design and planning are done; building is at milestone M0 of the [implementation plan](docs/implementation-plan.md). The app has sign-up (`/sign-up`), sign-in and sign-out so far.

## Stack

Rust end to end ([ADR 0001](docs/adr/0001-rust-stack-leptos-axum-postgres.md)):

- **UI:** Leptos 0.8, server-rendered then hydrated in the browser (WebAssembly)
- **Server:** axum, built and run with `cargo-leptos`
- **Database:** PostgreSQL 19 with `sqlx`
- **Styling:** Tailwind CSS v4, themed from the design tokens ([ADR 0002](docs/adr/0002-tailwind-from-tokens-shadcn-behaviour-only.md))
- **Tests:** `cargo-nextest`

## Setup (macOS)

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

## Run

The server needs Postgres with the migrations applied. It connects as `hrms_app`, a restricted database role, so row-level security applies; migrations run separately as the table owner (TRD §2, §15). Both URLs come from the environment:

```bash
docker compose up -d db
```

```bash
OWNER_DATABASE_URL=postgres://postgres@127.0.0.1/hrms cargo run -p server -- migrate
```

```bash
APP_DATABASE_URL=postgres://hrms_app@127.0.0.1/hrms FILES_DIR=files cargo leptos watch
```

Opens on http://127.0.0.1:3000 and rebuilds on save. `/healthz` answers 200 while the database does, 503 otherwise. The server refuses to start if `APP_DATABASE_URL` is a role that owns tables or bypasses RLS.

Documents go to the folder `FILES_DIR`. With `AWS_BUCKET` set (plus `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_DEFAULT_REGION`, and `AWS_ENDPOINT` for a non-AWS store) they go to S3-compatible storage instead. The server won't start with neither.

## Check

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo nextest run && cargo leptos build --release
```

`cargo nextest run` includes database tests (the schema self-check among them), which need `DATABASE_URL` set to a Postgres 19 superuser, e.g. `postgres://postgres@127.0.0.1/hrms` from `docker compose up db`. A throwaway alternative is in [AGENTS.md](AGENTS.md#schema).

End-to-end tests (Playwright, with axe at a desktop and a phone size) run against a running server, `cargo leptos watch` from [Run](#run) by default or `BASE_URL` if set. Once, install them and their browser:

```bash
npm ci --prefix end2end && npx --prefix end2end playwright install chromium
```

Then, with the server up:

```bash
npm test --prefix end2end
```

`tests/visual.spec.ts` compares each page at 360, 768 and 1280 with a baseline in `end2end/tests/visual.spec.ts-snapshots/`. Fonts differ between machines, so it runs only in Playwright's Linux image, in CI and here (needs Docker, and skips in a plain `npm test`). After an intended visual change, with the release server up, re-render the baselines and commit the PNGs:

```bash
npm run test:visual --prefix end2end          # compare
npm run test:visual:update --prefix end2end   # re-render
```

When it fails in CI, the run's `playwright-results` artifact holds the expected, actual and diff images.

CI ([.github/workflows/ci.yml](.github/workflows/ci.yml)) runs this chain, then the end-to-end tests against the release build, against Postgres 19 on every push to `main` and every pull request, except when only docs change (Markdown, `docs/`, `designs/` apart from `tokens.css` and `shell.css`, `.gitattributes`, `.claude/`). It also runs `cargo sqlx prepare --check`, `cargo audit` and a WebAssembly size limit (1 MB gzipped). The container image builds in [.github/workflows/image.yml](.github/workflows/image.yml) on every push to `main`, and on pull requests that change the `Dockerfile`, `.dockerignore`, `rust-toolchain.toml` or that workflow. On `main` it also pushes the image and deploys staging (below).

## Docker

```bash
docker compose up db
```

Starts Postgres 19 on `127.0.0.1:5432` (database `hrms`, user `postgres`, no password: local only).

```bash
docker compose up --build
```

Builds the production image from the [Dockerfile](Dockerfile), runs the migrations as the owner, then serves it on http://127.0.0.1:8080 as `hrms_app`, with the database alongside.

## Staging

Render runs the container, Neon holds Postgres and Cloudflare R2 holds Documents, all on free tiers ([ADR 0005](docs/adr/0005-staging-on-render-neon-r2.md)). Every push to `main` runs [image.yml](.github/workflows/image.yml):

1. It builds the image and pushes it to `ghcr.io/jkingz/hrms`, tagged with the commit and `main`.
2. It runs `server migrate` from that image, as the owner role.
3. It calls Render's deploy hook for that commit's image.

Steps 2 and 3 each log a notice and skip until their secret below exists.

**One-time setup.** Everything goes in Singapore: Render's Singapore region, Neon's AWS Singapore (`ap-southeast-1`), and an R2 location hint of Asia-Pacific.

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

## Layout

| Path | Holds |
| --- | --- |
| `app/` | Pages, components and server functions, shared by server and browser |
| `server/` | The axum binary |
| `frontend/` | The WebAssembly entry point that hydrates the page |
| `style/` | Tailwind input; `theme.css` is generated from `designs/tokens.css` by `cargo nextest run` |
| `end2end/` | Playwright end-to-end tests, with axe |
| `migrations/` | SQL schema (`sqlx migrate`); its self-check is `server/tests/check.sql` |
| `designs/` | HTML design prototypes: `final/` is approved, `round-*` is history |
| `docs/` | Requirements, technical design, plan and decisions |
| `.github/workflows/` | CI |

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
| [docs/implementation-plan.md](docs/implementation-plan.md) | Build order, milestones M0–M8 |
| [docs/adr/](docs/adr/) | Decisions and why they were made |
| [AGENTS.md](AGENTS.md) | Rules for coding agents working here |
| [docs/agents/](docs/agents/) | How agent skills use the issue tracker, labels and domain docs |
