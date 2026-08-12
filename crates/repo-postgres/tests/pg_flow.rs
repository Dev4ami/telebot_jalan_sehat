//! Integration test for the Postgres backend, gated on a live database.
//!
//! Runs only when `JALAN_TEST_DATABASE_URL` is set, e.g.:
//!
//! ```text
//! JALAN_TEST_DATABASE_URL=postgres://user:pass@homeserver/jalan_test cargo test -p jalan-sehat-repo-postgres
//! ```
//!
//! It mirrors the in-memory `flow` test so both backends are proven against
//! the same contract. It creates its own event/holders, so it can run against
//! a shared database without clobbering real data — but point it at a
//! throwaway DB to be safe (it does not drop tables).

use jalan_sehat_core::{LookupResult, TicketRepo, WinInput};
use jalan_sehat_repo_postgres::PostgresRepo;

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

async fn repo_or_skip() -> Option<PostgresRepo> {
    let url = std::env::var("JALAN_TEST_DATABASE_URL").ok()?;
    let repo = PostgresRepo::connect(&url)
        .await
        .expect("connect to test database");
    repo.migrate().await.expect("migrate");
    Some(repo)
}

#[tokio::test]
async fn pg_full_flow() {
    let Some(repo) = repo_or_skip().await else {
        eprintln!("skipping: JALAN_TEST_DATABASE_URL not set");
        return;
    };

    let event = repo
        .create_event("PG Test Event", "2026-08-17", true)
        .await
        .unwrap();
    let me = repo.create_holder("Saya").await.unwrap();
    let friend = repo.create_holder("Teman").await.unwrap();

    repo.add_tickets(event.id, me.id, &strs(&["001", "002", "0473"]))
        .await
        .unwrap();
    repo.add_tickets(event.id, friend.id, &strs(&["100", "101"]))
        .await
        .unwrap();

    // Duplicate across spellings is rejected.
    assert!(
        repo.add_tickets(event.id, me.id, &strs(&["473"]))
            .await
            .is_err()
    );

    // Lookup normalizes.
    match repo.lookup(event.id, "473").await.unwrap() {
        LookupResult::Ours {
            holder_name,
            already_won,
            ..
        } => {
            assert_eq!(holder_name, "Saya");
            assert!(already_won.is_none());
        }
        LookupResult::NotOurs => panic!("473 should match 0473"),
    }
    assert_eq!(
        repo.lookup(event.id, "999999").await.unwrap(),
        LookupResult::NotOurs
    );

    // Win + already-won on second lookup.
    let win = repo
        .record_win(
            event.id,
            WinInput {
                number: "0473",
                prize: "Sepeda",
                drawn_at: "2026-08-17T08:30:00Z",
            },
        )
        .await
        .unwrap();
    match repo.lookup(event.id, "0473").await.unwrap() {
        LookupResult::Ours { already_won, .. } => {
            assert_eq!(already_won.unwrap().prize, "Sepeda");
        }
        LookupResult::NotOurs => panic!(),
    }

    repo.set_claimed(win.id, true).await.unwrap();

    let recap = repo.recap(event.id).await.unwrap();
    assert_eq!(recap.total_tickets, 5);
    assert_eq!(recap.total_wins, 1);
    assert_eq!(recap.unclaimed_wins, 0);
    assert_eq!(recap.per_holder.len(), 2);

    // Snapshot round-trip + idempotent re-import.
    let snap = repo.export_event(event.id).await.unwrap();
    assert_eq!(snap.tickets.len(), 5);
    assert_eq!(snap.wins.len(), 1);
    repo.import_results(&snap).await.unwrap();
    assert_eq!(repo.wins_for_event(event.id).await.unwrap().len(), 1);
}
