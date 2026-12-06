#!/usr/bin/env sh
# A pull request that changes how the app is set up, built or deployed updates README.md too
# (AGENTS.md, README). CI runs it on pull requests: scripts/check-readme-touched.sh origin/main
set -eu
base=${1:-origin/main}
changed=$(git diff --name-only "$base"...HEAD)
watched=$(printf '%s\n' "$changed" | grep -E '^(Dockerfile|\.dockerignore|compose\.yaml|rust-toolchain\.toml|\.githooks/|\.github/workflows/)' || true)
[ -z "$watched" ] && exit 0
printf '%s\n' "$changed" | grep -qx 'README.md' && exit 0
echo "These change setup, build or deploy, so README.md needs updating in the same pull request:"
printf '%s\n' "$watched"
exit 1
