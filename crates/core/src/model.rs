//! Domain entities.
//!
//! These are plain data. All behavior lives in the repo trait and the
//! lookup/sync modules — the model itself has no I/O and no storage opinions.

use serde::{Deserialize, Serialize};

use crate::id::{EventId, HolderId, TicketId, WinId};
use crate::number::normalize;

/// One jalan sehat occasion. The manager is multi-event: past events are kept
/// and archived rather than overwritten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub id: EventId,
    pub name: String,
    /// ISO-8601 date string (e.g. "2026-08-17"). Kept as a string so `core`
    /// has no time-crate dependency; the storage/UI layer parses if needed.
    pub date: String,
    /// Whether this is the currently active event for quick default selection.
    pub active: bool,
}

/// A person holding cards. For your case: you and one friend — two holders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    pub id: HolderId,
    pub name: String,
}

/// A single undian card belonging to a holder within one event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    pub id: TicketId,
    pub event_id: EventId,
    pub holder_id: HolderId,
    /// The number exactly as entered, for display.
    pub number_raw: String,
    /// Canonical form used for matching. Always equals `normalize(number_raw)`;
    /// stored explicitly so backends can index/compare on it directly.
    pub number_norm: String,
}

impl Ticket {
    /// Build a ticket, deriving `number_norm` from `number_raw`.
    pub fn new(
        id: TicketId,
        event_id: EventId,
        holder_id: HolderId,
        number_raw: impl Into<String>,
    ) -> Self {
        let number_raw = number_raw.into();
        let number_norm = normalize(&number_raw);
        Self {
            id,
            event_id,
            holder_id,
            number_raw,
            number_norm,
        }
    }
}

/// A recorded winning ticket: a ticket that was drawn as a winner, plus the
/// prize and whether it has been physically claimed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Win {
    pub id: WinId,
    pub event_id: EventId,
    pub ticket_id: TicketId,
    /// Free-text prize description ("Sepeda", "Kipas angin", ...).
    pub prize: String,
    /// Whether the prize has been collected.
    pub claimed: bool,
    /// When the number was drawn — ISO-8601 string, filled by the caller.
    pub drawn_at: String,
}
