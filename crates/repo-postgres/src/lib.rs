//! Postgres-backed [`TicketRepo`] for the home server.
//!
//! Uses sqlx with **runtime-checked** queries (`sqlx::query`, not the
//! compile-time `query!` macros), so building this crate needs no live
//! database or `DATABASE_URL`. Behavior mirrors the in-memory reference
//! implementation; the shared `flow` test suite runs against both.
//!
//! Rows map to `core` types via `i64 <-> u64` newtypes. Normalization is done
//! in Rust (via `core::number::normalize`) so the exact same rules apply here
//! and in the offline PWA — the DB never re-derives `number_norm`.

use async_trait::async_trait;
use jalan_sehat_core::{
    Event, EventId, Holder, HolderId, LookupResult, Recap, RepoError, RepoResult, Snapshot, Ticket,
    TicketId, TicketRepo, Win, WinId, WinInput,
    number::normalize,
    recap::HolderTally,
};
use sqlx::{Row, postgres::PgPoolOptions};

/// Map any sqlx error into a backend error, except the unique-violation on a
/// ticket number, which becomes a typed [`RepoError::DuplicateTicket`].
fn map_sqlx(e: sqlx::Error) -> RepoError {
    RepoError::Backend(e.to_string())
}

/// True if the error is a unique-constraint violation (SQLSTATE 23505).
/// True if the error is a foreign-key violation (SQLSTATE 23503) — e.g.
/// deleting a holder that still owns tickets (FK RESTRICT).
fn is_foreign_key_violation(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(db) if db.code().as_deref() == Some("23503"))
}

fn is_unique_violation(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(db) if db.code().as_deref() == Some("23505"))
}

/// Postgres implementation. Clone-cheap: wraps a connection pool.
#[derive(Debug, Clone)]
pub struct PostgresRepo {
    pool: sqlx::PgPool,
}

impl PostgresRepo {
    /// Connect using a `postgres://` URL and return a ready repo.
    pub async fn connect(database_url: &str) -> RepoResult<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect(database_url)
            .await
            .map_err(map_sqlx)?;
        Ok(Self { pool })
    }

    /// Wrap an existing pool (useful when the app owns the pool).
    pub fn from_pool(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }

    /// Create tables if absent. Safe to call on every startup.
    pub async fn migrate(&self) -> RepoResult<()> {
        // Passing a raw &str uses the simple-query protocol, which allows the
        // multiple CREATE ... IF NOT EXISTS statements in schema.sql to run as
        // one batch (the extended/prepared path forbids multiple statements).
        self.pool
            .execute(include_str!("schema.sql"))
            .await
            .map_err(map_sqlx)?;
        Ok(())
    }
}

// ----- row -> model helpers -------------------------------------------------

fn row_to_event(r: &sqlx::postgres::PgRow) -> Event {
    Event {
        id: EventId(r.get::<i64, _>("id") as u64),
        name: r.get("name"),
        date: r.get("date"),
        active: r.get("active"),
    }
}

fn row_to_holder(r: &sqlx::postgres::PgRow) -> Holder {
    Holder {
        id: HolderId(r.get::<i64, _>("id") as u64),
        name: r.get("name"),
    }
}

fn row_to_ticket(r: &sqlx::postgres::PgRow) -> Ticket {
    Ticket {
        id: TicketId(r.get::<i64, _>("id") as u64),
        event_id: EventId(r.get::<i64, _>("event_id") as u64),
        holder_id: HolderId(r.get::<i64, _>("holder_id") as u64),
        number_raw: r.get("number_raw"),
        number_norm: r.get("number_norm"),
    }
}

fn row_to_win(r: &sqlx::postgres::PgRow) -> Win {
    Win {
        id: WinId(r.get::<i64, _>("id") as u64),
        event_id: EventId(r.get::<i64, _>("event_id") as u64),
        ticket_id: TicketId(r.get::<i64, _>("ticket_id") as u64),
        prize: r.get("prize"),
        claimed: r.get("claimed"),
        drawn_at: r.get("drawn_at"),
    }
}

