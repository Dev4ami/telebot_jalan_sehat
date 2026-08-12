//! Pure message-formatting logic.
//!
//! Kept free of teloxide so it can be unit-tested without a bot token or
//! network: given a domain result, produce the exact text the user sees. The
//! handler layer only does I/O (fetch from repo, send string).

use jalan_sehat_core::{LookupResult, Recap};

/// Header lines for a winning card. Picked at random so the bot doesn't feel
/// like a broken record after the hundredth lookup.
const WIN_HEADERS: &[&str] = &[
    "🎉 <b>GACOR — ini punya kita!</b>",
    "🔥 <b>JACKPOT — punya kita ini!</b>",
    "✨ <b>HOKI — ini kartu kita!</b>",
    "🥳 <b>MENANG — punya kita cuy!</b>",
    "🍀 <b>REZEKI — ini punya kita!</b>",
];

/// Call-to-action tagline for a fresh (not-yet-recorded) win.
const WIN_TAGLINES: &[&str] = &[
    "Gas samperin hadiahnya 🏃",
    "Buruan klaim sebelum keburu 🏆",
    "Cuan! langsung ambil ya 🤑",
    "W besar 🔥 ambil hadiahnya!",
    "Auto menang, jemput bola 🎁",
];

/// Full message for a number that isn't ours. `{}` is the number.
const ZONK_LINES: &[&str] = &[
    "🫥 <b>Zonk — bukan punya kita</b>\nNomor <code>{}</code>, skip aja.",
    "🙅 <b>Yah, bukan kita</b>\nNomor <code>{}</code>, next aja 😌",
    "😔 <b>Bukan punya kita</b>\nNomor <code>{}</code>. Sabar, rezeki gak kemana.",
    "🫤 <b>Belum hoki</b>\nNomor <code>{}</code> bukan kartu kita. Lanjut!",
];

/// Success lines for a freshly recorded win. `{n}` = number, `{p}` = prize.
/// Picked at random so logging ten wins in a row doesn't read identically.
const WIN_RECORDED_LINES: &[&str] = &[
    "🎊 <b>Kecatat!</b>\nNomor <code>{n}</code> menang <b>{p}</b>. Selamat yaa 🥳",
    "✅ <b>Sip, masuk!</b>\nNomor <code>{n}</code> dapet <b>{p}</b>. Gaskeun ambil 🏆",
    "🎉 <b>Tercatat!</b>\nNomor <code>{n}</code> hoki dapet <b>{p}</b>. Mantul 🔥",
    "🥳 <b>Noted!</b>\nNomor <code>{n}</code> menang <b>{p}</b>. Rezeki nomplok 🍀",
    "🏅 <b>Done!</b>\nNomor <code>{n}</code> gondol <b>{p}</b>. Selamat cuy 🤑",
];

/// Pick a variant deterministically from `seed`. Empty slice would panic, but
/// every table above is non-empty.
fn pick<'a>(variants: &[&'a str], seed: usize) -> &'a str {
    variants[seed % variants.len()]
}

/// Format a lookup result as a Telegram message (HTML parse mode).
///
/// `seed` selects among the phrasing variants so repeated lookups don't read
/// identically; pass any changing value (the handler uses the current clock).
/// Same `seed` always yields the same text, keeping this unit-testable.
pub fn format_lookup(number: &str, result: &LookupResult, seed: usize) -> String {
    match result {
        LookupResult::NotOurs => pick(ZONK_LINES, seed).replace("{}", &esc(number)),
        LookupResult::Ours {
            ticket,
            holder_name,
            already_won,
        } => {
            let mut s = format!(
                "{}\nNomor: <code>{}</code>\nAtas nama: <b>{}</b>",
                pick(WIN_HEADERS, seed),
                esc(&ticket.number_raw),
                esc(holder_name),
            );
            match already_won {
                None => {
                    s.push('\n');
                    s.push('\n');
                    // Offset so header and tagline vary independently.
                    s.push_str(pick(WIN_TAGLINES, seed / WIN_HEADERS.len()));
                }
                Some(w) => s.push_str(&format!(
                    "\n\n⚠️ Eits, udah kecatat menang: <b>{}</b>{}",
                    esc(&w.prize),
                    if w.claimed {
                        " · udah diambil ✅"
                    } else {
                        " · belum diambil 📦"
                    },
                )),
            }
            s
        }
    }
}

/// Format the confirmation for a just-recorded win (HTML parse mode).
///
/// `seed` picks the phrasing variant; same seed → same text (unit-testable).
pub fn format_win_recorded(number: &str, prize: &str, seed: usize) -> String {
    pick(WIN_RECORDED_LINES, seed)
        .replace("{n}", &esc(number))
        .replace("{p}", &esc(prize))
}

/// Header for the `/klaim` list: a one-line tally plus a tap hint. The buttons
/// themselves carry the per-win detail, so the header stays short.
pub fn klaim_header(wins: &[jalan_sehat_core::Win]) -> String {
    let total = wins.len();
    let unclaimed = wins.iter().filter(|w| !w.claimed).count();
    format!(
        "🎁 <b>Klaim hadiah</b>\n🏆 Menang: <b>{total}</b> · 📦 Belum diambil: <b>{unclaimed}</b>\nTap buat toggle diambil/belum 👇",
    )
}

