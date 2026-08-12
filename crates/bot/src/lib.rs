//! Telegram bot as a library.
//!
//! Runs on the home server next to Postgres (DB never exposed to the internet;
//! you reach the bot through Telegram's cloud). The repo backend is built by the
//! caller and handed to [`run`], so the bot shares one backend with the web
//! layer inside the combined `jalan-sehat` binary.
//!
//! Hot path: send a plain number as a message -> the bot replies MENANG/tidak.
//! Commands manage events, wins, and recap. Access is gated by an allowlist of
//! Telegram user ids (fail-closed).

pub mod config;
pub mod reply;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use jalan_sehat_core::{EventId, RepoError, TicketRepo, WinInput};
use teloxide::{
    prelude::*,
    types::{InlineKeyboardButton, InlineKeyboardMarkup, ParseMode},
    utils::command::BotCommands,
    ApiError, RequestError,
};

use crate::config::Allowlist;

/// Shared state handed to every handler.
#[derive(Clone)]
struct BotState {
    repo: Arc<dyn TicketRepo>,
    allow: Allowlist,
    /// Per-chat selected event; falls back to the active event when absent.
    selected: Arc<Mutex<HashMap<i64, EventId>>>,
}

#[derive(BotCommands, Clone)]
#[command(
    rename_rule = "lowercase",
    description = "Menu perintah:"
)]
enum Command {
    #[command(description = "liat bantuan")]
    Help,
    #[command(description = "mulai dari sini")]
    Start,
    #[command(description = "liat & pilih event")]
    Events,
    #[command(description = "rekap event yang aktif")]
    Recap,
    #[command(description = "cek nomor: /cek 0473")]
    Cek(String),
    #[command(description = "catat menang: /menang 0473 Sepeda")]
    Menang(String),
    #[command(description = "centang hadiah udah diambil")]
    Klaim,
}

/// True if `TELOXIDE_TOKEN` is set and non-empty. The combined runner uses this
/// to decide whether to start the bot at all.
pub fn token_present() -> bool {
    std::env::var("TELOXIDE_TOKEN")
        .map(|t| !t.trim().is_empty())
        .unwrap_or(false)
}

/// Run the bot dispatcher until the process ends. Reads the token from
/// `TELOXIDE_TOKEN` (via [`Bot::from_env`]) and the allowlist from
/// `ALLOWED_USER_IDS`. The `repo` is shared with the web layer by the caller.
pub async fn run(repo: Arc<dyn TicketRepo>) {
    let allow = Allowlist::parse(&std::env::var("ALLOWED_USER_IDS").unwrap_or_default());
    if allow.is_empty() {
        tracing::warn!(
            "ALLOWED_USER_IDS is empty — bot will refuse ALL users. Set it to your Telegram id."
        );
    } else {
        tracing::info!("allowlist has {} user id(s)", allow.len());
    }

    let state = BotState {
        repo,
        allow,
        selected: Arc::new(Mutex::new(HashMap::new())),
    };

    let bot = Bot::from_env();
    tracing::info!("bot starting");

    // Register the command list so Telegram shows the "Menu" button (bottom-left
    // of the chat). Best-effort: a failure here shouldn't stop the bot.
    if let Err(e) = bot.set_my_commands(Command::bot_commands()).await {
        tracing::warn!("failed to set command menu: {e}");
    }

    let handler = dptree::entry()
        .branch(Update::filter_message().endpoint(on_message))
        .branch(Update::filter_callback_query().endpoint(on_callback));

    Dispatcher::builder(bot, handler)
        .dependencies(dptree::deps![state])
        .enable_ctrlc_handler()
        .build()
        .dispatch()
        .await;
}

