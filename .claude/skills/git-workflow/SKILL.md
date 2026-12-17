---
name: git-workflow
description: Branch, commit, push and PR conventions for this repo. Use when the user asks to commit, push, open or update a PR, merge, or asks how git is done here.
---

# Git workflow

AGENTS.md rule 7 comes first: commit, push, PR or merge only when the user asks in this conversation. One go-ahead covers the action named, not the next one.

Three hooks enforce part of this. `.githooks/pre-commit` refuses staged secrets and unformatted Rust, and `.githooks/commit-msg` refuses a subject that isn't Conventional Commits (both need `git config core.hooksPath .githooks`, README §Setup). `.claude/hooks/block-dangerous-git.sh` stops the agent from running `--no-verify`, force-push, push to `main`, `reset --hard`, `clean -f`, `branch -D`, `checkout .`/`restore .` and `git add -A`/`.`. A block means: ask the user to run it, don't work around it.

## Branch

- One branch per issue, cut from an up-to-date `main`: `git switch main && git pull && git switch -c <type>/<slug>`.
- `<type>` is the commit type of the main change (below); `<slug>` is the issue in a few kebab-case words: `feat/sign-in`, `fix/compose-db-volume`, `docs/plan-m0`.

## Commit

- **Before `git add`:** run `git status --short`. Stage files by name, never `git add -A`. Nothing from `.env*`, `.claude/settings.local.json`, `.neon` or `target/`.
- **One logical change per commit.** Unrelated fixes go in their own commit, or their own issue (AGENTS.md rule 3).
- **Subject:** [Conventional Commits](https://www.conventionalcommits.org/): `<type>(<scope>): <summary> (#<issue>)`, no trailing period, ≤ 72 chars. The summary says what is now true, in GLOSSARY.md terms (capitalised terms stay capitalised): `feat(auth): sign up a new Company and its first HR admin (#22)`.
  - **Type:** `feat` (a user-visible capability), `fix` (a defect), `docs`, `test`, `refactor` (no behaviour change), `perf`, `build` (Cargo, Docker, deps), `ci`, `chore` (tooling, `.claude/`).
  - **Scope:** optional, one lower-case area: `auth`, `db`, `shell`, `settings`, `employees`, `leave`, `payroll`, `jobs`, `storage`.
  - **Breaking:** `!` after the type (`feat(db)!: ...`) plus a `BREAKING CHANGE:` footer, e.g. a migration that rewrites existing data.
  - Omit `(#<issue>)` only for work with no issue.
- **Body:** why the change exists, then the defect or gap it closes, so `git log` alone explains it. A short bullet list of the moving parts is fine when there are several.
- **Trailer:** end with the `Co-Authored-By` line the session gives.
- **Migrations:** a merged file in `migrations/` is never edited. Schema change = new numbered file + updated `server/tests/check.sql`, same commit.
- Never `--no-verify`, never `--no-gpg-sign`.

Write the message with a heredoc:

```bash
git commit -F - <<'EOF'
feat(auth): lock an email after repeated failed sign-ins (#23)

<why, and what was wrong before>

Co-Authored-By: ...
EOF
```

## Before push

1. `git fetch && git merge origin/main` (merge, don't rebase: history keeps "Merge remote-tracking branch 'origin/main' into <branch>" commits). Resolve conflicts, re-run checks.
2. Run the AGENTS.md **Checks** chain. It must print no errors. Then the end-to-end tests against a running server (`npm test --prefix end2end`, README §Run). Say which ran and what they printed; any you skipped are "not verified".
3. `git push -u origin <type>/<slug>`. Force-push only on your own unshared branch, and only `--force-with-lease`. Never to `main`.

## Pull request

- **Title:** the main commit's subject without the `(#n)`, still in Conventional Commits form: `feat(auth): sign up a new Company and its first HR admin`.
- **Body:** first line `Closes #<issue>.`, then the `/pr` template (Summary, Evidence, Merge Danger). Evidence names each command run and its result.
- **Evidence is before and after, and visual when it can be** (AGENTS.md, PR evidence). A UI change: screenshots from the release build at desktop (1280) and phone size, before (`main`) and after side by side in a table, plus a short GIF for a flow or motion change. Capture them with Playwright against the release server, publish them as the `ui-evidence` artifact with `gh pr-artifact publish` (command in AGENTS.md), and link the artifact under Evidence; it needs the PR number, so open the draft first, then edit the body. No visible change: the failing then passing test or command output. Don't mark a UI PR ready without its artifact. Add a **Not covered** line for anything CI can't reach: staging (Render, Neon, R2), real email, phone-size checks beyond axe.
- One PR per issue. No grab-bag PRs.
- Open it as a draft (`gh pr create --draft`) until CI is green, then `gh pr ready`. A PR touching only docs, designs or `.claude/` runs no CI. Review comments and red checks are handled with `/babysitting-a-pr`.
- **Merge:** merge commit (`gh pr merge --merge`), never squash or rebase; the PR's commits stay in `main`. Merging to `main` migrates staging, so a PR with a new migration says so under Merge Danger.
- Every change goes through a PR, docs included (see #19).

## After merge

`git switch main && git pull && git branch -d <type>/<slug>`. End the reply with the AGENTS.md status line.
