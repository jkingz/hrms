#!/bin/sh
# Re-renders the visual baselines (tests/visual.spec.ts) in Playwright's Linux image, as CI renders them.
# Needs the release server on this machine at :3000 (README, Run) and Docker.
# The sign-in cookie is Secure, which Chromium only keeps on localhost, so a proxy inside the
# container puts the server at 127.0.0.1:3000.
set -e
cd "$(dirname "$0")"
docker run --rm -v "$PWD":/e2e -w /e2e mcr.microsoft.com/playwright:v1.65.1-noble sh -c '
  node -e "const n=require(\"net\");n.createServer(c=>{const s=n.connect(3000,\"host.docker.internal\");c.pipe(s).pipe(c);s.on(\"error\",()=>c.destroy());c.on(\"error\",()=>s.destroy())}).listen(3000,\"127.0.0.1\")" &
  sleep 1
  npx playwright test visual --project desktop --update-snapshots "$@"' sh "$@"
