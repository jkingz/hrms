#!/bin/sh
# Runs tests/visual.spec.ts in Playwright's Linux image, where CI runs it too; pass
# --update-snapshots to re-render the baselines. Needs Docker and the release server at :3000.
# The sign-in cookie is Secure, which Chromium only keeps on localhost, so a proxy inside the
# container puts the server at 127.0.0.1:3000.
set -e
cd "$(dirname "$0")"
docker run --rm -e VISUAL=1 -v "$PWD":/e2e -w /e2e mcr.microsoft.com/playwright:v1.65.1-noble sh -c '
  node -e "const n=require(\"net\");n.createServer(c=>{const s=n.connect(3000,\"host.docker.internal\");c.pipe(s).pipe(c);s.on(\"error\",()=>c.destroy());c.on(\"error\",()=>s.destroy())}).listen(3000,\"127.0.0.1\")" &
  sleep 1
  npx playwright test visual --project desktop "$@"' sh "$@"
