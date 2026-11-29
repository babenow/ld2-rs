//! M43e: строки журнала от сервера.
//!
//! Клиентский журнал собирается из событий; для готовых уведомлений
//! (крафт, заказы, служебные сообщения) сервер присылает
//! `evt/journal/message` с текстом. Общие функции:
//! - [`to_char`] — конкретному игроку (себе или другому);
//! - [`broadcast`] — всем онлайн, с флагом «только себе» и чёрным
//!   списком `char_id`, которым строку не показывать;
//! - [`broadcast_location`] — то же в пределах локации.

use ld2_protocol::evt::JournalMessage;
use ld2_protocol::names;

use crate::world::World;

/// Отправить готовую строку журнала одному персонажу.
pub fn to_char(world: &World, char_id: &str, text: impl AsRef<str>) {
    let text = text.as_ref();
    if text.trim().is_empty() {
        return;
    }
    let payload = serde_json::to_value(JournalMessage {
        text: text.to_string(),
    })
    .unwrap_or_default();
    let wire = crate::session::event_text(names::EVT_JOURNAL_MESSAGE, None, payload);
    if !wire.is_empty() {
        world.send_to_char(char_id, wire);
    }
}

/// Строка журнала всем онлайн.
///
/// `actor` нужен для флага `only_self`; `blacklist` — `char_id`, которые
/// строку не видят (в том числе при `only_self`).
pub fn broadcast(
    world: &World,
    actor: &str,
    text: impl AsRef<str>,
    only_self: bool,
    blacklist: &[&str],
) {
    if only_self {
        if !blacklist.contains(&actor) {
            to_char(world, actor, text);
        }
        return;
    }
    for char_id in world.online_chars() {
        if blacklist.contains(&char_id.as_str()) {
            continue;
        }
        to_char(world, &char_id, text.as_ref());
    }
}

/// Строка журнала всем в локации (или только `actor` при `only_self`).
pub fn broadcast_location(
    world: &World,
    actor: &str,
    location_id: &str,
    text: impl AsRef<str>,
    only_self: bool,
    blacklist: &[&str],
) {
    if only_self {
        if !blacklist.contains(&actor) {
            to_char(world, actor, text);
        }
        return;
    }
    for char_id in world.chars_in_location(location_id) {
        if blacklist.contains(&char_id.as_str()) {
            continue;
        }
        to_char(world, &char_id, text.as_ref());
    }
}
