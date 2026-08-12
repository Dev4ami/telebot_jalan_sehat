//! Telegram bot binary (standalone).
//!
//! Selects a backend from `DATABASE_URL` and runs only the bot. For the
//! combined web+bot process, see the `jalan-sehat` binary in `crates/app`.
//!
//! Env (may live in a `.env` file at the workspace root, loaded at startup —
//! real environment variables take precedence; see `.env.example`):
//!   * `TELOXIDE_TOKEN`   — bot token from @BotFather (required)
//!   * `DATABASE_URL`     — Postgres URL; unset -> in-memory (dev)
//!   * `ALLOWED_USER_IDS` — comma/space-separated Telegram user ids (fail-closed)
//!   * `RUST_LOG`         — tracing filter (default `info`)

use std::sync::Arc;

use jalan_sehat_core::TicketRepo;
use jalan_sehat_repo_memory::MemoryRepo;
use jalan_sehat_repo_postgres::PostgresRepo;

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let repo: Arc<dyn TicketRepo> = match std::env::var("DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => {
            tracing::info!("using Postgres backend");
            let pg = PostgresRepo::connect(&url).await.expect("connect Postgres");
            pg.migrate().await.expect("migrate");
            Arc::new(pg)
        }
        _ => {
            tracing::warn!("DATABASE_URL not set — using in-memory backend (not persisted)");
            Arc::new(MemoryRepo::new())
        }
    };

    jalan_sehat_bot::run(repo).await;
}
