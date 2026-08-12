//! HTTP handlers and router.
//!
//! REST-ish JSON API over the [`TicketRepo`] contract, plus the static
//! dashboard. Routes are grouped by concern; every handler is thin — parse,
//! call the repo, map the result. Business logic stays in `core`.

use axum::{
    Json, Router,
    extract::{Path, State},
    routing::{delete, get, post, put},
};
use jalan_sehat_core::{
    Event, EventId, Holder, HolderId, LookupResult, Recap, Snapshot, Ticket, TicketId, Win, WinId,
    WinInput, parse_batch,
};
use serde::{Deserialize, Serialize};

use crate::error::{ApiError, ApiResult};
use crate::state::{AppState, now_iso8601};

pub fn router(state: AppState) -> Router {
    Router::new()
        // events
        .route("/api/events", get(list_events).post(create_event))
        .route("/api/events/{event}", put(update_event).delete(delete_event))
        .route("/api/events/{event}/recap", get(recap))
        .route("/api/events/{event}/tickets", get(tickets).post(add_tickets))
        .route("/api/events/{event}/lookup", post(lookup))
        .route("/api/events/{event}/wins", get(wins).post(record_win))
        // sync
        .route("/api/events/{event}/export", get(export_event))
        .route("/api/import", post(import_results))
        // holders
        .route("/api/holders", get(list_holders).post(create_holder))
        .route("/api/holders/{holder}", put(update_holder).delete(delete_holder))
        // tickets
        .route("/api/tickets/{ticket}", delete(delete_ticket))
        // wins
        .route("/api/wins/{win}/claimed", put(set_claimed))
        .route("/api/wins/{win}", delete(delete_win))
        // health
        .route("/api/health", get(health))
        .with_state(state)
}

async fn health() -> &'static str {
    "ok"
}

// ----- events ---------------------------------------------------------------

#[derive(Deserialize)]
struct CreateEvent {
    name: String,
    date: String,
    #[serde(default)]
    active: bool,
}

async fn create_event(
    State(st): State<AppState>,
    Json(body): Json<CreateEvent>,
) -> ApiResult<Json<Event>> {
    if body.name.trim().is_empty() {
        return Err(ApiError::BadRequest("event name is empty".into()));
    }
    Ok(Json(
        st.repo
            .create_event(body.name.trim(), body.date.trim(), body.active)
            .await?,
    ))
}

async fn list_events(State(st): State<AppState>) -> ApiResult<Json<Vec<Event>>> {
    Ok(Json(st.repo.list_events().await?))
}

async fn update_event(
    State(st): State<AppState>,
    Path(event): Path<u64>,
    Json(body): Json<CreateEvent>,
) -> ApiResult<Json<Event>> {
    if body.name.trim().is_empty() {
        return Err(ApiError::BadRequest("event name is empty".into()));
    }
    Ok(Json(
        st.repo
            .update_event(EventId(event), body.name.trim(), body.date.trim(), body.active)
            .await?,
    ))
}

async fn delete_event(
    State(st): State<AppState>,
    Path(event): Path<u64>,
) -> ApiResult<Json<serde_json::Value>> {
    st.repo.delete_event(EventId(event)).await?;
    Ok(Json(serde_json::json!({ "deleted": event })))
}

async fn recap(
    State(st): State<AppState>,
    Path(event): Path<u64>,
) -> ApiResult<Json<Recap>> {
    Ok(Json(st.repo.recap(EventId(event)).await?))
}

// ----- holders --------------------------------------------------------------

#[derive(Deserialize)]
struct CreateHolder {
    name: String,
}

async fn create_holder(
    State(st): State<AppState>,
    Json(body): Json<CreateHolder>,
) -> ApiResult<Json<Holder>> {
    if body.name.trim().is_empty() {
        return Err(ApiError::BadRequest("holder name is empty".into()));
    }
    Ok(Json(st.repo.create_holder(body.name.trim()).await?))
}

async fn list_holders(State(st): State<AppState>) -> ApiResult<Json<Vec<Holder>>> {
    Ok(Json(st.repo.list_holders().await?))
}

async fn update_holder(
    State(st): State<AppState>,
    Path(holder): Path<u64>,
    Json(body): Json<CreateHolder>,
) -> ApiResult<Json<Holder>> {
    if body.name.trim().is_empty() {
        return Err(ApiError::BadRequest("holder name is empty".into()));
    }
    Ok(Json(
        st.repo.update_holder(HolderId(holder), body.name.trim()).await?,
    ))
}

