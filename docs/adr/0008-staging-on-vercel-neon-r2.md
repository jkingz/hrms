---
status: accepted
---

# Staging runs on Vercel, Neon and Cloudflare R2, on free tiers

Supersedes [ADR 0005](0005-staging-on-render-neon-r2.md). Render suspended the staging service in December 2026, so the container moves to Vercel's Container Runtime (beta, available on the free Hobby plan). Neon and R2 stay as they were, and the app needs no code change: Vercel builds the repository's `Dockerfile` and routes traffic to port 8080 through a `PORT` setting. We tried the others first: an Oracle Cloud Always Free VM (couldn't be created), Google Cloud Run (billing setup kept failing) and Fly.io (free only with a card on file).

**Region: Singapore.** Vercel's `sin1` (`vercel.json`) beside Neon's AWS Singapore (`ap-southeast-1`), as before.

## Consequences

- Vercel deploys `main` itself through its Git integration; other branches and pull requests are cancelled before they build (`ignoreCommand` in `vercel.json` skips any branch but `main`; it checks the branch, since a check on `VERCEL_ENV` skipped `main` too). CI still migrates as the owner on `main` (`image.yml`). The two run side by side, so a migration usually lands minutes before Vercel's build finishes, but nothing enforces that order.
- Vercel builds the image itself, without the Dockerfile's cache mounts: about 26 to 33 minutes a build. Pushing the image CI already builds to Vercel's Container Registry would cut that and order the deploy after the migration.
- Instances scale down after 5 minutes idle and the first request after waits for a cold start. The hourly job round (`server/src/jobs.rs`) runs when an instance starts and then hourly while it stays up, so jobs run late on a quiet staging site.
- Requests are capped at 4.5 MB, below the 10 MB Document limit (`app/src/documents.rs`): staging rejects Documents between 4.5 and 10 MB.
- The running app holds only `APP_DATABASE_URL` (`hrms_app`) and the `AWS_*` settings, set in the Vercel project for Production.
- The Hobby plan is for non-commercial use. Not for production: going live means Vercel Pro or another host, chosen with TRD §17.
