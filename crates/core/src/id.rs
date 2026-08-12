//! Newtype IDs.
//!
//! Each entity gets its own ID type so you can't accidentally pass a
//! `HolderId` where an `EventId` is expected. They wrap `u64`; the actual
//! value is assigned by whatever storage backend is used (Postgres serial,
//! in-memory counter, etc.) — `core` never invents IDs itself.

use serde::{Deserialize, Serialize};

macro_rules! define_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u64);

        impl core::fmt::Display for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "{}", self.0)
            }
        }

        impl From<u64> for $name {
            fn from(v: u64) -> Self { Self(v) }
        }
    };
}

define_id!(
    /// Identifies one jalan sehat event (one occasion).
    EventId
);
define_id!(
    /// Identifies a card holder (e.g. you = one holder, your friend = another).
    HolderId
);
define_id!(
    /// Identifies a single undian ticket/card.
    TicketId
);
define_id!(
    /// Identifies a recorded win (a ticket that was drawn as a winner).
    WinId
);
