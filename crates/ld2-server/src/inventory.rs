//! M43e: выдача и списание предметов с журнальными событиями.
//!
//! Единая точка для действий, которые меняют рюкзак вне магазина/лута:
//! крафт, возврат материалов, награды-предметы. Функции сразу шлют
//! владельцу `evt/item/added` / `evt/item/state` / `evt/item/removed`,
//! поэтому клиент в том же кадре обновляет инвентарь и пишет в журнал
//! «Вы получили …» / «Вы использовали …» (без отдельных «крафт готов»).

use ld2_protocol::evt::{ItemAdded, ItemRemovalReason, ItemRemoved, ItemState};
use ld2_protocol::names;
use serde_json::json;

use crate::db;
use crate::session::item_snapshot;
use crate::state::SharedState;

fn event<T: serde::Serialize>(ty: &str, payload: &T) -> String {
    crate::session::event_text(ty, None, serde_json::to_value(payload).unwrap_or_default())
}

fn send(state: &SharedState, char_id: &str, text: String) {
    if text.is_empty() {
        return;
    }
    let world = state.world.lock().expect("мир");
    world.send_to_char(char_id, text);
}

/// Выдать `qty` предметов по `id` определения или типу и вернуть
/// события (`evt/item/*`) для адресной отправки вызывающим.
///
/// Возвращает строку и её определение (имя нужно для громкой строки
/// «[имя] выковал …»). `None` — такого предмета нет в контенте.
pub async fn give_events(
    state: &SharedState,
    char_id: &str,
    item_ref: &str,
    qty: i64,
) -> Result<Option<(db::items::ItemRow, db::items::ItemDefRow, Vec<String>)>, sqlx::Error> {
    let qty = qty.max(1);
    let Some(def_id) = db::items::resolve_def_id(&state.pool, item_ref).await? else {
        return Ok(None);
    };
    let Some(def) = db::items::def(&state.pool, &def_id).await? else {
        return Ok(None);
    };
    let (row, stacked) = db::items::grant_stacking(&state.pool, char_id, &def_id, qty).await?;
    let text = if stacked {
        event(
            names::EVT_ITEM_STATE,
            &ItemState {
                uid: row.uid.clone(),
                patch: json!({ "qty": row.qty })
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
            },
        )
    } else {
        event(
            names::EVT_ITEM_ADDED,
            &ItemAdded {
                item: item_snapshot(&row, &def),
            },
        )
    };
    Ok(Some((row, def, vec![text])))
}

/// M43e: имя предмета по id/типу (для журнальных строк крафта).
pub async fn item_name(state: &SharedState, item_ref: &str) -> Result<Option<String>, sqlx::Error> {
    let Some(def_id) = db::items::resolve_def_id(&state.pool, item_ref).await? else {
        return Ok(None);
    };
    Ok(db::items::def(&state.pool, &def_id)
        .await?
        .map(|def| def.name))
}

/// Выдать предмет и сразу отправить событие владельцу.
pub async fn give(
    state: &SharedState,
    char_id: &str,
    item_ref: &str,
    qty: i64,
) -> Result<Option<(db::items::ItemRow, db::items::ItemDefRow)>, sqlx::Error> {
    let Some((row, def, events)) = give_events(state, char_id, item_ref, qty).await? else {
        return Ok(None);
    };
    for text in events {
        send(state, char_id, text);
    }
    Ok(Some((row, def)))
}

/// M69: история изготовления инстанса — первый шаг `{kind, actor, at}`.
pub fn craft_history(kind: &str, actor: &str, at_ms: i64) -> serde_json::Value {
    serde_json::json!([{ "kind": kind, "actor": actor, "at": at_ms }])
}

/// M69: выдать крафтовый предмет с историей изготовления — отдельным
/// инстансом (без склейки в стак: у каждого изделия свой мастер/дата) и
/// сразу отправить `evt/item/added` владельцу.
pub async fn give_crafted(
    state: &SharedState,
    char_id: &str,
    item_ref: &str,
    qty: i64,
    history: &serde_json::Value,
) -> Result<Option<(db::items::ItemRow, db::items::ItemDefRow)>, sqlx::Error> {
    let Some(def_id) = db::items::resolve_def_id(&state.pool, item_ref).await? else {
        return Ok(None);
    };
    let Some(def) = db::items::def(&state.pool, &def_id).await? else {
        return Ok(None);
    };
    let row = db::items::insert_crafted(&state.pool, char_id, &def_id, qty.max(1), history).await?;
    let text = event(
        names::EVT_ITEM_ADDED,
        &ItemAdded {
            item: item_snapshot(&row, &def),
        },
    );
    send(state, char_id, text);
    Ok(Some((row, def)))
}

/// Списать `qty` предметов по `id` определения или типу и вернуть
/// события (`evt/item/state|removed`) для адресной отправки.
///
/// `reason` попадает в `evt/item/removed` — клиент выберет глагол
/// журнала («использовали», «потеряли», «уничтожили»). `None` — не
/// хватает (ничего не списано).
pub async fn take_events(
    state: &SharedState,
    char_id: &str,
    item_ref: &str,
    qty: i64,
    reason: ItemRemovalReason,
) -> Result<Option<Vec<String>>, sqlx::Error> {
    let Some(changes) = db::items::consume_by_ref(&state.pool, char_id, item_ref, qty).await?
    else {
        return Ok(None);
    };
    let events = changes
        .into_iter()
        .map(|(uid, left)| match left {
            Some(qty) => event(
                names::EVT_ITEM_STATE,
                &ItemState {
                    uid,
                    patch: json!({ "qty": qty })
                        .as_object()
                        .cloned()
                        .unwrap_or_default(),
                },
            ),
            None => event(names::EVT_ITEM_REMOVED, &ItemRemoved { uid, reason }),
        })
        .collect();
    Ok(Some(events))
}

/// Списать предмет и сразу отправить события владельцу.
pub async fn take(
    state: &SharedState,
    char_id: &str,
    item_ref: &str,
    qty: i64,
    reason: ItemRemovalReason,
) -> Result<bool, sqlx::Error> {
    let Some(events) = take_events(state, char_id, item_ref, qty, reason).await? else {
        return Ok(false);
    };
    for text in events {
        send(state, char_id, text);
    }
    Ok(true)
}
