//! Home-server web dashboard as a library.
//!
//! The web layer (axum router + static files) is exposed as [`serve`] so it can
//! run standalone (the `jalan-sehat-server` bin) or alongside the Telegram bot
//! inside the combined `jalan-sehat` binary. Backend selection lives in the
//! caller: whoever builds the [`Arc<dyn TicketRepo>`] hands it in here.

pub mod error;
pub mod handlers;
pub mod state;

use std::sync::Arc;

use jalan_sehat_core::TicketRepo;
use tower_http::{cors::CorsLayer, services::ServeDir, trace::TraceLayer};

pub use state::{AppState, now_iso8601};

/// Build the axum app (router + static fallback + middleware) for a repo.
pub fn app(repo: Arc<dyn TicketRepo>) -> axum::Router {
    let state = AppState::new(repo);
    let static_dir = static_dir_path();
    tracing::info!("serving static files from {static_dir}");
    handlers::router(state)
        .fallback_service(ServeDir::new(static_dir))
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive())
}

/// Bind `addr` and serve until the process ends. Errors bubble up so the caller
/// decides how to fail (standalone bin panics; combined runner logs).
pub async fn serve(repo: Arc<dyn TicketRepo>, addr: &str) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("listening on http://{addr}");
    axum::serve(listener, app(repo)).await
}

/// Locate the static directory. Prefer `CARGO_MANIFEST_DIR/static` (works with
/// `cargo run`); fall back to `./static` for a deployed binary.
fn static_dir_path() -> String {
    let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/static");
    if std::path::Path::new(manifest).is_dir() {
        manifest.to_string()
    } else {
        "static".to_string()
    }
}
