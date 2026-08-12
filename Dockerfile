# syntax=docker/dockerfile:1

# ─────────────────────────────────────────────────────────────────────────────
# jalan_sehat — combined web dashboard + Telegram bot (`jalan-sehat` binary).
#
# Multi-stage:
#   1. builder  — compile the release binary against the whole workspace.
#   2. runtime  — slim Debian with just libssl + the binary + static assets.
#
# The WASM/PWA bundle in crates/server/static/pkg is committed prebuilt, so this
# image does NOT need wasm-pack. Postgres queries are runtime-checked
# (sqlx::query, not the query! macros), so the build needs NO database.
#
# Coolify: point it at this Dockerfile. Set env DATABASE_URL, TELOXIDE_TOKEN,
# ALLOWED_USER_IDS (see .env.example). The app listens on 0.0.0.0:8099.
# ─────────────────────────────────────────────────────────────────────────────

# ---- 1. builder -------------------------------------------------------------
# Pin a Rust that supports edition 2024 + resolver "3" (>= 1.85).
FROM rust:1-slim-bookworm AS builder

# native-tls (sqlx + reqwest/teloxide) links against OpenSSL at build time.
RUN apt-get update \
    && apt-get install -y --no-install-recommends pkg-config libssl-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build

# Cache dependencies: copy only the manifests first, build a throwaway shell,
# then copy the real sources. Docker reuses the dependency layer whenever the
# manifests are unchanged, so editing app code doesn't recompile every crate.
COPY Cargo.toml Cargo.lock ./
COPY crates/core/Cargo.toml            crates/core/Cargo.toml
COPY crates/repo-memory/Cargo.toml     crates/repo-memory/Cargo.toml
COPY crates/repo-postgres/Cargo.toml   crates/repo-postgres/Cargo.toml
COPY crates/server/Cargo.toml          crates/server/Cargo.toml
COPY crates/wasm/Cargo.toml            crates/wasm/Cargo.toml
COPY crates/bot/Cargo.toml             crates/bot/Cargo.toml
COPY crates/app/Cargo.toml             crates/app/Cargo.toml
RUN for c in core repo-memory repo-postgres server wasm bot app; do \
        mkdir -p "crates/$c/src" && echo "" > "crates/$c/src/lib.rs"; \
    done \
    && echo "fn main(){}" > crates/app/src/main.rs \
    && cargo build --release -p jalan-sehat-app --bin jalan-sehat \
    ; rm -rf crates/*/src

# Now the real sources. Touch the entrypoints so cargo rebuilds them (the shell
# build above cached them with the same mtime otherwise).
COPY crates crates
RUN find crates -name '*.rs' -exec touch {} + \
    && cargo build --release -p jalan-sehat-app --bin jalan-sehat

# ---- 2. runtime -------------------------------------------------------------
FROM debian:bookworm-slim AS runtime

# libssl3 for native-tls at runtime; ca-certificates so outbound HTTPS (Telegram
# API, Postgres over TLS) can verify certs; curl for the container HEALTHCHECK.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libssl3 curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --no-create-home --uid 10001 app

WORKDIR /app

# The binary and the static assets. static_dir_path() falls back to "./static"
# relative to the working directory for a deployed binary, so the assets must
# sit at /app/static next to where we run.
COPY --from=builder /build/target/release/jalan-sehat /usr/local/bin/jalan-sehat
COPY --from=builder /build/crates/server/static ./static

# Listen on all interfaces inside the container, port 8099.
ENV BIND=0.0.0.0:8099 \
    RUST_LOG=info

EXPOSE 8099

# Liveness: hit the app's own /api/health (returns "ok"). Uses 127.0.0.1 since
# the check runs inside the container; the app binds 0.0.0.0:8099. start-period
# covers the Postgres connect + migrate on first boot.
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8099/api/health || exit 1

USER app
CMD ["jalan-sehat"]