/// Single message entry point: gate on the allowlist, then route commands vs
/// plain-number lookups.
async fn on_message(bot: Bot, msg: Message, state: BotState) -> ResponseResult<()> {
    // Auth gate (fail-closed).
    let uid = msg.from.as_ref().map(|u| u.id.0 as i64).unwrap_or(-1);
    if !state.allow.allows(uid) {
        bot.send_message(
            msg.chat.id,
            format!("🔒 Belum di-list nih, akses ditolak.\nUser id kamu: <code>{uid}</code>\nMinta admin masukin ke daftar ya."),
        )
        .parse_mode(teloxide::types::ParseMode::Html)
        .await?;
        return Ok(());
    }

    let text = msg.text().unwrap_or("").trim().to_string();

    // Try to parse a command first.
    if let Ok(cmd) = Command::parse(&text, "bot") {
        return handle_command(bot, msg, state, cmd).await;
    }

    // Not a command: if it looks like a bare number/token, treat as lookup.
    if !text.is_empty() && !text.starts_with('/') {
        return do_lookup(bot, msg, state, &text).await;
    }

    bot.send_message(msg.chat.id, "Ketik nomornya aja buat cek, atau /help kalau bingung 👀")
        .await?;
    Ok(())
}

async fn handle_command(
    bot: Bot,
    msg: Message,
    state: BotState,
    cmd: Command,
) -> ResponseResult<()> {
    match cmd {
        Command::Help | Command::Start => {
            let mut t = String::from("👋 Halo! Ini bot cek undian jalan sehat.\n\n");
            t.push_str(&Command::descriptions().to_string());
            t.push_str("\n\n💡 Cara cepet: kirim nomornya langsung tanpa perintah, contoh <code>0473</code> — nanti dibales gacor/zonk.");
            send_html(&bot, &msg, &t).await?;
        }
        Command::Events => {
            match state.repo.list_events().await {
                Ok(events) if !events.is_empty() => {
                    let sel = current_event(&state, chat_key(&msg)).await;
                    let keyboard = events_keyboard(&events, sel);
                    bot.send_message(msg.chat.id, "🗓 <b>Pilih event:</b>\nTap salah satu di bawah 👇")
                        .parse_mode(ParseMode::Html)
                        .reply_markup(keyboard)
                        .await?;
                }
                Ok(_) => { bot.send_message(msg.chat.id, "Belum ada event nih. Bikin dulu di dashboard web ya 🙌").await?; }
                Err(e) => { send_err(&bot, &msg, e).await?; }
            }
        }
        Command::Recap => {
            let Some(ev) = require_event(&bot, &msg, &state).await? else { return Ok(()); };
            let events = state.repo.list_events().await.unwrap_or_default();
            let name = events.iter().find(|e| e.id == ev).map(|e| e.name.clone()).unwrap_or_default();
            match state.repo.recap(ev).await {
                Ok(r) => send_html(&bot, &msg, &reply::format_recap(&name, &r)).await?,
                Err(e) => send_err(&bot, &msg, e).await?,
            };
        }
        Command::Cek(arg) => {
            let n = arg.trim().to_string();
            if n.is_empty() {
                bot.send_message(msg.chat.id, "Mau cek nomor berapa? Contoh: /cek 0473").await?;
            } else {
                do_lookup(bot, msg, state, &n).await?;
            }
        }
        Command::Menang(arg) => {
            handle_menang(bot, msg, state, &arg).await?;
        }
        Command::Klaim => {
            handle_klaim(bot, msg, state).await?;
        }
    }
    Ok(())
}

/// `/klaim` — show the event's wins as tappable boxes; tapping toggles the
/// claimed flag in place. Closes the "won → collected → checked off" loop
/// without leaving Telegram.
async fn handle_klaim(bot: Bot, msg: Message, state: BotState) -> ResponseResult<()> {
    let Some(ev) = require_event(&bot, &msg, &state).await? else { return Ok(()); };
    let (wins, tickets) = match tokio::try_join!(
        state.repo.wins_for_event(ev),
        state.repo.tickets_for_event(ev),
    ) {
        Ok(pair) => pair,
        Err(e) => { send_err(&bot, &msg, e).await?; return Ok(()); }
    };
    if wins.is_empty() {
        bot.send_message(msg.chat.id, "Belum ada yang menang di event ini 🤷 Catat dulu pakai /menang.").await?;
        return Ok(());
    }
    let numbers = ticket_numbers(&tickets);
    let keyboard = wins_keyboard(&wins, &numbers, None);
    bot.send_message(msg.chat.id, reply::klaim_header(&wins))
        .parse_mode(ParseMode::Html)
        .reply_markup(keyboard)
        .await?;
    Ok(())
}

