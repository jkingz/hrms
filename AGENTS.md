# HRMS

HR system for small companies: employee records, leave and payroll export. Design and planning are done. M0 is under way; setup and layout are in [README.md](README.md).

## Rules

1. **Be concise.** State the change, the result, and the one thing you need from me.
2. **No "done" without a command.** Name the command run and what it printed. Untested = "not verified".
3. **Scope is the request.** A nearby problem is one line in the reply, never in the diff.
4. **Delete unused, but prove it.** Grep callers first; say what you removed and how you checked.
5. **End clean.** No orphaned dev server, database or background job.
6. **Secrets stay secret.** Reference by name, never value. `.env*` never enters git.
7. **Git actions need my go-ahead.** Commit, push, PR or merge only when asked. No `--no-verify`, no force-push to a shared branch.
8. **Unknowns are labelled, not invented.** Once code exists it is the truth; when a doc disagrees, fix the doc.
9. **Every screen ships its states.** Skeleton, empty and error states, and responsive at 360/768/1280 ([design-system §13](docs/design-system.md)).

Coding mode: Ponytail (full), the smallest complete change; known limits get a `shortcut:` comment.

Rust: write and review to the `rust-best-practices` skill; the workspace lints in `Cargo.toml` hold its checkable rules. House conventions win: `shortcut:` comments, scenario-style database tests, errors as `sqlx::Result` plus user-facing text.

## Workflow

| Stage | Skill |
| --- | --- |
| Stress-test an idea | `/grilling` |
| Tickets | `/to-tickets` (from the implementation plan or a spec) → GitHub issues |
| Triage | `/triage` |
| Domain terms and decisions | `/domain-modeling` → `GLOSSARY.md`, `docs/adr/` |
| Build | `/implement`, or `/tdd` for risky logic (leave counting, balances, permissions, CSV) |
| Bug | `/diagnosing-bugs` |
| Review | `/code-review` (vs TRD and plan), `/ponytail-review` (bloat, safety) |
| Branch, commit, push, PR, merge | `/git-workflow` |
| PR body | `/pr` |
| Watch a PR to ready | `/babysitting-a-pr` |
| Post on a PR or issue | `/leaving-pr-comment` |
| Design (resume) | `/uxui-workflow` |

**PR body.** An AI-written PR body starts with this note, before "Closes #n". Get `<login>` from `gh api user -q .login` when you open the PR (never hardcode it; plain link, no `@`):

```markdown
> [!NOTE]
> Written by Claude Code for the PR Author: [<img src="https://github.com/<login>.png?size=20" width="20" height="20" align="absmiddle" alt=""> <login>](https://github.com/<login>). Verify independently.
```

For another tool, change the tool name.

**PR evidence.** Every PR body shows the failing then passing test or command output. Only a PR that adds a screen or changes a screen's layout also carries screenshots, to keep token use down: one before/after pair from the release build at desktop (1280), plus a phone pair only when the phone layout changes (a new screen has no before). Open only the after images to check them. Copy, state and logic changes need none, and no GIFs unless I ask. Screenshots go in a `ui-evidence` artifact on the PR's **Artifacts** tab, not in the body, which links to it. Write a Markdown report that references the local images, then:

```bash
gh extension install github/gh-pr-artifact   # once
gh pr-artifact publish <pr> --name ui-evidence --body-file report.md --attach before.png --attach after.png   # one --attach per image
```

An artifact belongs to the PR's head commit: after a push that changes what the screenshots show, retake them and publish again under the same name. A PR that needs screenshots isn't ready without its artifact. Never delete the `pr-assets` branch: older PRs link to its images.

Project docs live in `docs/`, not the root. A skill that reads or writes `requirements.md`, `ux-brief.md`, `design-brief.md`, `design-system.md` or `ui-progress.md` uses the copy in `docs/`.

## Status

GitHub is the single source of truth for progress: read it fresh, keep no status file.

- **Status line.** Every reply that touched an issue or PR ends with one line: `Status: #<issue> <title> → <branch / PR #, CI state> · next: #<n>`.
- **"Status" asked** (also "project status", "where did we leave off"). Gather it all fresh, then report these sections in this order:
  1. **Where you left off:** current branch, uncommitted changes (`git status --short`), the last 3 merged PRs (`gh pr list --state merged -L 3`) and when.
  2. **Milestone:** the first milestone in `docs/implementation-plan.md` whose "Done when" isn't met. List its bullets as done (struck through, or the issue is closed) or open (with its issue number), then its "Done when", then the milestones after it in one line.
  3. **Design:** the "Current round" line of `docs/ui-progress.md`, plus the screens the current milestone needs that have no final design. When the plan's Design status table disagrees with `ui-progress.md`, `ui-progress.md` wins: say so.
  4. **Issues:** run `gh issue list --state open --json number,title,labels` and count each issue's open blockers (see `docs/agents/issue-tracker.md`). Group them as **in review** (open PRs, the issue each closes, CI state), **next up** (unblocked `ready-for-agent`, lowest number first), **blocked** (and by what), **needs you** (`ready-for-human`, `needs-info`).
  5. **Continue with:** one sentence naming the single next action.

## Agent skills

### Issue tracker

GitHub Issues in jkingz/hrms, via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

The default five: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.

