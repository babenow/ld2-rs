//! M104/RF0e: рунные слова — занятие сокетов и JSON вставки.

use serde_json::{json, Value};

use super::rules::{rune_slots, socket_accepts};
use crate::consts::ITEM_TYPE_RUNE;
use crate::db::items::ItemDefRow;

/// Свободные рунные сокеты предмета (для слова нужно 2–3).
pub(super) fn free_rune_indices(def: &ItemDefRow, sockets: &[Value]) -> Vec<usize> {
    sockets
        .iter()
        .enumerate()
        .filter(|(i, s)| {
            s.get("rune").is_none_or(|r| r.is_null())
                && socket_accepts(s, *i as u32, rune_slots(def)) == ITEM_TYPE_RUNE
        })
        .map(|(i, _)| i)
        .collect()
}

/// JSON руны/слова в сокете: `owner` — первая копия слова.
pub(super) fn rune_payload(def: &ItemDefRow, is_word: bool, owner: bool) -> Value {
    let cost = crate::systems::rune_energy_cost(&def.stats);
    let spell = def
        .stats
        .get("spell")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let damage = def.stats.get("damage").and_then(|v| v.as_i64());
    let glyph = def
        .stats
        .get("glyph")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let mut rune = json!({
        "name": def.name,
        "spell": spell,
        "charges": 0,
        "max": 0,
        "cost": cost,
        "damage": damage,
    });
    if let Some(g) = &glyph {
        rune["glyph"] = json!(g);
    }
    if let Some(class) = def.stats.get("class").and_then(|v| v.as_str()) {
        rune["class"] = json!(class);
    }
    rune["rarity"] = json!(def.rarity);
    if is_word {
        rune["word_owner"] = json!(owner);
    }
    let detail = crate::systems::slot_detail_lines(&def.item_type, &def.stats);
    if !detail.is_empty() {
        rune["detail"] = json!(detail);
    }
    rune
}
