---
status: superseded by [ADR 0008](0008-staging-on-vercel-neon-r2.md)
---

# Staging runs on Render, Neon and Cloudflare R2, on free tiers

Staging runs the container on a free Render web service, Postgres on Neon Free and Documents in Cloudflare R2. All three cost nothing at this stage and match TRD §1 (one container, managed Postgres, S3-compatible storage) without code changes beyond TLS for Postgres. We chose them over Fly.io (no free tier; its cheapest always-on machine is about $2 a month) and Railway (a free plan of $1 of usage a month, which also sleeps).

**Region: Singapore.** Render's Singapore region and Neon's AWS Singapore region (`ap-southeast-1`), so every query stays in one city. Personal data in staging lives in Singapore; R2 picks its own location, and a location hint of Asia-Pacific keeps it close. Production can choose again for GDPR (TRD §17) if clients need EU residency.

## Consequences

- CI is the only holder of the owner role: on `main` it pushes the image to `ghcr.io/jkingz/hrms`, runs `server migrate` with that image, then calls Render's deploy hook for that commit's image. The running app holds only `APP_DATABASE_URL` (`hrms_app`) and the `AWS_*` settings.
- Postgres connections use TLS (`tls-rustls-aws-lc-rs` in sqlx) and Neon's direct connection string with `sslmode=verify-full`, not the pooler, so per-request transactions and the job runner's lock behave as in tests.
- The free app sleeps after 15 minutes idle and takes about a minute to wake; scheduled jobs don't run while it sleeps. Render's health check and any uptime check target `/`, never `/healthz`, which would keep Neon awake and spend its 100 CU-hours a month. So Render doesn't notice a database outage, which is fine for staging.
- Neon Free keeps 6 hours of history for point-in-time restore. That's enough for staging data, not for TRD §13's production recovery targets.
- Not for production. Going live means paid plans (Render from $7 a month, which never sleeps; a Neon plan whose restore window meets TRD §13), not new providers.
