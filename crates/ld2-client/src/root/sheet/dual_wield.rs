//! M98: второе одноручное оружие в левой руке («Парное оружие»).
//! Сервер — истина (§7); здесь — подсказки drag&drop и пункты меню.

use super::*;
use ld2_core::domain;

/// Одноручное оружие можно надеть в левую руку при навыке
/// «Парное оружие» (сервер решает окончательно, §7).
pub(crate) fn can_offhand(item: &ItemSnapshot, ch: &CharacterState) -> bool {
    item.item_type == domain::ITEM_WEAPON
        && item.hands.unwrap_or(1) < 2
        && ch
            .skills
            .iter()
            .any(|s| s.id == domain::SKILL_DUAL_WIELD && s.rank > 0)
}

/// Зона левой руки принимает второе оружие при навыке (drag&drop).
pub(crate) fn drop_allows(root: &Root, uid: &str, zone: &str) -> bool {
    zone == domain::SLOT_OFF_HAND
        && root.store.snapshot.as_ref().is_some_and(|snap| {
            snap.char
                .inventory
                .iter()
                .find(|item| item.uid == uid)
                .is_some_and(|item| can_offhand(item, &snap.char))
        })
}

/// Пункт «Надеть в левую руку» (None — навыка нет или уже надет).
pub(crate) fn equip_offhand_menu(
    cx: &mut Context<'_, Root>,
    lang: Lang,
    item: &ItemSnapshot,
    ch: &CharacterState,
) -> Option<MenuItem> {
    let equipped = ch.equip.values().flatten().any(|u| u == &item.uid);
    if equipped || !can_offhand(item, ch) {
        return None;
    }
    let uid = item.uid.clone();
    Some(menu_item(
        cx,
        t(lang, Key::MenuEquipOffhand),
        move |this, _cx| {
            let cmd = ItemEquip {
                item_uid: uid.clone(),
                slot: domain::SLOT_OFF_HAND.to_string(),
            };
            this.send_cmd(&cmd, Act::Equip);
        },
    ))
}

/// M18: пункт «Инкрустация» (общий для рюкзака и экипировки).
pub(crate) fn socketing_menu(
    cx: &mut Context<'_, Root>,
    lang: Lang,
    item: &ItemSnapshot,
) -> Option<MenuItem> {
    if !item.sockets.as_ref().is_some_and(|s| !s.is_empty()) {
        return None;
    }
    let uid = item.uid.clone();
    Some(menu_item(
        cx,
        t(lang, Key::BtnSocketing),
        move |this, _cx| {
            this.store.item_detail = None;
            this.store.close_upgrade();
            this.upgrade_progress = None;
            this.store.open_socketing(uid.clone());
            this.open_popup(PopupKind::Socketing);
        },
    ))
}
