# syntax=docker/dockerfile:1
# One image for the whole app (TRD §15): the axum server plus the compiled site (wasm, js, css, fonts).

FROM rust:1.100-trixie AS builder
# rust-toolchain.toml adds clippy, rustfmt and the wasm32 target on first cargo call.
ENV LEPTOS_TAILWIND_VERSION=v4.3.5
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    cargo install --locked cargo-leptos@0.3.12
WORKDIR /src
COPY . .
# the commit shown in the signed-in footer (design-system §13); CI passes it, local builds say "dev"
ARG GIT_SHA
# cache mounts keep crates and incremental output between builds; the result is copied out of the cache
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo leptos build --release \
    && mkdir /out \
    && cp target/release/server /out/server \
    && cp -R target/site /out/site

FROM debian:trixie-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home hrms \
    && mkdir -p /app/files && chown hrms /app/files
WORKDIR /app
COPY --from=builder /out/server /app/server
COPY --from=builder /out/site /app/site
ENV LEPTOS_SITE_ROOT=site \
    LEPTOS_SITE_ADDR=0.0.0.0:8080 \
    LEPTOS_ENV=PROD \
    RUST_LOG=info
USER hrms
EXPOSE 8080
CMD ["/app/server"]
