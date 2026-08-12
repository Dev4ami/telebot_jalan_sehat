//! WASM surface over `jalan-sehat-core`.
//!
//! The PWA calls this so the offline lookup is byte-for-byte the same logic as
//! the online server — there is no second implementation in JavaScript.
//!
//! Design: a [`LookupEngine`] is constructed once from a snapshot's JSON
//! (fetched from the server and cached in IndexedDB) and held in WASM memory.
//! Each keystroke lookup is then a cheap in-memory call, not a re-parse.

use jalan_sehat_core::{Snapshot, lookup_in_snapshot, normalize, parse_batch};
use wasm_bindgen::prelude::*;

/// Holds a decoded snapshot and answers lookups against it.
#[wasm_bindgen]
pub struct LookupEngine {
    snapshot: Snapshot,
}

#[wasm_bindgen]
impl LookupEngine {
    /// Build from the snapshot JSON string (as returned by `/api/events/{id}/export`).
    ///
    /// Returns an error string if the JSON can't be parsed or the snapshot
    /// version is newer than this build understands.
    #[wasm_bindgen(constructor)]
    pub fn new(snapshot_json: &str) -> Result<LookupEngine, JsError> {
        let snapshot: Snapshot = serde_json::from_str(snapshot_json)
            .map_err(|e| JsError::new(&format!("invalid snapshot JSON: {e}")))?;
        if snapshot.version > jalan_sehat_core::SNAPSHOT_VERSION {
            return Err(JsError::new(&format!(
                "snapshot version {} is newer than supported {}",
                snapshot.version,
                jalan_sehat_core::SNAPSHOT_VERSION
            )));
        }
        Ok(LookupEngine { snapshot })
    }

    /// Look up a called number. Returns the `LookupResult` as a JS value
    /// (`"NotOurs"` or `{ Ours: { ticket, holder_name, already_won } }`) —
    /// the exact shape the server's `/lookup` endpoint returns.
    #[wasm_bindgen]
    pub fn lookup(&self, number: &str) -> Result<JsValue, JsError> {
        let result = lookup_in_snapshot(&self.snapshot, number);
        serde_wasm_bindgen::to_value(&result).map_err(|e| JsError::new(&e.to_string()))
    }

    /// Event name, for showing which snapshot is loaded.
    #[wasm_bindgen(getter)]
    pub fn event_name(&self) -> String {
        self.snapshot.event.name.clone()
    }

    /// Number of tickets in the loaded snapshot.
    #[wasm_bindgen(getter)]
    pub fn ticket_count(&self) -> usize {
        self.snapshot.tickets.len()
    }
}

/// Normalize a single number the same way the whole system does. Exposed for
/// the PWA to preview/echo what will be matched.
#[wasm_bindgen]
pub fn normalize_number(raw: &str) -> String {
    normalize(raw)
}

/// Parse a free-form batch blob into a JSON array of raw number strings, or
/// return an error string. Lets the PWA validate paste input offline too.
#[wasm_bindgen]
pub fn parse_batch_json(blob: &str) -> Result<String, JsError> {
    let numbers = parse_batch(blob).map_err(|e| JsError::new(&e.to_string()))?;
    serde_json::to_string(&numbers).map_err(|e| JsError::new(&e.to_string()))
}
