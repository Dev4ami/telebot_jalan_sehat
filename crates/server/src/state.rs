//! Shared application state.

use std::sync::Arc;

use jalan_sehat_core::TicketRepo;
use jalan_sehat_repo_memory::MemoryRepo;
use jalan_sehat_repo_postgres::PostgresRepo;

/// Choose the repo backend from `DATABASE_URL`: set & non-empty -> Postgres
/// (connect + migrate); otherwise in-memory (dev, not persisted). Shared by the
/// standalone server bin and the combined `jalan-sehat` runner so both select
/// identically. Panics on a bad Postgres URL — fail fast at startup.
pub async fn select_backend() -> Arc<dyn TicketRepo> {
    match std::env::var("DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => {
            tracing::info!("using Postgres backend");
            let pg = PostgresRepo::connect(&url)
                .await
                .expect("connect to Postgres (check DATABASE_URL)");
            pg.migrate().await.expect("run migrations");
            Arc::new(pg)
        }
        _ => {
            tracing::warn!("DATABASE_URL not set — using in-memory backend (data is not persisted)");
            Arc::new(MemoryRepo::new())
        }
    }
}

/// State handed to every handler. The repo is a trait object so the same
/// server binary runs on either backend (in-memory for dev, Postgres for the
/// home server) chosen at startup.
#[derive(Clone)]
pub struct AppState {
    pub repo: Arc<dyn TicketRepo>,
}

impl AppState {
    pub fn new(repo: Arc<dyn TicketRepo>) -> Self {
        Self { repo }
    }
}

/// Current UTC time as an ISO-8601 string. `core` is clock-free, so the server
/// stamps timestamps here when recording wins.
pub fn now_iso8601() -> String {
    use time::OffsetDateTime;
    use time::format_description::well_known::Rfc3339;
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
}