/// `/menang <nomor> <hadiah...>` — record a win against the current event.
async fn handle_menang(
    bot: Bot,
    msg: Message,
    state: BotState,
    arg: &str,
) -> ResponseResult<()> {
    let Some(ev) = require_event(&bot, &msg, &state).await? else { return Ok(()); };
    let arg = arg.trim();
    let Some((number, prize)) = arg.split_once(char::is_whitespace) else {
        bot.send_message(msg.chat.id, "Formatnya: /menang <nomor> <hadiah>, contoh /menang 0473 Sepeda").await?;
        return Ok(());
    };
    let prize = prize.trim();
    if prize.is_empty() {
        bot.send_message(msg.chat.id, "Hadiahnya belum diisi 👀 Contoh: /menang 0473 Sepeda").await?;
        return Ok(());
    }
    let drawn_at = now_iso8601();
    match state
        .repo
        .record_win(ev, WinInput { number: number.trim(), prize, drawn_at: &drawn_at })
        .await
    {
        Ok(w) => {
            let text = reply::format_win_recorded(number.trim(), &w.prize, wording_seed());
            send_html(&bot, &msg, &text).await?;
        }
        Err(RepoError::TicketNotFound { .. }) => {
            bot.send_message(msg.chat.id, format!("🫥 Nomor {} bukan punya kita, jadi nggak dicatat.", number.trim())).await?;
        }
        Err(RepoError::DuplicateWin { .. }) => {
            bot.send_message(msg.chat.id, format!("⚠️ Nomor {} udah kecatat menang dari tadi kok 😎", number.trim())).await?;
        }
        Err(e) => { send_err(&bot, &msg, e).await?; }
    }
    Ok(())
}

/// Perform a lookup and reply.
async fn do_lookup(bot: Bot, msg: Message, state: BotState, number: &str) -> ResponseResult<()> {
    let Some(ev) = require_event(&bot, &msg, &state).await? else { return Ok(()); };
    match state.repo.lookup(ev, number).await {
        Ok(result) => {
            let text = reply::format_lookup(number, &result, wording_seed());
            send_html(&bot, &msg, &text).await?
        }
        Err(e) => send_err(&bot, &msg, e).await?,
    };
    Ok(())
}

// ----- inline event picker --------------------------------------------------

/// Callback-data prefixes. Kept short — Telegram caps callback data at 64 bytes.
const CB_USE: &str = "use:";
const CB_CLAIM: &str = "claim:";
/// Arm the delete confirmation for a win (`del:<id>`); `del:0` cancels.
const CB_DEL: &str = "del:";
/// Actually delete the win (`delok:<id>`) — only reached from the armed row.
const CB_DELOK: &str = "delok:";

/// Build the box-grid of event buttons. The currently-used event is marked with
/// a check so the tap target doubles as a status display. One button per row
/// keeps long event names readable on a phone.
fn events_keyboard(events: &[jalan_sehat_core::Event], selected: Option<EventId>) -> InlineKeyboardMarkup {
    let rows = events.iter().map(|e| {
        let mark = if Some(e.id) == selected { "✅ " } else { "" };
        let label = format!("{mark}{} · {}", e.name, e.date);
        vec![InlineKeyboardButton::callback(label, format!("{CB_USE}{}", e.id))]
    });
    InlineKeyboardMarkup::new(rows)
}

/// Map ticket id -> its raw (display) number, for labelling wins that only
/// carry a `ticket_id`.
fn ticket_numbers(tickets: &[jalan_sehat_core::Ticket]) -> HashMap<jalan_sehat_core::TicketId, String> {
    tickets.iter().map(|t| (t.id, t.number_raw.clone())).collect()
}

