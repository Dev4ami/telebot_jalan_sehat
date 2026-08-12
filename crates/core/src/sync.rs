//! Snapshot format for offline sync between Postgres (home) and the field
//! device (HP / PWA).
//!
//! Flow:
//!   - before leaving:  home Postgres -> [`Snapshot`] -> HP (download / `▼`)
//!   - after returning: HP -> [`Snapshot`] with wins -> home Postgres (`▲`)
//!
//! A snapshot is a self-contained copy of one event: the event, its holders,
//! its tickets, and any wins recorded so far. Because the data is tiny
//! (~100+ rows), we ship the whole event rather than computing diffs.

use serde::{Deserialize, Serialize};

use crate::model::{Event, Holder, Ticket, Win};

/// Bump when the on-the-wire shape changes incompatibly, so an old HP snapshot
/// can be detected and rejected instead of silently mis-parsed.
pub const SNAPSHOT_VERSION: u32 = 1;

/// A complete, portable copy of one event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u32,
    pub event: Event,
    pub holders: Vec<Holder>,
    pub tickets: Vec<Ticket>,
    /// Wins known at snapshot time. On the download leg this is usually empty;
    /// on the upload leg it carries what was recorded in the field.
    pub wins: Vec<Win>,
}

impl Snapshot {
    /// Assemble a snapshot, stamping the current [`SNAPSHOT_VERSION`].
    pub fn new(event: Event, holders: Vec<Holder>, tickets: Vec<Ticket>, wins: Vec<Win>) -> Self {
        Self {
            version: SNAPSHOT_VERSION,
            event,
            holders,
            tickets,
            wins,
        }
    }
}
