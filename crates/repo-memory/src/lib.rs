//! In-memory [`TicketRepo`] backed by plain `Vec`s behind a `Mutex`.
//!
//! Purpose: exercise the `core` contract in tests and let the bot/server be
//! developed before Postgres is wired up. It is the reference implementation —
//! the Postgres backend must behave identically. Not persistent.
//!
//! The trait is async and `&self`, so state lives in a `Mutex<Inner>` for
//! interior mutability. A `std::sync::Mutex` is fine here: every critical
//! section is pure in-memory work with no `.await` held across the lock.

use std::sync::Mutex;

use async_trait::async_trait;
use jalan_sehat_core::{
    Event, EventId, Holder, HolderId, LookupResult, Recap, RepoError, RepoResult, Snapshot, Ticket,
    TicketId, TicketRepo, Win, WinId, WinInput,
    number::normalize,
    recap::HolderTally,
};

#[derive(Debug, Default)]
struct Inner {
    events: Vec<Event>,
    holders: Vec<Holder>,
    tickets: Vec<Ticket>,
    wins: Vec<Win>,
    next_event: u64,
    next_holder: u64,
    next_ticket: u64,
    next_win: u64,
}

impl Inner {
    fn event_exists(&self, event: EventId) -> RepoResult<()> {
        if self.events.iter().any(|e| e.id == event) {
            Ok(())
        } else {
            Err(RepoError::EventNotFound(event))
        }
    }

    fn holder_name(&self, holder: HolderId) -> String {
        self.holders
            .iter()
            .find(|h| h.id == holder)
            .map(|h| h.name.clone())
            .unwrap_or_else(|| format!("holder {holder}"))
    }
}

fn bump(counter: &mut u64) -> u64 {
    *counter += 1;
    *counter
}

/// Simple in-memory store. IDs are handed out from monotonic counters.
#[derive(Debug, Default)]
pub struct MemoryRepo {
    inner: Mutex<Inner>,
}

impl MemoryRepo {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // Poisoning only happens if a prior holder panicked mid-op; for this
        // in-memory test aid, recovering the guard is the pragmatic choice.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[async_trait]
impl TicketRepo for MemoryRepo {
    async fn create_event(&self, name: &str, date: &str, active: bool) -> RepoResult<Event> {
        let mut g = self.lock();
        let event = Event {
            id: EventId(bump(&mut g.next_event)),
            name: name.to_string(),
            date: date.to_string(),
            active,
        };
        g.events.push(event.clone());
        Ok(event)
    }

    async fn list_events(&self) -> RepoResult<Vec<Event>> {
        Ok(self.lock().events.clone())
    }

    async fn update_event(
        &self,
        event: EventId,
        name: &str,
        date: &str,
        active: bool,
    ) -> RepoResult<Event> {
        let mut g = self.lock();
        let e = g
            .events
            .iter_mut()
            .find(|e| e.id == event)
            .ok_or(RepoError::EventNotFound(event))?;
        e.name = name.to_string();
        e.date = date.to_string();
        e.active = active;
        Ok(e.clone())
    }

    async fn delete_event(&self, event: EventId) -> RepoResult<()> {
        let mut g = self.lock();
        if !g.events.iter().any(|e| e.id == event) {
            return Err(RepoError::EventNotFound(event));
        }
        // Cascade: drop the event's tickets and wins (mirrors ON DELETE CASCADE).
        g.events.retain(|e| e.id != event);
        let dropped: Vec<TicketId> = g
            .tickets
            .iter()
            .filter(|t| t.event_id == event)
            .map(|t| t.id)
            .collect();
        g.tickets.retain(|t| t.event_id != event);
        g.wins
            .retain(|w| w.event_id != event && !dropped.contains(&w.ticket_id));
        Ok(())
    }

    async fn create_holder(&self, name: &str) -> RepoResult<Holder> {
        let mut g = self.lock();
        let holder = Holder {
            id: HolderId(bump(&mut g.next_holder)),
            name: name.to_string(),
        };
        g.holders.push(holder.clone());
        Ok(holder)
    }

