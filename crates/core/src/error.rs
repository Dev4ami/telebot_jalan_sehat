//! Error type shared across repo operations.

use thiserror::Error;

use crate::id::{EventId, HolderId, WinId};

/// Errors a [`TicketRepo`](crate::repo::TicketRepo) implementation may return.
///
/// Storage-specific failures (a dropped Postgres connection, a disk error)
/// are wrapped in [`RepoError::Backend`] so `core` stays free of any backend
/// dependency while still surfacing the message.
#[derive(Debug, Error)]
pub enum RepoError {
    /// No event with this id exists.
    #[error("event {0} not found")]
    EventNotFound(EventId),

    /// No win with this id exists.
    #[error("win {0} not found")]
    WinNotFound(WinId),

    /// No holder with this id exists.
    #[error("holder {0} not found")]
    HolderNotFound(HolderId),

    /// No ticket with this id exists.
    #[error("ticket {0} not found")]
    TicketByIdNotFound(crate::id::TicketId),

    /// A holder can't be deleted while they still own tickets (FK RESTRICT).
    #[error("holder {0} still has tickets — delete or reassign them first")]
    HolderInUse(HolderId),

    /// A ticket number was announced as a winner but isn't among our cards,
    /// so there is nothing to record a win against.
    #[error("ticket number {number:?} not found in event {event}")]
    TicketNotFound { event: EventId, number: String },

    /// Attempted to insert a ticket number that already exists in the event.
    #[error("duplicate ticket number {number:?} in event {event}")]
    DuplicateTicket { event: EventId, number: String },

    /// The ticket already has a win recorded — each card can win at most once.
    #[error("ticket number {number:?} already has a win in event {event}")]
    DuplicateWin { event: EventId, number: String },

    /// Backend-specific failure (DB, disk, serialization, ...).
    #[error("backend error: {0}")]
    Backend(String),
}

/// Convenience result alias for repo operations.
pub type RepoResult<T> = Result<T, RepoError>;
