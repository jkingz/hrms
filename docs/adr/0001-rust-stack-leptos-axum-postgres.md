---
status: accepted
---

# Rust full stack: Leptos 0.8 on axum, Postgres with sqlx

HRMS is built in Rust: Leptos 0.8 for the UI (server-rendered, hydrated in the browser, server functions for actions), served by axum through the `start-axum` template and `cargo-leptos`, on PostgreSQL accessed with `sqlx` rather than an ORM. We chose SSR-first so dense HR pages and short phone visits work before any WebAssembly loads, and hand-written, compile-checked SQL because the core features are SQL-shaped: the per-field history and access log, "changed since export", and the payroll comparison with the previous export.

## Consequences

- Pin the Leptos version. Its API has changed between 0.6, 0.7 and 0.8, and examples online often target older versions.
- Multi-tenancy is a `company_id` on every table, with Postgres row-level security as a backstop.
- Field history is an append-only table written in the same transaction as the change; reveals of hidden values are their own server function that logs before it returns.
- Money uses a decimal type, never floats.
- Keep heavy logic in server functions to hold down the WebAssembly bundle size.
