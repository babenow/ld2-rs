//! M102: кэш рун надетого оружия для авто-приёма и каста.
use crate::db;
use serde_json::Value;

/// M18/F58d (ADR-012 §5): пересобрать кэш рун экипированного оружия
/// в `world` — из raw-сокетов `main_hand` + параметров рун (`stats`:
/// `chance`/`damage`/`cost`/`buff`). Руны без `chance` в авто-приём
/// не участвуют. Вызывается на входе, экипировке, инкрустации/извлечении,
/// касте и из тикера зарядов (charges в кэше должен совпадать с БД).
pub(crate) async fn refresh_char_runes(state: &crate::state::SharedState, char_id: &str) {
    use crate::world::{RuneBuff, RuneBuffEffect, SocketedRune};

    // M24: класс руны (stats.class) — авто-приём только своего класса
    // (нет поля — любой, §11); профиль запрашиваем один раз.
    let char_row = db::characters::get(&state.pool, char_id)
        .await
        .ok()
        .flatten();
    let profile = char_row.as_ref().map(|r| r.profile.clone());
    let energy = char_row.as_ref().map(|r| r.rune_energy).unwrap_or(0);
    let Some(main) = db::items::find_equipped_in_slot(&state.pool, char_id, "main_hand")
        .await
        .ok()
        .flatten()
    else {
        let mut world = state.world.lock().expect("мир");
        world.set_char_runes(char_id, Vec::new());
        return;
    };
    let slots: Vec<Value> = serde_json::from_value(main.sockets.clone()).unwrap_or_default();
    let mut runes: Vec<SocketedRune> = Vec::new();
    for slot in &slots {
        let Some(rune) = slot.get("rune").filter(|r| !r.is_null()) else {
            continue;
        };
        // M104: копии слова в занятых им сокетах не участвуют повторно.
        if rune.get("word_owner").and_then(|v| v.as_bool()) == Some(false) {
            continue;
        }
        let Some(rune_def_id) = slot.get("def_id").and_then(|v| v.as_str()) else {
            continue;
        };
        let Ok(Some(rune_def)) = db::items::def(&state.pool, rune_def_id).await else {
            continue;
        };
        // M24: класс руны — авто-приём только своего класса.
        if let Some(class) = rune_def.stats.get("class").and_then(|v| v.as_str()) {
            if profile.as_deref() != Some(class) {
                continue;
            }
        }
        // Шанс — контент-параметр: без него руна не участвует в
        // авто-приёме (прежние руны продолжают работать кастом).
        let Some(chance) = rune_def.stats.get("chance").and_then(|v| v.as_f64()) else {
            continue;
        };
        if !chance.is_finite() || chance <= 0.0 {
            continue;
        }
        let buff = rune_def
            .stats
            .get("buff")
            .and_then(|b| b.as_object())
            .map(|b| RuneBuff {
                kind: rune_def.id.clone(),
                title: rune_def.name.clone(),
                // M102: несколько эффектов; старый формат param/value — один.
                effects: match b.get("effects").and_then(|e| e.as_array()) {
                    Some(rows) => rows
                        .iter()
                        .filter_map(|e| {
                            Some(RuneBuffEffect {
                                param: e.get("param")?.as_str()?.to_string(),
                                value: e.get("value").and_then(|v| v.as_i64()).unwrap_or(0),
                                pct: e.get("pct").and_then(|v| v.as_bool()).unwrap_or(false),
                            })
                        })
                        .collect(),
                    None => match (
                        b.get("param").and_then(|v| v.as_str()),
                        b.get("value").and_then(|v| v.as_i64()),
                    ) {
                        (Some(param), Some(value)) if value != 0 => vec![RuneBuffEffect {
                            param: param.to_string(),
                            value,
                            pct: b.get("pct").and_then(|v| v.as_bool()).unwrap_or(false),
                        }],
                        _ => Vec::new(),
                    },
                },
                duration_s: b.get("duration_s").and_then(|v| v.as_i64()).unwrap_or(10),
                max_stacks: b.get("max_stacks").and_then(|v| v.as_i64()).unwrap_or(1) as i32,
            })
            .filter(|b| !b.effects.is_empty());
        // M18/F58d: эффект на моба (stats.effect): stun/root/bleed.
        let effect = rune_def
            .stats
            .get("effect")
            .and_then(|e| e.as_object())
            .and_then(|e| {
                let kind = e.get("kind")?.as_str()?.to_string();
                Some(crate::world::RuneEffect {
                    kind,
                    value: e.get("value").and_then(|v| v.as_i64()).unwrap_or(0),
                    duration_s: e.get("duration_s").and_then(|v| v.as_i64()).unwrap_or(5),
                    period_s: e
                        .get("period_s")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(1)
                        .max(1),
                })
            });
        runes.push(SocketedRune {
            staff_uid: main.uid.clone(),
            socket_index: slot.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
            def_id: rune_def.id.clone(),
            spell: rune
                .get("spell")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            chance,
            damage: rune_def
                .stats
                .get("damage")
                .and_then(|v| v.as_i64())
                .unwrap_or(0),
            cost: crate::systems::rune_energy_cost(&rune_def.stats),
            buff,
            effect,
        });
    }
    let mut world = state.world.lock().expect("мир");
    world.set_char_runes(char_id, runes);
    world.set_char_energy(char_id, energy);
}