/// Format an event recap as a Telegram message.
pub fn format_recap(event_name: &str, recap: &Recap) -> String {
    let mut s = format!(
        "📊 <b>{}</b>\n━━━━━━━━━━━━\n🎫 Total kartu: <b>{}</b>\n🏆 Total menang: <b>{}</b>\n📦 Belum diambil: <b>{}</b>",
        esc(event_name),
        recap.total_tickets,
        recap.total_wins,
        recap.unclaimed_wins,
    );
    if !recap.per_holder.is_empty() {
        s.push_str("\n\n👥 <b>Per orang:</b>");
        for t in &recap.per_holder {
            s.push_str(&format!(
                "\n• {} — <b>{}</b> menang / {} kartu",
                esc(&t.holder_name),
                t.win_count,
                t.ticket_count,
            ));
        }
    }
    s
}

/// Escape the five characters Telegram's HTML parse mode is sensitive to.
pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use jalan_sehat_core::{
        EventId, HolderId, TicketId, WinId,
        model::{Ticket, Win},
        recap::HolderTally,
    };

    fn ticket() -> Ticket {
        Ticket::new(TicketId(1), EventId(1), HolderId(1), "0473")
    }

    #[test]
    fn not_ours() {
        // The number must survive in every variant; the header wording varies.
        for seed in 0..ZONK_LINES.len() {
            let s = format_lookup("999", &LookupResult::NotOurs, seed);
            assert!(s.contains("999"), "seed {seed}: {s}");
            assert!(s.contains("<code>999</code>"), "seed {seed}: {s}");
        }
    }

    #[test]
    fn ours_no_win() {
        let r = LookupResult::Ours {
            ticket: ticket(),
            holder_name: "Saya".into(),
            already_won: None,
        };
        let s = format_lookup("473", &r, 0);
        assert!(s.contains("Saya"));
        assert!(s.contains("0473")); // shows raw stored form
        assert!(!s.contains("udah kecatat"));
        // Every seed shows holder + raw number, none leaks the "already won" branch.
        for seed in 0..25 {
            let s = format_lookup("473", &r, seed);
            assert!(s.contains("Saya"), "seed {seed}: {s}");
            assert!(s.contains("<code>0473</code>"), "seed {seed}: {s}");
            assert!(!s.contains("udah kecatat"), "seed {seed}: {s}");
        }
    }

    #[test]
    fn ours_already_won() {
        let r = LookupResult::Ours {
            ticket: ticket(),
            holder_name: "Saya".into(),
            already_won: Some(Win {
                id: WinId(1),
                event_id: EventId(1),
                ticket_id: TicketId(1),
                prize: "Sepeda".into(),
                claimed: true,
                drawn_at: "2026-08-17T00:00:00Z".into(),
            }),
        };
        let s = format_lookup("0473", &r, 0);
        assert!(s.contains("udah kecatat menang"));
        assert!(s.contains("Sepeda"));
        assert!(s.contains("udah diambil"));
    }

    #[test]
    fn win_recorded_shows_number_and_prize() {
        // Number and prize must survive in every variant; wording varies.
        for seed in 0..WIN_RECORDED_LINES.len() {
            let s = format_win_recorded("0473", "Sepeda", seed);
            assert!(s.contains("<code>0473</code>"), "seed {seed}: {s}");
            assert!(s.contains("Sepeda"), "seed {seed}: {s}");
        }
        // Escaping applies and seed is stable.
        let a = format_win_recorded("A<b>", "me & you", 0);
        assert!(a.contains("&lt;b&gt;"));
        assert!(a.contains("me &amp; you"));
        assert_eq!(a, format_win_recorded("A<b>", "me & you", 0));
        // Different seeds surface different wording.
        assert_ne!(
            format_win_recorded("1", "X", 0),
            format_win_recorded("1", "X", 1),
        );
    }

    #[test]
    fn klaim_header_counts_unclaimed() {
        let mk = |id: u64, claimed: bool| Win {
            id: WinId(id),
            event_id: EventId(1),
            ticket_id: TicketId(id),
            prize: "Sepeda".into(),
            claimed,
            drawn_at: "2026-08-17T00:00:00Z".into(),
        };
        let wins = vec![mk(1, true), mk(2, false), mk(3, false)];
        let s = klaim_header(&wins);
        assert!(s.contains("Menang: <b>3</b>"), "{s}");
        assert!(s.contains("Belum diambil: <b>2</b>"), "{s}");
        // Empty is well-formed too (0/0).
        let e = klaim_header(&[]);
        assert!(e.contains("Menang: <b>0</b>"), "{e}");
    }

    #[test]
    fn recap_lists_holders() {
        let recap = Recap {
            total_tickets: 10,
            total_wins: 2,
            unclaimed_wins: 1,
            per_holder: vec![HolderTally {
                holder_id: HolderId(1),
                holder_name: "Saya".into(),
                ticket_count: 7,
                win_count: 2,
            }],
            wins: vec![],
        };
        let s = format_recap("Agustus", &recap);
        assert!(s.contains("Agustus"));
        assert!(s.contains("Saya"));
        assert!(s.contains("7 kartu"));
    }

    #[test]
    fn html_escaped() {
        let r = LookupResult::Ours {
            ticket: Ticket::new(TicketId(1), EventId(1), HolderId(1), "A<b>"),
            holder_name: "me & you".into(),
            already_won: None,
        };
        let s = format_lookup("x", &r, 0);
        assert!(s.contains("&lt;b&gt;"));
        assert!(s.contains("me &amp; you"));
    }

    #[test]
    fn seed_varies_wording() {
        // Different seeds should surface different zonk phrasings, proving the
        // variation actually kicks in (not just falling through to one line).
        let a = format_lookup("1", &LookupResult::NotOurs, 0);
        let b = format_lookup("1", &LookupResult::NotOurs, 1);
        assert_ne!(a, b);
        // ...and the same seed is stable (unit-testable, no hidden randomness).
        assert_eq!(a, format_lookup("1", &LookupResult::NotOurs, 0));
    }
}
