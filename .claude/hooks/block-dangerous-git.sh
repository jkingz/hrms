#!/bin/bash
# Claude Code PreToolUse hook: refuse git commands AGENTS.md rules 6-7 forbid.
# Plain `git push` stays allowed: rule 7 lets the agent push once the user says so.
COMMAND=$(jq -r '.tool_input.command // empty')

PATTERNS=(
  '--no-verify'                          # skips the pre-commit hook
  '--no-gpg-sign'
  'git push[^;&|]*--force($|[^-])'            # --force-with-lease is allowed
  'git push[^;&|]* -f( |$)'
  'git push[^;&|]* (origin )?(HEAD:)?main( |$)'
  'git reset --hard'
  'git clean -[a-z]*f'
  'git branch -D'
  'git (checkout|restore) (-- )?\.( |$)'
  'git add (-A|--all|\.)( |$)'            # stage files by name
)

for p in "${PATTERNS[@]}"; do
  if grep -qE -- "$p" <<<"$COMMAND"; then
    echo "BLOCKED by .claude/hooks/block-dangerous-git.sh: matches '$p'. Ask the user to run it themselves." >&2
    exit 2
  fi
done
exit 0
