# HRMS

A responsive web HR system for small businesses (10–200 staff): one trusted place for employee records, leave and payroll prep, with light self-service for employees and leave approvals for managers.

**Status:** design and planning are done; building is at milestone M0 of the [implementation plan](docs/implementation-plan.md). The app serves one page so far.

## Stack

Rust end to end ([ADR 0001](docs/adr/0001-rust-stack-leptos-axum-postgres.md)):

- **UI:** Leptos 0.8, server-rendered then hydrated in the browser (WebAssembly)
- **Server:** axum, built and run with `cargo-leptos`
- **Database:** PostgreSQL 17 with `sqlx`
- **Styling:** Tailwind CSS v4, themed from the design tokens ([ADR 0002](docs/adr/0002-tailwind-from-tokens-shadcn-behaviour-only.md))
- **Tests:** `cargo-nextest`

## Setup (macOS)

1. Install the Rust toolchain manager and Postgres:
   ```bash
   brew install rustup postgresql@17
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

## Run

The server needs Postgres with the migrations applied. It connects as `hrms_app`, a restricted database role, so row-level security applies; migrations run separately as the table owner (TRD §2, §15). Both URLs come from the environment:

```bash
docker compose up -d db
```

```bash
OWNER_DATABASE_URL=postgres://postgres@127.0.0.1/hrms cargo run -p server -- migrate
```

```bash
APP_DATABASE_URL=postgres://hrms_app@127.0.0.1/hrms FILES_DIR=target/files cargo leptos watch
```

Opens on http://127.0.0.1:3000 and rebuilds on save. `/healthz` answers 200 while the database does, 503 otherwise. The server refuses to start if `APP_DATABASE_URL` is a role that owns tables or bypasses RLS.

Documents go to the folder `FILES_DIR`. With `AWS_BUCKET` set (plus `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_DEFAULT_REGION`, and `AWS_ENDPOINT` for a non-AWS store) they go to S3-compatible storage instead. The server won't start with neither.

## Check

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo nextest run && cargo leptos build --release
```

`cargo nextest run` includes database tests (the schema self-check among them), which need `DATABASE_URL` set to a Postgres 17 superuser, e.g. `postgres://postgres@127.0.0.1/hrms` from `docker compose up db`. A throwaway alternative is in [AGENTS.md](AGENTS.md#schema).

CI ([.github/workflows/ci.yml](.github/workflows/ci.yml)) runs this chain against Postgres 17 on every push to `main` and every pull request, except when only docs change (Markdown, `docs/`, `designs/` apart from `tokens.css` and `shell.css`, `.gitattributes`, `.claude/`). It also runs `cargo sqlx prepare --check`, `cargo audit` and a WebAssembly size limit (1 MB gzipped). The container image builds in [.github/workflows/image.yml](.github/workflows/image.yml) on every push to `main`, and on pull requests that change the `Dockerfile`, `.dockerignore`, `rust-toolchain.toml` or that workflow.

## Docker

```bash
docker compose up db
```

Starts Postgres 17 on `127.0.0.1:5432` (database `hrms`, user `postgres`, no password: local only).

```bash
docker compose up --build
```

Builds the production image from the [Dockerfile](Dockerfile), runs the migrations as the owner, then serves it on http://127.0.0.1:8080 as `hrms_app`, with the database alongside.

## Layout

| Path | Holds |
| --- | --- |
| `app/` | Pages, components and server functions, shared by server and browser |
| `server/` | The axum binary |
| `frontend/` | The WebAssembly entry point that hydrates the page |
| `style/` | Tailwind input; `theme.css` is generated from `designs/tokens.css` by `cargo nextest run` |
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
