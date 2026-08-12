//! The storage seam.
//!
//! Every backend — Postgres (home server), in-memory (tests), and later a
//! WASM/IndexedDB adapter for the offline PWA — implements [`TicketRepo`].
//! All higher layers (bot, web server, PWA) talk only to this trait, so the
//! undian logic is identical everywhere and the backend is swappable.
//!
//! `core` defines the contract only; it performs no I/O itself.
//!
//! The trait is `async` (backends are DB/network-bound) and uses `&self`
//! throughout, so a single instance can be shared as `Arc<dyn TicketRepo>`
//! across concurrent async handlers (axum, teloxide) without an outer lock —
//! each backend manages its own interior mutability (a pool, a mutex).

use async_trait::async_trait;

use crate::error::RepoResult;
use crate::id::{EventId, HolderId, TicketId, WinId};
use crate::lookup::LookupResult;
use crate::model::{Event, Holder, Ticket, Win};
use crate::recap::Recap;
use crate::sync::Snapshot;

/// Data needed to record a win, kept in a struct so the signature stays stable
/// as fields are added (e.g. a draw round number later).
#[derive(Debug, Clone)]
pub struct WinInput<'a> {
    /// The number as announced by the committee (will be normalized to match).
    pub number: &'a str,
    /// Prize description.
    pub prize: &'a str,
    /// ISO-8601 timestamp supplied by the caller (`core` has no clock).
    pub drawn_at: &'a str,
}

/// Storage-agnostic operations for managing undian tickets and wins.
///
/// All methods take `&self`; backends provide their own interior mutability.
#[async_trait]
pub trait TicketRepo: Send + Sync {
    // ----- events & holders -------------------------------------------------

    /// Create an event and return it with its assigned id.
    async fn create_event(&self, name: &str, date: &str, active: bool) -> RepoResult<Event>;

    /// List all events, newest-relevant first is up to the backend.
    async fn list_events(&self) -> RepoResult<Vec<Event>>;

    /// Update an event's fields, returning the updated row.
    async fn update_event(
        &self,
        event: EventId,
        name: &str,
        date: &str,
        active: bool,
    ) -> RepoResult<Event>;

    /// Delete an event. Its tickets and wins cascade away with it.
    async fn delete_event(&self, event: EventId) -> RepoResult<()>;

    /// Create a holder within scope of the whole manager (holders are reused
    /// across events) and return it with its id.
    async fn create_holder(&self, name: &str) -> RepoResult<Holder>;

    /// List all holders.
    async fn list_holders(&self) -> RepoResult<Vec<Holder>>;

    /// Rename a holder, returning the updated row.
    async fn update_holder(&self, holder: HolderId, name: &str) -> RepoResult<Holder>;

    /// Delete a holder. Fails with [`RepoError::HolderInUse`] if they still own
    /// tickets (delete those first).
    ///
    /// [`RepoError::HolderInUse`]: crate::error::RepoError::HolderInUse
    async fn delete_holder(&self, holder: HolderId) -> RepoResult<()>;

    // ----- tickets ----------------------------------------------------------

    /// Bulk-add ticket numbers for one holder in one event.
    ///
    /// Numbers are stored with both raw and normalized forms. Returns the
    /// created tickets. Implementations should reject duplicates within the
    /// event via [`RepoError::DuplicateTicket`](crate::error::RepoError).
    async fn add_tickets(
        &self,
        event: EventId,
        holder: HolderId,
        numbers: &[String],
    ) -> RepoResult<Vec<Ticket>>;

    /// All tickets in an event.
    async fn tickets_for_event(&self, event: EventId) -> RepoResult<Vec<Ticket>>;

    /// Delete a single ticket by id. Any win on it cascades away.
    async fn delete_ticket(&self, ticket: TicketId) -> RepoResult<()>;

    // ----- the hot path -----------------------------------------------------

    /// Look a called number up against the event's tickets. This is the
    /// operation that must be fast and never fail in the field.
    async fn lookup(&self, event: EventId, number: &str) -> RepoResult<LookupResult>;

    // ----- wins -------------------------------------------------------------

    /// Record that a called number won a prize. Errors if the number is not
    /// one of our tickets.
    async fn record_win(&self, event: EventId, win: WinInput<'_>) -> RepoResult<Win>;

    /// Mark a win claimed / unclaimed.
    async fn set_claimed(&self, win: WinId, claimed: bool) -> RepoResult<Win>;

    /// Delete a win (e.g. recorded by mistake). The ticket itself stays.
    async fn delete_win(&self, win: WinId) -> RepoResult<()>;

    /// All wins in an event.
    async fn wins_for_event(&self, event: EventId) -> RepoResult<Vec<Win>>;

    // ----- reporting --------------------------------------------------------

    /// Compute the event summary.
    async fn recap(&self, event: EventId) -> RepoResult<Recap>;

    // ----- sync -------------------------------------------------------------

    /// Export one event as a portable snapshot (download leg, `▼`).
    async fn export_event(&self, event: EventId) -> RepoResult<Snapshot>;

    /// Import a snapshot's results, merging wins back in (upload leg, `▲`).
    ///
    /// Merge semantics (dedup, conflict handling) are defined by the
    /// implementation; for the single-field-device case conflicts are rare.
    async fn import_results(&self, snapshot: &Snapshot) -> RepoResult<()>;
}
