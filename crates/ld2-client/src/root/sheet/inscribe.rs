//! M104/RF0e: правила инкрустации и рунных слов (вынесено из widgets).

use super::*;
use ld2_core::domain;

/// M18/F32: типы целей инкрустации — руна идёт только в оружие
/// (`weapon`/`staff`), самоцвет (`gem`) — только в броню (`armor`).
/// Общая для окна «Куда инкрустировать…» и окна сокетов; сервер
/// M18/F58f (баг «инкрустация через меню камня»): первый свободный
/// слот, который **принимает** тип вставки по `accepts` (ADR-012:
/// самоцвет — только в gem-слот, руна — в рунный). У старого сервера
/// поля нет — прежнее поведение: первый свободный (§11).
pub(crate) fn first_compatible_socket(
    sockets: &[ld2_protocol::types::Socket],
    insert_type: &str,
) -> Option<usize> {
    let want = if insert_type == domain::ITEM_RUNE_WORD {
        domain::ITEM_RUNE
    } else {
        insert_type
    };
    sockets.iter().position(|s| {
        s.rune.is_none()
            && match s.accepts.as_deref() {
                Some(accepts) => accepts == want,
                None => true,
            }
    })
}

/// M18/F58f: дубликаты рун не стакаются (указание заказчика) — есть
/// ли в сокетах предмета руна с таким именем (сервер откажет
/// `E_DUPLICATE_RUNE`, §9; фильтр списка — чтобы не предлагать).
pub(crate) fn rune_already_inserted<'a>(
    name: &str,
    sockets: impl IntoIterator<Item = &'a ld2_protocol::types::Socket>,
) -> bool {
    sockets
        .into_iter()
        .filter_map(|s| s.rune.as_ref())
        .any(|r| r.name == name)
}

/// проверяет то же правило (`socket.insert`, истина §7).
pub(crate) fn inscribe_target_allowed(insert_type: &str, target_type: &str) -> bool {
    match insert_type {
        domain::ITEM_GEM => target_type == domain::ITEM_ARMOR,
        domain::ITEM_RUNE | domain::ITEM_RUNE_WORD => matches!(
            target_type,
            domain::ITEM_WEAPON | domain::ITEM_STAFF | domain::ITEM_WAND
        ),
        _ => false,
    }
}

/// M18/F58 (ADR-012): можно ли вставить `insert_type` в предмет — есть
/// ли **свободный** слот, который его принимает (по `accepts` самого
/// слота). Отсюда самоцветы в оружие и отказ «руна в гемный слот».
///
/// У старого сервера поля `accepts` нет → прежнее правило по типу
/// предмета (`inscribe_target_allowed`), §11 — клиент фолбэчит.
pub(crate) fn inscribe_target_possible(insert_type: &str, item: &ItemSnapshot) -> bool {
    if !matches!(
        insert_type,
        domain::ITEM_RUNE | domain::ITEM_RUNE_WORD | domain::ITEM_GEM
    ) {
        return false;
    }
    if insert_type == domain::ITEM_RUNE_WORD && free_rune_sockets(item) < 2 {
        return false;
    }
    item.sockets.iter().flatten().any(|socket| {
        if socket.rune.is_some() {
            return false; // слот занят
        }
        match socket.accepts.as_deref() {
            Some(accepts) => accepts == insert_type,
            // Старый сервер: фолбэк — прежнее правило по типу предмета.
            None => inscribe_target_allowed(insert_type, item.item_type.as_str()),
        }
    })
}

/// M104: сколько ещё рун (слово — несколько слотов) влезет в предмет.
pub(crate) fn free_rune_sockets(item: &ItemSnapshot) -> usize {
    item.sockets
        .iter()
        .flatten()
        .filter(|socket| {
            socket.rune.is_none()
                && match socket.accepts.as_deref() {
                    Some(accepts) => accepts == domain::ITEM_RUNE,
                    None => true,
                }
        })
        .count()
}