use sqlx::Executor;

#[async_trait]
impl TicketRepo for PostgresRepo {
    async fn create_event(&self, name: &str, date: &str, active: bool) -> RepoResult<Event> {
        let row = sqlx::query(
            "INSERT INTO events (name, date, active) VALUES ($1, $2, $3) \
             RETURNING id, name, date, active",
        )
        .bind(name)
        .bind(date)
        .bind(active)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(row_to_event(&row))
    }

    async fn list_events(&self) -> RepoResult<Vec<Event>> {
        let rows = sqlx::query("SELECT id, name, date, active FROM events ORDER BY id DESC")
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(rows.iter().map(row_to_event).collect())
    }

    async fn update_event(
        &self,
        event: EventId,
        name: &str,
        date: &str,
        active: bool,
    ) -> RepoResult<Event> {
        let row = sqlx::query(
            "UPDATE events SET name = $2, date = $3, active = $4 WHERE id = $1 \
             RETURNING id, name, date, active",
        )
        .bind(event.0 as i64)
        .bind(name)
        .bind(date)
        .bind(active)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;
        row.map(|r| row_to_event(&r))
            .ok_or(RepoError::EventNotFound(event))
    }

    async fn delete_event(&self, event: EventId) -> RepoResult<()> {
        // Tickets and wins cascade (schema ON DELETE CASCADE).
        let res = sqlx::query("DELETE FROM events WHERE id = $1")
            .bind(event.0 as i64)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        if res.rows_affected() == 0 {
            return Err(RepoError::EventNotFound(event));
        }
        Ok(())
    }

    async fn create_holder(&self, name: &str) -> RepoResult<Holder> {
        let row = sqlx::query("INSERT INTO holders (name) VALUES ($1) RETURNING id, name")
            .bind(name)
            .fetch_one(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(row_to_holder(&row))
    }

    async fn list_holders(&self) -> RepoResult<Vec<Holder>> {
        let rows = sqlx::query("SELECT id, name FROM holders ORDER BY id")
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(rows.iter().map(row_to_holder).collect())
    }

    async fn update_holder(&self, holder: HolderId, name: &str) -> RepoResult<Holder> {
        let row = sqlx::query("UPDATE holders SET name = $2 WHERE id = $1 RETURNING id, name")
            .bind(holder.0 as i64)
            .bind(name)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx)?;
        row.map(|r| row_to_holder(&r))
            .ok_or(RepoError::HolderNotFound(holder))
    }

    async fn delete_holder(&self, holder: HolderId) -> RepoResult<()> {
        // holders.id is referenced by tickets ON DELETE RESTRICT, so this fails
        // cleanly (23503) while the holder still owns cards.
        let res = sqlx::query("DELETE FROM holders WHERE id = $1")
            .bind(holder.0 as i64)
            .execute(&self.pool)
            .await
            .map_err(|e| {
                if is_foreign_key_violation(&e) {
                    RepoError::HolderInUse(holder)
                } else {
                    map_sqlx(e)
                }
            })?;
        if res.rows_affected() == 0 {
            return Err(RepoError::HolderNotFound(holder));
        }
        Ok(())
    }

    async fn add_tickets(
        &self,
        event: EventId,
        holder: HolderId,
        numbers: &[String],
    ) -> RepoResult<Vec<Ticket>> {
        // All-or-nothing: one transaction, so a duplicate anywhere in the
        // batch rolls back the whole insert (matches the in-memory backend).
        let mut tx = self.pool.begin().await.map_err(map_sqlx)?;

        // Verify the event exists for a clean typed error rather than an FK
        // violation buried in a backend string.
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM events WHERE id = $1)")
                .bind(event.0 as i64)
                .fetch_one(&mut *tx)
                .await
                .map_err(map_sqlx)?;
        if !exists {
            return Err(RepoError::EventNotFound(event));
        }