/// Build the box-grid of win buttons. Each normal row is `[✅/📦 num · prize] [🗑]`:
/// the left button toggles the claimed flag, the trash button *arms* deletion.
/// The armed win's row is replaced by an explicit `[⚠️ Hapus? ] [✅ Ya] [✖️ Batal]`
/// confirm strip so a single stray tap never destroys a record.
fn wins_keyboard(
    wins: &[jalan_sehat_core::Win],
    numbers: &HashMap<jalan_sehat_core::TicketId, String>,
    armed: Option<jalan_sehat_core::WinId>,
) -> InlineKeyboardMarkup {
    let rows = wins.iter().map(|w| {
        let num = numbers.get(&w.ticket_id).map(String::as_str).unwrap_or("?");
        if armed == Some(w.id) {
            vec![
                InlineKeyboardButton::callback(format!("⚠️ Hapus {num}?"), format!("{CB_DEL}{}", w.id)),
                InlineKeyboardButton::callback("✅ Ya", format!("{CB_DELOK}{}", w.id)),
                InlineKeyboardButton::callback("✖️ Batal", format!("{CB_DEL}0")),
            ]
        } else {
            let mark = if w.claimed { "✅" } else { "📦" };
            vec![
                InlineKeyboardButton::callback(format!("{mark} {num} · {}", w.prize), format!("{CB_CLAIM}{}", w.id)),
                InlineKeyboardButton::callback("🗑", format!("{CB_DEL}{}", w.id)),
            ]
        }
    });
    InlineKeyboardMarkup::new(rows)
}

/// Handle a tap on an inline event button: select the event for this chat and
/// refresh the message in place so the ✅ moves to the chosen box.
async fn on_callback(bot: Bot, q: CallbackQuery, state: BotState) -> ResponseResult<()> {
    // Auth gate — same fail-closed rule as messages.
    let uid = q.from.id.0 as i64;
    if !state.allow.allows(uid) {
        bot.answer_callback_query(q.id)
            .text("🔒 Akses ditolak.")
            .show_alert(true)
            .await?;
        return Ok(());
    }

    let Some(data) = q.data.as_deref().map(str::to_owned) else {
        bot.answer_callback_query(q.id).await?;
        return Ok(());
    };
    // Where to edit: the message the buttons are attached to.
    let Some(message) = q.message.as_ref() else {
        bot.answer_callback_query(q.id).await?;
        return Ok(());
    };
    let chat = message.chat().id;
    let mid = message.id();

    // Route by callback-data prefix. `delok:` is checked before `del:` (they're
    // disjoint, but keeping delete-confirm first documents intent).
    if let Some(rest) = data.strip_prefix(CB_USE) {
        on_use(&bot, &state, q.id, chat, mid, rest).await
    } else if let Some(rest) = data.strip_prefix(CB_CLAIM) {
        on_claim(&bot, &state, q.id, chat, mid, rest).await
    } else if let Some(rest) = data.strip_prefix(CB_DELOK) {
        on_del(&bot, &state, q.id, chat, mid, rest, true).await
    } else if let Some(rest) = data.strip_prefix(CB_DEL) {
        on_del(&bot, &state, q.id, chat, mid, rest, false).await
    } else {
        bot.answer_callback_query(q.id).await?;
        Ok(())
    }
}

