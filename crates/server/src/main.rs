//! Home-server web dashboard binary (standalone).
//!
//! Selects a backend from the environment and serves the dashboard. For the
//! combined web+bot process, see the `jalan-sehat` binary in `crates/app`.
//!
//! Env (may live in a `.env` file at the workspace root, loaded at startup —
//! real environment variables take precedence; see `.env.example`):
//!   * `DATABASE_URL` set   -> Postgres; unset -> in-memory (dev)
//!   * `BIND` — socket address to listen on (default `127.0.0.1:8099`)
//!   * `RUST_LOG` — tracing filter (default `info`)

use tracing_subscriber::{EnvFilter, fmt};

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();
    fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let repo = jalan_sehat_server::state::select_backend().await;
    let bind = std::env::var("BIND").unwrap_or_else(|_| "127.0.0.1:8099".to_string());
    jalan_sehat_server::serve(repo, &bind)
        .await
        .expect("server error");
}
