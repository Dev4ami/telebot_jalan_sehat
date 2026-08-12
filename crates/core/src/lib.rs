//! # jalan-sehat-core
//!
//! Pure domain logic for managing undian (lottery) cards at a jalan sehat
//! event, from the perspective of a *participant* who holds many cards and
//! needs to quickly answer: "the committee called a number — is it ours, and
//! who holds it?"
//!
//! This crate has **no I/O**: no database, no network, no clock. It defines
//! the data model, the number-normalization rules that make lookup reliable,
//! the [`TicketRepo`](repo::TicketRepo) storage seam, and the snapshot format
//! used to sync between the home Postgres server and an offline field device.
//!
//! Backends (Postgres, in-memory, WASM/IndexedDB) live in separate crates and
//! implement [`TicketRepo`]; the bot, web server, and offline PWA all depend
//! only on this trait, so the undian logic is identical everywhere.

pub mod error;
pub mod id;
pub mod input;
pub mod lookup;
pub mod model;
pub mod number;
pub mod recap;
pub mod repo;
pub mod sync;

// Re-export the most-used items so downstream crates can `use
// jalan_sehat_core::{TicketRepo, Event, LookupResult, ...}` directly.
pub use error::{RepoError, RepoResult};
pub use id::{EventId, HolderId, TicketId, WinId};
pub use input::{parse_batch, ParseError};
pub use lookup::{lookup_in_snapshot, LookupResult};
pub use model::{Event, Holder, Ticket, Win};
pub use number::normalize;
pub use recap::{HolderTally, Recap};
pub use repo::{TicketRepo, WinInput};
pub use sync::{Snapshot, SNAPSHOT_VERSION};
