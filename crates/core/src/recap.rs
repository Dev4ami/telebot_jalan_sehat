//! Post-event summary types.

use serde::{Deserialize, Serialize};

use crate::id::HolderId;
use crate::model::Win;

/// Per-holder tally within an event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HolderTally {
    pub holder_id: HolderId,
    pub holder_name: String,
    /// How many tickets this holder has in the event.
    pub ticket_count: usize,
    /// How many of them won.
    pub win_count: usize,
}

/// Summary of one event: totals plus the full list of wins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recap {
    pub total_tickets: usize,
    pub total_wins: usize,
    /// Wins not yet physically claimed.
    pub unclaimed_wins: usize,
    pub per_holder: Vec<HolderTally>,
    pub wins: Vec<Win>,
}