/// Tap on an event box: select it for this chat, refresh the picker in place.
async fn on_use(
    bot: &Bot,
    state: &BotState,
    qid: String,
    chat: ChatId,
    mid: teloxide::types::MessageId,
    id_str: &str,
) -> ResponseResult<()> {
    let Ok(id) = id_str.parse::<u64>() else {
        bot.answer_callback_query(qid).text("Data tombol rusak.").await?;
        return Ok(());
    };

    // Verify the event still exists before selecting.
    let events = state.repo.list_events().await.unwrap_or_default();
    let Some(chosen) = events.iter().find(|e| e.id == EventId(id)) else {
        bot.answer_callback_query(qid)
            .text("Event itu udah nggak ada 😴")
            .await?;
        return Ok(());
    };
    let name = chosen.name.clone();

    state.selected.lock().unwrap().insert(chat.0, EventId(id));

    // Toast confirmation on the button, naming the event so it's clearly a hit.
    bot.answer_callback_query(qid)
        .text(format!("✅ Kepilih: {name}"))
        .await?;

    // Refresh the picker in place: the header now reflects the active event so
    // the tap gives visible feedback (not just the transient toast), and the ✅
    // moves to the chosen box. Text changes every distinct pick, so "message is
    // not modified" only fires on re-tapping the same event — a no-op we swallow;
    // everything else propagates.
    let keyboard = events_keyboard(&events, Some(EventId(id)));
    let header = format!(
        "🗓 <b>Event aktif:</b> {}\nTap event lain buat ganti 👇",
        reply::esc(&name),
    );
    edit_or_ignore_nomod(bot.edit_message_text(chat, mid, header).parse_mode(ParseMode::Html).reply_markup(keyboard)).await
}

/// Tap on a win box: flip its claimed flag, refresh the list in place so the
/// ✅/📦 marker updates.
async fn on_claim(
    bot: &Bot,
    state: &BotState,
    qid: String,
    chat: ChatId,
    mid: teloxide::types::MessageId,
    id_str: &str,
) -> ResponseResult<()> {
    let Ok(id) = id_str.parse::<u64>() else {
        bot.answer_callback_query(qid).text("Data tombol rusak.").await?;
        return Ok(());
    };
    let win_id = jalan_sehat_core::WinId(id);

    // Resolve the event the same way the rest of the bot does (explicit
    // selection, else active fallback) — not just the `selected` map, since
    // `/klaim` may have run off the active-event fallback without recording one.
    let Some(ev) = current_event(state, chat.0).await else {
        return finish_claim_no_event(bot, qid).await;
    };
    let wins = state.repo.wins_for_event(ev).await.unwrap_or_default();
    let Some(cur) = wins.iter().find(|w| w.id == win_id) else {
        bot.answer_callback_query(qid).text("Hadiah itu udah nggak ada 😴").await?;
        return Ok(());
    };
    let want = !cur.claimed;

    match state.repo.set_claimed(win_id, want).await {
        Ok(_) => {
            bot.answer_callback_query(qid)
                .text(if want { "✅ Ditandai udah diambil" } else { "📦 Ditandai belum diambil" })
                .await?;
        }
        Err(e) => {
            bot.answer_callback_query(qid).text("Gagal update 😵").await?;
            tracing::warn!("set_claimed failed: {e}");
            return Ok(());
        }
    }

    // Re-read and refresh the list in place (nothing armed after a toggle).
    refresh_klaim(bot, state, ev, chat, mid, None).await
}

/// Tap on a win's trash / confirm buttons. `id_str` is the target win id, or
/// `0` to cancel and disarm. Confirming (`CB_DELOK`) deletes; arming (`CB_DEL`)
/// just re-renders that row as a confirm strip.
async fn on_del(
    bot: &Bot,
    state: &BotState,
    qid: String,
    chat: ChatId,
    mid: teloxide::types::MessageId,
    id_str: &str,
    confirmed: bool,
) -> ResponseResult<()> {
    let Ok(id) = id_str.parse::<u64>() else {
        bot.answer_callback_query(qid).text("Data tombol rusak.").await?;
        return Ok(());
    };
    let Some(ev) = current_event(state, chat.0).await else {
        return finish_claim_no_event(bot, qid).await;
    };

    if confirmed {
        match state.repo.delete_win(jalan_sehat_core::WinId(id)).await {
            Ok(_) => { bot.answer_callback_query(qid).text("🗑 Kehapus").await?; }
            Err(e) => {
                bot.answer_callback_query(qid).text("Gagal hapus 😵").await?;
                tracing::warn!("delete_win failed: {e}");
                return Ok(());
            }
        }
        return refresh_klaim(bot, state, ev, chat, mid, None).await;
    }

    // Arm (id != 0) or cancel (id == 0). Just re-render with the row highlighted.
    bot.answer_callback_query(qid).await?;
    let armed = (id != 0).then_some(jalan_sehat_core::WinId(id));
    refresh_klaim(bot, state, ev, chat, mid, armed).await
}

