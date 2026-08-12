//! End-to-end exercise of the repo contract against the in-memory backend.
//! Mirrors the real usage flow: create event, add cards for two holders,
//! look up called numbers, record a win, recap, and round-trip a snapshot.

use jalan_sehat_core::{LookupResult, TicketRepo, WinInput};
use jalan_sehat_repo_memory::MemoryRepo;

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[tokio::test]
async fn full_flow() {
    let repo = MemoryRepo::new();

    let event = repo
        .create_event("Jalan Sehat Agustus 2026", "2026-08-17", true)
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

    // Lookup tolerates leading-zero / spacing differences.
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
        repo.lookup(event.id, "999").await.unwrap(),
        LookupResult::NotOurs
    );

    // Record a win, then a second lookup shows it as already won.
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
    assert!(!win.claimed);

    match repo.lookup(event.id, "0473").await.unwrap() {
        LookupResult::Ours { already_won, .. } => {
            let w = already_won.expect("should be marked already won");
            assert_eq!(w.prize, "Sepeda");
        }
        LookupResult::NotOurs => panic!(),
    }

    repo.set_claimed(win.id, true).await.unwrap();

    // Recap totals.
    let recap = repo.recap(event.id).await.unwrap();
    assert_eq!(recap.total_tickets, 5);
    assert_eq!(recap.total_wins, 1);
    assert_eq!(recap.unclaimed_wins, 0);
    assert_eq!(recap.per_holder.len(), 2);

    // Snapshot round-trips through JSON and re-imports without duplicating.
    let snap = repo.export_event(event.id).await.unwrap();
    let json = serde_json::to_string(&snap).unwrap();
    let back: jalan_sehat_core::Snapshot = serde_json::from_str(&json).unwrap();
    assert_eq!(back.tickets.len(), 5);
    assert_eq!(back.wins.len(), 1);

    repo.import_results(&back).await.unwrap();
    assert_eq!(repo.wins_for_event(event.id).await.unwrap().len(), 1); // no dup
}

#[tokio::test]
async fn duplicate_rejected() {
    let repo = MemoryRepo::new();
    let e = repo.create_event("E", "2026-08-17", true).await.unwrap();
    let h = repo.create_holder("H").await.unwrap();
    repo.add_tickets(e.id, h.id, &strs(&["007"])).await.unwrap();
    // "7" normalizes to same as "007".
    let err = repo.add_tickets(e.id, h.id, &strs(&["7"])).await;
    assert!(err.is_err());
}