## Checks

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo nextest run && LEPTOS_TAILWIND_VERSION=v4.3.5 cargo leptos build --release   # same chain as CI (TRD §16)
```

`cargo nextest run` needs `DATABASE_URL` (see [Schema](#schema)). CI also runs `cargo sqlx migrate run` and `cargo sqlx prepare --workspace --check`.

## README

[README.md](README.md) keeps one structure, in this order: centred header (name, one line, badges, the tour GIF), Contents, Features (a screenshot beside its text, one row per area), Status and roadmap, Architecture (with the data model and a leave request), Quick start, Configuration, Development, Security and privacy, Deploy, Contributing, License.

- **Generated, never edited by hand:** the roadmap and the data model. `scripts/readme-diagrams.mjs` draws them from the plan, the issues and the migrated schema, and `readme-diagrams.yml` publishes them to the `readme-assets` branch on every merge and issue change. A new issue names its milestone in a `## Parent` line (as `/to-tickets` writes it); a new table gets its area in the script's `AREAS`.
- **Kept current in the same PR:** a change to setup, build or deploy updates the README (CI: `scripts/check-readme-touched.sh`); a change to a screen the README shows retakes its screenshot in `docs/screenshots/`; a change to the request path or the leave rules updates `docs/diagrams/` and re-exports its SVG.

## Where things are decided

- **Vocabulary:** [GLOSSARY.md](GLOSSARY.md). Use its terms in code, schema, UI copy and docs; each term lists the words it replaces. When a concept is new or changes meaning, update the glossary before the code.
- **What to build:** [docs/requirements.md](docs/requirements.md).
- **How to build it:** [docs/trd.md](docs/trd.md) (referred to as `§N`), with permissions in §3 and sensitive data in §4.
- **Build order:** [docs/implementation-plan.md](docs/implementation-plan.md), milestones M0–M8, each with a "done when".
- **Decisions:** [docs/adr/](docs/adr/). Reversing one takes a new ADR that supersedes it.
- **UI:** [docs/design-system.md](docs/design-system.md) and the approved screens in `designs/final/`. `designs/round-*` are earlier explorations, kept for history. Flows (F1–F7) and screens (S1–S20, E1–E6) are in [docs/ux-brief.md](docs/ux-brief.md).

## Schema

Staging (Neon) has every file in [migrations/](migrations/) applied, and CI migrates it on each merge to `main`. So a migration is never edited once merged: every schema change is a new numbered file (`0003_<what>.sql`), and sqlx refuses to run when an applied file's checksum changes. Update the self-check [server/tests/check.sql](server/tests/check.sql) alongside; it isn't a migration, so it changes in place.

The self-check is a `#[sqlx::test]` in `cargo nextest run`, so the suite needs `DATABASE_URL` pointing at a Postgres 19 superuser (`docker compose up db` gives `postgres://postgres@127.0.0.1/hrms`). Without Docker, on a throwaway Postgres:

```bash
export PATH=/opt/homebrew/opt/postgresql@19/bin:$PATH LC_ALL=en_US.UTF-8   # Postgres refuses to start without a valid locale
D=/tmp/hrmsck; rm -rf $D; mkdir $D; initdb -D $D/db -U postgres >/dev/null
pg_ctl -D $D/db -o "-p 54329 -k $D -c listen_addresses=127.0.0.1" -l $D/log -w start
DATABASE_URL=postgres://postgres@127.0.0.1:54329/postgres cargo nextest run
pg_ctl -D $D/db stop; rm -rf $D
```

## Before a new feature

Always start from a current `main`, never from the last feature branch:

```bash
git switch main && git pull origin main   # then check `git status --short` is clean and `git log -3 --oneline` shows the last merged PR
```

Then cut the branch. If `main` can't fast-forward or the tree isn't clean, stop and tell me.

## Cleanup after a feature is merged

**Remind me.** At the start of each new feature (after the pull above), and whenever a PR of mine merges, run the checks below and give me one line: `Cleanup due: <what>` or `Cleanup: nothing due`. Don't delete anything I haven't approved, except what step 1 lists as safe.

- `git worktree list`: any worktree whose branch is in `git branch --merged main` is stale.
- `git branch --merged main`: merged local branches still around.
- `du -sh target ../HRMS-*/target 2>/dev/null`: due when a `target/` passes 10 GB, or any worktree `target/` belongs to a stale worktree.
- `pgrep -fl "target/release/server|postgres -D|cargo"` and `lsof -i :3000 -i :54329`: leftover dev server, database or build from an earlier session (rule 5).


Feature work often happens in a git worktree beside this checkout (`../HRMS-<feature>`), and each worktree has its own multi-GB `target/`. When a feature branch has been merged into `main`:

1. If it was built in a worktree, check `git -C <worktree> status --short` is empty, then from this checkout run `git worktree remove <worktree>` and `git branch -d <branch>`. Removing the worktree deletes its `target/` too.
2. In this checkout, when `target/` is over 10 GB, run `cargo clean -p server -p app -p frontend`. It deletes only the workspace crates' build files (most of the size, in `target/debug/build/<crate>/<hash>/`), keeps the compiled dependencies, and the next build rebuilds just those three. `cargo sweep` can't do this: it doesn't look in Cargo's per-crate `build/` folders and cleans nothing. Don't run a plain `cargo clean` unless asked: it forces a full rebuild.
3. Never remove a worktree with uncommitted changes, or one whose branch isn't merged (`git branch --merged main` must list it).