    async fn list_holders(&self) -> RepoResult<Vec<Holder>> {
        Ok(self.lock().holders.clone())
    }

    async fn update_holder(&self, holder: HolderId, name: &str) -> RepoResult<Holder> {
        let mut g = self.lock();
        let h = g
            .holders
            .iter_mut()
            .find(|h| h.id == holder)
            .ok_or(RepoError::HolderNotFound(holder))?;
        h.name = name.to_string();
        Ok(h.clone())
    }

    async fn delete_holder(&self, holder: HolderId) -> RepoResult<()> {
        let mut g = self.lock();
        if !g.holders.iter().any(|h| h.id == holder) {
            return Err(RepoError::HolderNotFound(holder));
        }
        // Mirror the Postgres FK RESTRICT: refuse while the holder owns tickets.
        if g.tickets.iter().any(|t| t.holder_id == holder) {
            return Err(RepoError::HolderInUse(holder));
        }
        g.holders.retain(|h| h.id != holder);
        Ok(())
    }

    async fn add_tickets(
        &self,
        event: EventId,
        holder: HolderId,
        numbers: &[String],
    ) -> RepoResult<Vec<Ticket>> {
        let mut g = self.lock();
        g.event_exists(event)?;

        // Reject duplicates (by normalized form) against existing + incoming.
        let mut seen: std::collections::HashSet<String> = g
            .tickets
            .iter()
            .filter(|t| t.event_id == event)
            .map(|t| t.number_norm.clone())
            .collect();

        let mut created = Vec::with_capacity(numbers.len());
        for raw in numbers {
            let norm = normalize(raw);
            if seen.contains(&norm) {
                return Err(RepoError::DuplicateTicket {
                    event,
                    number: raw.clone(),
                });
            }
            seen.insert(norm);
            let ticket = Ticket::new(
                TicketId(bump(&mut g.next_ticket)),
                event,
                holder,
                raw.clone(),
            );
            g.tickets.push(ticket.clone());
            created.push(ticket);
        }
        Ok(created)
    }

    async fn tickets_for_event(&self, event: EventId) -> RepoResult<Vec<Ticket>> {
        let g = self.lock();
        g.event_exists(event)?;
        Ok(g.tickets
            .iter()
            .filter(|t| t.event_id == event)
            .cloned()
            .collect())
    }

    async fn delete_ticket(&self, ticket: TicketId) -> RepoResult<()> {
        let mut g = self.lock();
        if !g.tickets.iter().any(|t| t.id == ticket) {
            return Err(RepoError::TicketByIdNotFound(ticket));
        }
        // Cascade any win on this ticket.
        g.tickets.retain(|t| t.id != ticket);
        g.wins.retain(|w| w.ticket_id != ticket);
        Ok(())
    }

    async fn lookup(&self, event: EventId, number: &str) -> RepoResult<LookupResult> {
        let g = self.lock();
        g.event_exists(event)?;
        let target = normalize(number);
        let Some(ticket) = g
            .tickets
            .iter()
            .find(|t| t.event_id == event && t.number_norm == target)
        else {
            return Ok(LookupResult::NotOurs);
        };

        let already_won = g.wins.iter().find(|w| w.ticket_id == ticket.id).cloned();

        Ok(LookupResult::Ours {
            holder_name: g.holder_name(ticket.holder_id),
            ticket: ticket.clone(),
            already_won,
        })
    }

    async fn record_win(&self, event: EventId, win: WinInput<'_>) -> RepoResult<Win> {
        let mut g = self.lock();
        g.event_exists(event)?;
        let target = normalize(win.number);
        let ticket_id = g
            .tickets
            .iter()
            .find(|t| t.event_id == event && t.number_norm == target)
            .map(|t| t.id)
            .ok_or_else(|| RepoError::TicketNotFound {
                event,
                number: win.number.to_string(),
            })?;

        // Each card wins at most once (mirrors the Postgres UNIQUE(ticket_id)).
        if g.wins.iter().any(|w| w.ticket_id == ticket_id) {
            return Err(RepoError::DuplicateWin {
                event,
                number: win.number.to_string(),
            });
        }

        let recorded = Win {
            id: WinId(bump(&mut g.next_win)),
            event_id: event,
            ticket_id,
            prize: win.prize.to_string(),
            claimed: false,
            drawn_at: win.drawn_at.to_string(),
        };
        g.wins.push(recorded.clone());
        Ok(recorded)
    }

