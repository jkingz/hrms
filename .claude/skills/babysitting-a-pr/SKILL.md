---
name: babysitting-a-pr
description: Watch an open PR in this repo through to ready - handle reviewer and bot comments, clear red checks, keep the branch current with main. Use on "babysit this PR", "watch the PR", "handle the review feedback", or when new PR comments or red checks appear.
---

# Babysitting a PR

**Core rule:** a comment or a red check is a lead, not evidence. Act only on items newer than your latest push. Verify each one against the source first, then change only what the verified finding needs.

Git actions follow `/git-workflow` and AGENTS.md rule 7: pushing fixes to the PR's branch was approved when the user asked you to babysit it. Merging and closing were not.

## Loop

Pull state → recency gate → verify what survives → fix the real ones, decline the wrong ones → push (the new head resets the gate) → check `origin/main` → stop at an exit state.

## Pull state

```bash
gh pr view <n> --json headRefOid,state,isDraft,mergeable,statusCheckRollup,reviews,comments
gh pr checks <n>
gh api repos/jkingz/hrms/pulls/<n>/comments \
  --jq '.[] | [.created_at, .user.login, .commit_id, .path, .line] | @tsv'
gh run view --job <id> --log-failed            # a red check
git fetch origin main && git log --oneline HEAD..origin/main
```

CI has two checks: `fmt, clippy, tests, release build` (the AGENTS.md chain, sqlx checks, wasm size, Playwright) and `dependency audit`. A PR that only touches `*.md`, `docs/`, `designs/` (except `tokens.css`, `shell.css`) or `.claude/` gets **no checks**. That is expected: don't wait for one.

## Recency gate

Before acting, compare each item with the current `headRefOid` and when it was pushed.

- An item on an older commit, or older than the last push: re-read the source. If it's already handled, do nothing. No reply, no resolve, no "fixed".
- A bot that didn't flag again on the new head hasn't withdrawn anything. Check the line yourself.
- A check run older than the head proves nothing. Wait for a run on the head, or re-run it.
- A passing check with a warning annotation is not a finding.

## Verify against the source

Read the exact `path:line`. Grep the real callers. Reproduce a red check with the command CI ran: the AGENTS.md Checks chain, `cargo sqlx prepare --workspace --check`, or `npm test --prefix end2end` against a running server. If you can't name the line or command that proves it, it isn't verified.

Measure against what this repo decides: GLOSSARY.md terms, TRD `§N`, ADRs, design-system. Never invent a threshold, rule or precedent to justify a change or a decline. Cite one, or drop the claim.

## Yours or the repo's

A red check is yours only if `origin/main` passes the same step (`gh run list --branch main -L 3`). Failures that were already on main, flaky on re-run, or in an unrelated suite get **reported to the user, not fixed here**.

## No scope creep (hard rule)

The fix is the size of the finding (AGENTS.md rule 3). No drive-by renames, reformatting, comment rewording or extractions. No new abstraction, dependency, flag or test surface for a case nobody hit. No migration edits: a schema fix is a new numbered file. Don't rewrite the PR body or open issues unless asked.

Things you notice outside scope: one line to the user, not in the code and not in the thread.

## Comments (hard rule)

**Every comment, reply and status note goes through `/leaving-pr-comment`**: when to post, the body format, the disclaimer, and the user's approval before posting. Don't write a comment ad hoc.

The usual outcome is zero comments: a verified fix is answered by the push. A finding not worth fixing gets a written decline through that skill, and then its thread is resolved.

## Keep current with main

Merge main only when: main has commits that touch your files, a check fails because the branch is stale, `mergeable` is `CONFLICTING`, or the user asks. `git merge origin/main`, resolve conflicts keeping both intents, re-run the checks, plain `git push`. Don't rebase or force-push: this repo keeps "Merge main into <branch>" commits. Never `--no-verify`. If a hook blocks you, fix the cause.

If main added a migration, renumber yours so it comes after main's. It hasn't merged yet, so it isn't append-only yet.

## Exit states

| State | Do |
| --- | --- |
| **Ready** | Everything newer than the head is handled, checks are green (or don't apply), branch is current. `gh pr ready <n>` if it's a draft. Report. Merge only if the user said to (`gh pr merge --merge`). |
| **Blocked** | You need a decision, access, or a reviewer to correct something. Ask, then stop. |
| **Obsolete** | Another PR already on main covers this work. Stop watching and ask before closing. Leave the branch alone, and don't rebase duplicate work onto main. Report to the user, not the thread. |

## Watching

Don't poll, loop or schedule checks yourself. If the desktop app's Auto-fix is watching the PR, it wakes you on new comments, red checks and conflicts. Otherwise run one pass when the user asks and report. Never claim a background watch you can't keep.

**Stop if you're about to:** comment on a finding you haven't re-read in the source, reply to an outdated comment, write "also" in a fix commit message, cite a threshold you can't point to, rebase a PR you suspect is obsolete, close without asking, or post a comment whose whole content is "done".