/// Re-read the event's wins and repaint the `/klaim` message in place, with an
/// optional armed row (delete confirmation).
async fn refresh_klaim(
    bot: &Bot,
    state: &BotState,
    ev: EventId,
    chat: ChatId,
    mid: teloxide::types::MessageId,
    armed: Option<jalan_sehat_core::WinId>,
) -> ResponseResult<()> {
    let (wins, tickets) = match tokio::try_join!(
        state.repo.wins_for_event(ev),
        state.repo.tickets_for_event(ev),
    ) {
        Ok(pair) => pair,
        Err(_) => return Ok(()),
    };
    let numbers = ticket_numbers(&tickets);
    let keyboard = wins_keyboard(&wins, &numbers, armed);
    edit_or_ignore_nomod(
        bot.edit_message_text(chat, mid, reply::klaim_header(&wins))
            .parse_mode(ParseMode::Html)
            .reply_markup(keyboard),
    )
    .await
}

async fn finish_claim_no_event(bot: &Bot, qid: String) -> ResponseResult<()> {
    bot.answer_callback_query(qid)
        .text("Eventnya udah nggak ada 😴")
        .await?;
    Ok(())
}

/// Await an edit request, treating Telegram's "message is not modified" as a
/// no-op success (re-tapping the same state) and propagating everything else.
async fn edit_or_ignore_nomod<E>(req: E) -> ResponseResult<()>
where
    E: std::future::IntoFuture<Output = Result<Message, RequestError>>,
{
    match req.await {
        Ok(_) => Ok(()),
        Err(RequestError::Api(ApiError::MessageNotModified)) => Ok(()),
        Err(e) => Err(e),
    }
}

// ----- event resolution -----------------------------------------------------

fn chat_key(msg: &Message) -> i64 {
    msg.chat.id.0
}

/// The event this chat should act on: explicit selection, else the active
/// event, else None.
async fn current_event(state: &BotState, chat: i64) -> Option<EventId> {
    if let Some(id) = state.selected.lock().unwrap().get(&chat).copied() {
        return Some(id);
    }
    let events = state.repo.list_events().await.ok()?;
    events
        .iter()
        .find(|e| e.active)
        .or_else(|| events.first())
        .map(|e| e.id)
}

/// Like [`current_event`] but sends a helpful message and returns None if there
/// is no event to act on.
async fn require_event(
    bot: &Bot,
    msg: &Message,
    state: &BotState,
) -> ResponseResult<Option<EventId>> {
    match current_event(state, chat_key(msg)).await {
        Some(ev) => Ok(Some(ev)),
        None => {
            bot.send_message(msg.chat.id, "Belum ada event nih. Bikin dulu di dashboard web ya 🙌")
                .await?;
            Ok(None)
        }
    }
}

// ----- helpers --------------------------------------------------------------

async fn send_html(bot: &Bot, msg: &Message, text: &str) -> ResponseResult<()> {
    bot.send_message(msg.chat.id, text)
        .parse_mode(teloxide::types::ParseMode::Html)
        .await?;
    Ok(())
}

async fn send_err(bot: &Bot, msg: &Message, e: RepoError) -> ResponseResult<()> {
    bot.send_message(msg.chat.id, format!("😵 Waduh, ada error: {e}")).await?;
    Ok(())
}

fn now_iso8601() -> String {
    use time::OffsetDateTime;
    use time::format_description::well_known::Rfc3339;
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
}

/// A cheap, ever-changing value used to pick a phrasing variant for replies.
/// Not cryptographic — just the current nanosecond, which differs message to
/// message. Keeping the randomness here (not in `reply`) leaves formatting pure
/// and unit-testable.
fn wording_seed() -> usize {
    use time::OffsetDateTime;
    OffsetDateTime::now_utc().nanosecond() as usize
}