    async fn set_claimed(&self, win: WinId, claimed: bool) -> RepoResult<Win> {
        let mut g = self.lock();
        let w = g
            .wins
            .iter_mut()
            .find(|w| w.id == win)
            .ok_or(RepoError::WinNotFound(win))?;
        w.claimed = claimed;
        Ok(w.clone())
    }

    async fn delete_win(&self, win: WinId) -> RepoResult<()> {
        let mut g = self.lock();
        if !g.wins.iter().any(|w| w.id == win) {
            return Err(RepoError::WinNotFound(win));
        }
        g.wins.retain(|w| w.id != win);
        Ok(())
    }

    async fn wins_for_event(&self, event: EventId) -> RepoResult<Vec<Win>> {
        let g = self.lock();
        g.event_exists(event)?;
        Ok(g.wins
            .iter()
            .filter(|w| w.event_id == event)
            .cloned()
            .collect())
    }

    async fn recap(&self, event: EventId) -> RepoResult<Recap> {
        let g = self.lock();
        g.event_exists(event)?;
        let tickets: Vec<&Ticket> = g.tickets.iter().filter(|t| t.event_id == event).collect();
        let wins: Vec<Win> = g
            .wins
            .iter()
            .filter(|w| w.event_id == event)
            .cloned()
            .collect();

        let per_holder = g
            .holders
            .iter()
            .filter_map(|h| {
                let ticket_count = tickets.iter().filter(|t| t.holder_id == h.id).count();
                if ticket_count == 0 {
                    return None; // holder has no cards in this event
                }
                let win_count = wins
                    .iter()
                    .filter(|w| {
                        tickets
                            .iter()
                            .any(|t| t.id == w.ticket_id && t.holder_id == h.id)
                    })
                    .count();
                Some(HolderTally {
                    holder_id: h.id,
                    holder_name: h.name.clone(),
                    ticket_count,
                    win_count,
                })
            })
            .collect();

        Ok(Recap {
            total_tickets: tickets.len(),
            total_wins: wins.len(),
            unclaimed_wins: wins.iter().filter(|w| !w.claimed).count(),
            per_holder,
            wins,
        })
    }

    async fn export_event(&self, event: EventId) -> RepoResult<Snapshot> {
        let g = self.lock();
        let ev = g
            .events
            .iter()
            .find(|e| e.id == event)
            .ok_or(RepoError::EventNotFound(event))?
            .clone();

        let tickets: Vec<Ticket> = g
            .tickets
            .iter()
            .filter(|t| t.event_id == event)
            .cloned()
            .collect();
        // Only holders that actually have tickets in this event.
        let holders = g
            .holders
            .iter()
            .filter(|h| tickets.iter().any(|t| t.holder_id == h.id))
            .cloned()
            .collect();
        let wins = g
            .wins
            .iter()
            .filter(|w| w.event_id == event)
            .cloned()
            .collect();

        Ok(Snapshot::new(ev, holders, tickets, wins))
    }

    async fn import_results(&self, snapshot: &Snapshot) -> RepoResult<()> {
        let mut g = self.lock();
        // Merge wins back in. A win is "new" if no existing win targets the
        // same ticket; single field device makes conflicts rare.
        for w in &snapshot.wins {
            let exists = g.wins.iter().any(|e| e.ticket_id == w.ticket_id);
            if !exists {
                let mut merged = w.clone();
                merged.id = WinId(bump(&mut g.next_win));
                g.wins.push(merged);
            }
        }
        Ok(())
    }
}
