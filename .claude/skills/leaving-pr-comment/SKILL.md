---
name: leaving-pr-comment
description: Use before posting anything to a GitHub PR or issue thread in this repo - replying to a review bot, answering reviewer feedback, declining a finding, or reporting thread status. Sets the body format and AI disclaimer, and stops filler comments.
---

# Leaving a PR comment

**Core rule:** a comment must add something the thread doesn't already have. If it would only say "done", "ack", "good point", or repeat what the push already shows, don't post. Saying nothing is a correct ending, and the usual one.

A comment speaks for the user in public. **Show the user the exact text and post only after they approve it in chat.** One approval covers that one comment.

## Post only when one of these is true

1. You are **declining** a finding, and the author needs to see the reason.
2. You need something only a human can give: a decision, access, or a correction to the reviewer's premise.
3. The user asked for a status report on the thread.
4. The work spans more than one push, and the thread would otherwise misread what landed.

Anything else: no comment.

## Body, in this order

```markdown
> [!NOTE]
> Written by Claude Code for the PR author. Verify independently.

**<verdict>**: fixed | declined | question | superseded

<evidence: path:line, check name, or commit SHA you actually read>

<what changed, or why not>   (omit for `question`)
```

- Six lines of body or fewer. No headings, no emoji.
- The disclaimer is **mandatory and always first**, even on one-liners. It names no one, so it notifies no one.
- One comment per finding. Never paste the bot's text back at it.
- Use this repo's words: GLOSSARY.md terms; cite TRD `§N`, ADR numbers, `docs/` paths.
- A shipped comment with `<` `>` placeholders still in it is a bug.

Reply inside the review thread, not at the top level:

```bash
gh api repos/jkingz/hrms/pulls/<n>/comments/<comment-id>/replies \
  --method POST -F body=@- <<'EOF'
<the body, exactly as above>
EOF
```

`-F body=@-` reads the body from stdin, so nothing gets shell-expanded and backticks survive. Post at the top level (`gh pr comment <n> --body-file <file>`) only for triggers 3 and 4.

## Declining

State the reason as a claim anyone can check, then stop: "Not acting: nothing calls this (`grep -rn <name> app/ server/` → 0 hits)." Offer to file it elsewhere only if the user said to. No debate, no apology, no "happy to revisit".

After posting a decline, resolve that thread:

```bash
gh api graphql -f query='mutation($id:ID!){resolveReviewThread(input:{threadId:$id}){thread{isResolved}}}' -f id=<thread-node-id>
```

Get the thread id from `gh api graphql` on `pullRequest.reviewThreads { nodes { id isResolved comments(first:1){nodes{databaseId}} } }`.

## Never

- Agreement language ("Great catch", "You're absolutely right"). The fix is the reply.
- A comment without the disclaimer.
- "PTAL", "bumping", "still looking", CI retry noise, or narrating a re-run.
- An `@`-mention, unless the user said to.
- Resolving a thread you didn't answer, just to make it quiet.
