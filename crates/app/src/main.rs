//! Combined home-server binary: web dashboard + Telegram bot in one process.
//!
//! One backend is selected from `DATABASE_URL` and shared by both layers, so the
//! dashboard and the bot always see the same data. The bot is **optional**: it
//! starts only when `TELOXIDE_TOKEN` is set, so you can run web-only without a
//! token. Ctrl-C stops the whole process.
//!
//! Env (may live in a `.env` file at the workspace root, loaded at startup —
//! real environment variables take precedence; see `.env.example`):
//!   * `DATABASE_URL`     — Postgres URL; unset -> in-memory (dev)
//!   * `BIND`             — web listen address (default `127.0.0.1:8099`)
//!   * `TELOXIDE_TOKEN`   — bot token from @BotFather; unset -> bot disabled
//!   * `ALLOWED_USER_IDS` — Telegram user ids allowed to use the bot (fail-closed)
//!   * `RUST_LOG`         — tracing filter (default `info`)

use tracing_subscriber::{EnvFilter, fmt};

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();
    fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    // One backend, shared by web + bot.
    let repo = jalan_sehat_server::state::select_backend().await;
    let bind = std::env::var("BIND").unwrap_or_else(|_| "127.0.0.1:8099".to_string());

    let web = jalan_sehat_server::serve(repo.clone(), &bind);

    if jalan_sehat_bot::token_present() {
        tracing::info!("TELOXIDE_TOKEN set — starting web + bot");
        let bot = jalan_sehat_bot::run(repo);
        // Run both concurrently. Whichever ends first (web error, or bot stopping
        // on Ctrl-C) brings the process down — this is one service, one lifecycle.
        tokio::select! {
            r = web => { if let Err(e) = r { tracing::error!("web server error: {e}"); } }
            _ = bot => { tracing::info!("bot stopped"); }
        }
    } else {
        tracing::warn!("TELOXIDE_TOKEN not set — running web only (no bot)");
        if let Err(e) = web.await {
            tracing::error!("web server error: {e}");
        }
    }
}
