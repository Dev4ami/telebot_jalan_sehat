//! The lookup result — the answer to the field's critical question:
//! "the committee just called a number; is it ours, and who holds it?"

use serde::{Deserialize, Serialize};

use crate::model::{Ticket, Win};
use crate::number::normalize;
use crate::sync::Snapshot;

/// Outcome of looking a called number up against our cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LookupResult {
    /// The number matches one of our tickets.
    Ours {
        /// The matched ticket.
        ticket: Ticket,
        /// Display name of the holder ("orang 1" / "orang 2").
        holder_name: String,
        /// If this ticket was already recorded as a winner, the win — so the
        /// UI can say "sudah menang (hadiah X)" instead of prompting again.
        already_won: Option<Win>,
    },
    /// The number is not among our cards.
    NotOurs,
}

impl LookupResult {
    /// Quick boolean: is the called number one of ours?
    pub fn is_ours(&self) -> bool {
        matches!(self, LookupResult::Ours { .. })
    }
}

/// Pure lookup against an offline [`Snapshot`] — the exact logic the field PWA
/// runs (compiled to WASM), and the exact logic a repo backend implements.
///
/// Having it here, in `core`, is what guarantees online (server/Postgres) and
/// offline (HP/WASM) give the *same* answer: there is only one implementation.
///
/// The snapshot already carries `number_norm` for every ticket (computed by
/// `core` at export time), so this only normalizes the *called* number.
pub fn lookup_in_snapshot(snapshot: &Snapshot, number: &str) -> LookupResult {
    let target = normalize(number);
    let Some(ticket) = snapshot
        .tickets
        .iter()
        .find(|t| t.number_norm == target)
    else {
        return LookupResult::NotOurs;
    };

    let holder_name = snapshot
        .holders
        .iter()
        .find(|h| h.id == ticket.holder_id)
        .map(|h| h.name.clone())
        .unwrap_or_else(|| format!("holder {}", ticket.holder_id));

    let already_won = snapshot
        .wins
        .iter()
        .find(|w| w.ticket_id == ticket.id)
        .cloned();

    LookupResult::Ours {
        ticket: ticket.clone(),
        holder_name,
        already_won,
    }
}

#[cfg(test)]
mod tests {
    use super::lookup_in_snapshot;
    use crate::id::{EventId, HolderId, TicketId};
    use crate::model::{Event, Holder, Ticket};
    use crate::sync::Snapshot;

    fn snap() -> Snapshot {
        let event = Event {
            id: EventId(1),
            name: "E".into(),
            date: "2026-08-17".into(),
            active: true,
        };
        let holders = vec![Holder {
            id: HolderId(1),
            name: "Saya".into(),
        }];
        let tickets = vec![Ticket::new(TicketId(1), EventId(1), HolderId(1), "0473")];
        Snapshot::new(event, holders, tickets, vec![])
    }

    #[test]
    fn matches_normalized() {
        assert!(lookup_in_snapshot(&snap(), "473").is_ours());
        assert!(lookup_in_snapshot(&snap(), " 0473 ").is_ours());
    }

    #[test]
    fn miss() {
        assert!(!lookup_in_snapshot(&snap(), "999").is_ours());
    }
}