        let mut created = Vec::with_capacity(numbers.len());
        for raw in numbers {
            let norm = normalize(raw);
            let res = sqlx::query(
                "INSERT INTO tickets (event_id, holder_id, number_raw, number_norm) \
                 VALUES ($1, $2, $3, $4) \
                 RETURNING id, event_id, holder_id, number_raw, number_norm",
            )
            .bind(event.0 as i64)
            .bind(holder.0 as i64)
            .bind(raw)
            .bind(&norm)
            .fetch_one(&mut *tx)
            .await;

            match res {
                Ok(row) => created.push(row_to_ticket(&row)),
                Err(e) if is_unique_violation(&e) => {
                    return Err(RepoError::DuplicateTicket {
                        event,
                        number: raw.clone(),
                    });
                }
                Err(e) => return Err(map_sqlx(e)),
            }
        }

        tx.commit().await.map_err(map_sqlx)?;
        Ok(created)
    }

    async fn tickets_for_event(&self, event: EventId) -> RepoResult<Vec<Ticket>> {
        let rows = sqlx::query(
            "SELECT id, event_id, holder_id, number_raw, number_norm \
             FROM tickets WHERE event_id = $1 ORDER BY id",
        )
        .bind(event.0 as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(rows.iter().map(row_to_ticket).collect())
    }

    async fn delete_ticket(&self, ticket: TicketId) -> RepoResult<()> {
        // Any win on this ticket cascades (schema ON DELETE CASCADE).
        let res = sqlx::query("DELETE FROM tickets WHERE id = $1")
            .bind(ticket.0 as i64)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        if res.rows_affected() == 0 {
            return Err(RepoError::TicketByIdNotFound(ticket));
        }
        Ok(())
    }

    async fn lookup(&self, event: EventId, number: &str) -> RepoResult<LookupResult> {
        let target = normalize(number);
        // Join holder for the name, and left-join wins for "already won".
        let row = sqlx::query(
            "SELECT t.id, t.event_id, t.holder_id, t.number_raw, t.number_norm, \
                    h.name AS holder_name, \
                    w.id AS win_id, w.event_id AS win_event_id, w.ticket_id AS win_ticket_id, \
                    w.prize AS win_prize, w.claimed AS win_claimed, w.drawn_at AS win_drawn_at \
             FROM tickets t \
             JOIN holders h ON h.id = t.holder_id \
             LEFT JOIN wins w ON w.ticket_id = t.id \
             WHERE t.event_id = $1 AND t.number_norm = $2",
        )
        .bind(event.0 as i64)
        .bind(&target)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;

        let Some(r) = row else {
            return Ok(LookupResult::NotOurs);
        };

        let ticket = row_to_ticket(&r);
        let holder_name: String = r.get("holder_name");
        let already_won = r
            .get::<Option<i64>, _>("win_id")
            .map(|win_id| Win {
                id: WinId(win_id as u64),
                event_id: EventId(r.get::<i64, _>("win_event_id") as u64),
                ticket_id: TicketId(r.get::<i64, _>("win_ticket_id") as u64),
                prize: r.get("win_prize"),
                claimed: r.get("win_claimed"),
                drawn_at: r.get("win_drawn_at"),
            });

        Ok(LookupResult::Ours {
            ticket,
            holder_name,
            already_won,
        })
    }

    async fn record_win(&self, event: EventId, win: WinInput<'_>) -> RepoResult<Win> {
        let target = normalize(win.number);
        let ticket_id: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM tickets WHERE event_id = $1 AND number_norm = $2",
        )
        .bind(event.0 as i64)
        .bind(&target)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;

        let Some(ticket_id) = ticket_id else {
            return Err(RepoError::TicketNotFound {
                event,
                number: win.number.to_string(),
            });
        };

        let row = sqlx::query(
            "INSERT INTO wins (event_id, ticket_id, prize, claimed, drawn_at) \
             VALUES ($1, $2, $3, FALSE, $4) \
             RETURNING id, event_id, ticket_id, prize, claimed, drawn_at",
        )
        .bind(event.0 as i64)
        .bind(ticket_id)
        .bind(win.prize)
        .bind(win.drawn_at)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| {
            // UNIQUE(ticket_id) on wins -> this card already won.
            if is_unique_violation(&e) {
                RepoError::DuplicateWin {
                    event,
                    number: win.number.to_string(),
                }
            } else {
                map_sqlx(e)
            }
        })?;
        Ok(row_to_win(&row))
    }

    async fn set_claimed(&self, win: WinId, claimed: bool) -> RepoResult<Win> {
        let row = sqlx::query(
            "UPDATE wins SET claimed = $2 WHERE id = $1 \
             RETURNING id, event_id, ticket_id, prize, claimed, drawn_at",
        )
        .bind(win.0 as i64)
        .bind(claimed)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;
        row.map(|r| row_to_win(&r))
            .ok_or(RepoError::WinNotFound(win))
    }

    async fn delete_win(&self, win: WinId) -> RepoResult<()> {
        let res = sqlx::query("DELETE FROM wins WHERE id = $1")
            .bind(win.0 as i64)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        if res.rows_affected() == 0 {
            return Err(RepoError::WinNotFound(win));
        }
        Ok(())
    }

    async fn wins_for_event(&self, event: EventId) -> RepoResult<Vec<Win>> {
        let rows = sqlx::query(
            "SELECT id, event_id, ticket_id, prize, claimed, drawn_at \
             FROM wins WHERE event_id = $1 ORDER BY id",
        )
        .bind(event.0 as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(rows.iter().map(row_to_win).collect())
    }

    async fn recap(&self, event: EventId) -> RepoResult<Recap> {
        // Reuse the primitive queries and aggregate in Rust — data is tiny.
        let tickets = self.tickets_for_event(event).await?;
        let wins = self.wins_for_event(event).await?;
        let holders = self.list_holders().await?;

        let per_holder = holders
            .iter()
            .filter_map(|h| {
                let ticket_count = tickets.iter().filter(|t| t.holder_id == h.id).count();
                if ticket_count == 0 {
                    return None;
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
        let ev_row = sqlx::query("SELECT id, name, date, active FROM events WHERE id = $1")
            .bind(event.0 as i64)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx)?
            .ok_or(RepoError::EventNotFound(event))?;
        let ev = row_to_event(&ev_row);

        let tickets = self.tickets_for_event(event).await?;
        let wins = self.wins_for_event(event).await?;

        // Only holders that own a ticket in this event.
        let holders: Vec<Holder> = self
            .list_holders()
            .await?
            .into_iter()
            .filter(|h| tickets.iter().any(|t| t.holder_id == h.id))
            .collect();

        Ok(Snapshot::new(ev, holders, tickets, wins))
    }

    async fn import_results(&self, snapshot: &Snapshot) -> RepoResult<()> {
        // Insert wins that don't yet exist for their ticket. The UNIQUE
        // (ticket_id) constraint makes this idempotent; ON CONFLICT DO NOTHING
        // handles a re-imported snapshot without error.
        let mut tx = self.pool.begin().await.map_err(map_sqlx)?;
        for w in &snapshot.wins {
            sqlx::query(
                "INSERT INTO wins (event_id, ticket_id, prize, claimed, drawn_at) \
                 VALUES ($1, $2, $3, $4, $5) \
                 ON CONFLICT (ticket_id) DO NOTHING",
            )
            .bind(w.event_id.0 as i64)
            .bind(w.ticket_id.0 as i64)
            .bind(&w.prize)
            .bind(w.claimed)
            .bind(&w.drawn_at)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx)?;
        }
        tx.commit().await.map_err(map_sqlx)?;
        Ok(())
    }
}