async fn delete_holder(
    State(st): State<AppState>,
    Path(holder): Path<u64>,
) -> ApiResult<Json<serde_json::Value>> {
    st.repo.delete_holder(HolderId(holder)).await?;
    Ok(Json(serde_json::json!({ "deleted": holder })))
}

// ----- tickets --------------------------------------------------------------

async fn tickets(
    State(st): State<AppState>,
    Path(event): Path<u64>,
) -> ApiResult<Json<Vec<Ticket>>> {
    Ok(Json(st.repo.tickets_for_event(EventId(event)).await?))
}

#[derive(Deserialize)]
struct AddTickets {
    holder_id: u64,
    /// Free-form blob: numbers and/or ranges ("001-060, 0473 A-9").
    numbers: String,
}

#[derive(Serialize)]
struct AddTicketsResult {
    added: usize,
    tickets: Vec<Ticket>,
}

async fn add_tickets(
    State(st): State<AppState>,
    Path(event): Path<u64>,
    Json(body): Json<AddTickets>,
) -> ApiResult<Json<AddTicketsResult>> {
    let numbers =
        parse_batch(&body.numbers).map_err(|e| ApiError::BadRequest(e.to_string()))?;
    if numbers.is_empty() {
        return Err(ApiError::BadRequest("no numbers provided".into()));
    }
    let tickets = st
        .repo
        .add_tickets(EventId(event), HolderId(body.holder_id), &numbers)
        .await?;
    Ok(Json(AddTicketsResult {
        added: tickets.len(),
        tickets,
    }))
}

async fn delete_ticket(
    State(st): State<AppState>,
    Path(ticket): Path<u64>,
) -> ApiResult<Json<serde_json::Value>> {
    st.repo.delete_ticket(TicketId(ticket)).await?;
    Ok(Json(serde_json::json!({ "deleted": ticket })))
}

// ----- lookup (hot path) ----------------------------------------------------

#[derive(Deserialize)]
struct LookupBody {
    number: String,
}

async fn lookup(
    State(st): State<AppState>,
    Path(event): Path<u64>,
    Json(body): Json<LookupBody>,
) -> ApiResult<Json<LookupResult>> {
    Ok(Json(st.repo.lookup(EventId(event), &body.number).await?))
}

// ----- wins -----------------------------------------------------------------

async fn wins(
    State(st): State<AppState>,
    Path(event): Path<u64>,
) -> ApiResult<Json<Vec<Win>>> {
    Ok(Json(st.repo.wins_for_event(EventId(event)).await?))
}

#[derive(Deserialize)]
struct RecordWin {
    number: String,
    prize: String,
}

async fn record_win(
    State(st): State<AppState>,
    Path(event): Path<u64>,
    Json(body): Json<RecordWin>,
) -> ApiResult<Json<Win>> {
    if body.prize.trim().is_empty() {
        return Err(ApiError::BadRequest("prize is empty".into()));
    }
    let drawn_at = now_iso8601();
    let win = st
        .repo
        .record_win(
            EventId(event),
            WinInput {
                number: &body.number,
                prize: body.prize.trim(),
                drawn_at: &drawn_at,
            },
        )
        .await?;
    Ok(Json(win))
}

#[derive(Deserialize)]
struct SetClaimed {
    claimed: bool,
}

async fn set_claimed(
    State(st): State<AppState>,
    Path(win): Path<u64>,
    Json(body): Json<SetClaimed>,
) -> ApiResult<Json<Win>> {
    Ok(Json(st.repo.set_claimed(WinId(win), body.claimed).await?))
}

async fn delete_win(
    State(st): State<AppState>,
    Path(win): Path<u64>,
) -> ApiResult<Json<serde_json::Value>> {
    st.repo.delete_win(WinId(win)).await?;
    Ok(Json(serde_json::json!({ "deleted": win })))
}

// ----- sync -----------------------------------------------------------------

async fn export_event(
    State(st): State<AppState>,
    Path(event): Path<u64>,
) -> ApiResult<Json<Snapshot>> {
    Ok(Json(st.repo.export_event(EventId(event)).await?))
}

async fn import_results(
    State(st): State<AppState>,
    Json(snapshot): Json<Snapshot>,
) -> ApiResult<Json<serde_json::Value>> {
    st.repo.import_results(&snapshot).await?;
    Ok(Json(serde_json::json!({ "imported": snapshot.wins.len() })))
}
