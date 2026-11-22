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

```bash
cargo leptos watch
```

Opens on http://127.0.0.1:3000 and rebuilds on save.

## Check

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo nextest run && cargo leptos build --release
```

The schema has its own self-check on a throwaway Postgres; the command is in [AGENTS.md](AGENTS.md#schema).

CI ([.github/workflows/ci.yml](.github/workflows/ci.yml)) runs this chain on every push to `main` and every pull request, plus the schema self-check against Postgres 17, `cargo audit`, a WebAssembly size limit (1 MB gzipped) and the container image build.

## Docker

```bash
docker compose up db
```

Starts Postgres 17 on `127.0.0.1:5432` (database `hrms`, user `postgres`, no password: local only).

```bash
docker compose up --build
```

Builds the production image from the [Dockerfile](Dockerfile) and serves it on http://127.0.0.1:8080, with the database alongside.

## Layout

| Path | Holds |
| --- | --- |
| `app/` | Pages, components and server functions, shared by server and browser |
| `server/` | The axum binary |
| `frontend/` | The WebAssembly entry point that hydrates the page |
| `style/` | Tailwind input; `theme.css` is generated from `designs/tokens.css` by `cargo nextest run` |
| `migrations/` | SQL schema and its self-check |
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
