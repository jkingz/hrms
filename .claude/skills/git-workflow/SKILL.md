---
name: git-workflow
description: Branch, commit, push and PR conventions for this repo. Use when the user asks to commit, push, open or update a PR, merge, or asks how git is done here.
---

# Git workflow

AGENTS.md rule 7 comes first: commit, push, PR or merge only when the user asks in this conversation. One go-ahead covers the action named, not the next one.

Two hooks enforce part of this. `.githooks/pre-commit` refuses staged secrets and unformatted Rust (needs `git config core.hooksPath .githooks`, README §Setup). `.claude/hooks/block-dangerous-git.sh` stops the agent from running `--no-verify`, force-push, push to `main`, `reset --hard`, `clean -f`, `branch -D`, `checkout .`/`restore .` and `git add -A`/`.`. A block means: ask the user to run it, don't work around it.

## Branch

- One branch per issue, cut from an up-to-date `main`: `git switch main && git pull && git switch -c <slug>`.
- `<slug>` is the issue in a few kebab-case words, no prefix: `sign-in`, `app-shell`, `login-throttling`.

## Commit

- **Before `git add`:** run `git status --short`. Stage files by name, never `git add -A`. Nothing from `.env*`, `.claude/settings.local.json`, `.neon` or `target/`.
- **One logical change per commit.** Unrelated fixes go in their own commit, or their own issue (AGENTS.md rule 3).
- **Subject:** plain English, sentence case, no `feat:`-style prefix, no trailing period, ≤ 72 chars. Say what is now true in GLOSSARY.md terms. End with the issue it serves: `Sign up: a new Company and its first HR admin (#22)`.
- **Body:** why the change exists, then the defect or gap it closes, so `git log` alone explains it. A short bullet list of the moving parts is fine when there are several.
- **Trailer:** end with the `Co-Authored-By` line the session gives.
- **Migrations:** a merged file in `migrations/` is never edited. Schema change = new numbered file + updated `server/tests/check.sql`, same commit.
- Never `--no-verify`, never `--no-gpg-sign`.

Write the message with a heredoc:

```bash
git commit -F - <<'EOF'
Login throttling: lock an email after repeated failed sign-ins (#23)

<why, and what was wrong before>

Co-Authored-By: ...
EOF
```

## Before push

1. `git fetch && git merge origin/main` (merge, don't rebase: history keeps "Merge main into <branch>" commits). Resolve conflicts, re-run checks.
2. Run the AGENTS.md **Checks** chain. It must print no errors. Then the end-to-end tests against a running server (`npm test --prefix end2end`, README §Run). Say which ran and what they printed; any you skipped are "not verified".
3. `git push -u origin <slug>`. Force-push only on your own unshared branch, and only `--force-with-lease`. Never to `main`.

## Pull request

- **Title:** the main commit's subject without the `(#n)`: `Sign up: a new Company and its first HR admin`.
- **Body:** first line `Closes #<issue>.`, then the `/pr` template (Summary, Evidence, Merge Danger). Evidence names each command run and its result. Add a **Not covered** line for anything CI can't reach: staging (Render, Neon, R2), real email, phone-size checks beyond axe.
- One PR per issue. No grab-bag PRs.
- Open it as a draft (`gh pr create --draft`) until CI is green, then `gh pr ready`. A PR touching only docs, designs or `.claude/` runs no CI. Review comments and red checks are handled with `/babysitting-a-pr`.
- **Merge:** merge commit (`gh pr merge --merge`), never squash or rebase; the PR's commits stay in `main`. Merging to `main` migrates staging, so a PR with a new migration says so under Merge Danger.
- Every change goes through a PR, docs included (see #19).

## After merge

`git switch main && git pull && git branch -d <slug>`. End the reply with the AGENTS.md status line.
