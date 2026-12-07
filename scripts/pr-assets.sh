#!/usr/bin/env bash
# Publishes PR evidence (screenshots, GIF clips) to the `pr-assets` branch and prints the
# Markdown for the PR body. The branch holds only evidence, so main never carries the images.
# Usage: scripts/pr-assets.sh <pr-number> <file>...
set -euo pipefail
[ $# -ge 2 ] || { echo "usage: $0 <pr-number> <file>..." >&2; exit 2; }
pr=$1; shift
case $pr in *[!0-9]*) echo "pr-number must be a number" >&2; exit 2 ;; esac
for f in "$@"; do [ -f "$f" ] || { echo "no such file: $f" >&2; exit 2; }; done

repo=$(gh repo view --json nameWithOwner -q .nameWithOwner)
dir=$(mktemp -d)
trap 'git worktree remove --force "$dir" >/dev/null 2>&1 || true' EXIT
if git fetch -q origin pr-assets 2>/dev/null; then
  git worktree add -q --detach "$dir" FETCH_HEAD
else
  git worktree add -q --detach "$dir"
  git -C "$dir" switch -q --orphan pr-assets-new
fi
mkdir -p "$dir/$pr"
cp "$@" "$dir/$pr/"
git -C "$dir" add "$pr"
git -C "$dir" diff --cached --quiet || git -C "$dir" commit -qm "chore: evidence for #$pr"
git -C "$dir" push -q origin HEAD:refs/heads/pr-assets
# link the commit, not the branch: raw.githubusercontent caches a branch for ~5 min, so a fresh push 404s or shows the old file
sha=$(git -C "$dir" rev-parse HEAD)
for f in "$@"; do
  n=$(basename "$f")
  echo "![${n%.*}](https://raw.githubusercontent.com/$repo/$sha/$pr/$n)"
done
