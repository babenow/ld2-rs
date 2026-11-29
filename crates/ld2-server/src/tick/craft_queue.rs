//! M43: серверная очередь крафта — старт, прогресс, крит и возврат.

use serde::Serialize;
use serde_json::Value;
use tracing::warn;

use crate::db;
use crate::state::SharedState;
use crate::world::CraftQueue;

use super::jobs::{profession_xp_step, quest_craft_progress};

/// Списать входы одного крафта; `Ok(None)` — не хватает материалов.
pub(super) async fn consume_inputs(
    state: &SharedState,
    char_id: &str,
    recipe: &db::craft::RecipeRow,
) -> Result<Option<Value>, sqlx::Error> {
    let inputs = recipe.inputs.clone();
    let list = inputs.as_array().cloned().unwrap_or_default();
    for input in &list {
        let need = input["qty"].as_i64().unwrap_or(1);
        if need <= 0 {
            continue;
        }
        let def_id = input["id"].as_str();
        let item_type = input["type"].as_str().unwrap_or_default();
        let have = if let Some(id) = def_id {
            db::items::count_by_def(&state.pool, char_id, id).await?
        } else {
            db::items::count_by_type(&state.pool, char_id, item_type).await?
        };
        if have < need {
            return Ok(None);
        }
    }
    for input in &list {
        let need = input["qty"].as_i64().unwrap_or(1);
        if need <= 0 {
            continue;
        }
        let def_id = input["id"].as_str();
        let item_type = input["type"].as_str().unwrap_or_default();
        let ok = if let Some(id) = def_id {
            db::items::consume_by_def(&state.pool, char_id, id, need)
                .await?
                .is_some()
        } else {
            db::items::consume_by_type(&state.pool, char_id, item_type, need).await?
        };
        if !ok {
            return Ok(None);
        }
    }
    Ok(Some(inputs))
}

/// Вернуть входы текущего крафта в рюкзак.
pub(super) async fn refund_inputs(
    state: &SharedState,
    char_id: &str,
    inputs: &Value,
) -> Result<(), sqlx::Error> {
    for input in inputs.as_array().into_iter().flatten() {
        let qty = input["qty"].as_i64().unwrap_or(1).max(0);
        if qty == 0 {
            continue;
        }
        let key = input["id"]
            .as_str()
            .or_else(|| input["type"].as_str())
            .unwrap_or_default();
        if key.is_empty() {
            continue;
        }
        let _ = db::items::insert_by_type(&state.pool, char_id, key, qty).await?;
    }
    Ok(())
}

fn event<T: Serialize>(ty: &str, payload: &T) -> String {
    crate::session::event_text(ty, None, serde_json::to_value(payload).unwrap_or_default())
}

/// Начать текущий крафт очереди: списать входы, посчитать время/крит,
/// записать возврат в БД и отдать текст `evt/craft/started`.
pub(crate) async fn begin_queue(
    state: &SharedState,
    char_id: &str,
    recipe: &db::craft::RecipeRow,
    total: u32,
    done: u32,
) -> Result<String, String> {
    let Some(refund) = consume_inputs(state, char_id, recipe)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Err("ingredients".into());
    };
    let learned = db::professions::learned(&state.pool, char_id)
        .await
        .map_err(|e| e.to_string())?;
    let level = learned
        .iter()
        .find(|(id, _, _, _)| *id == recipe.profession)
        .map(|(_, _, _rank, level)| *level)
        .unwrap_or(0);
    let palenta = db::items::has_equipped_def(&state.pool, char_id, "artifact_palenta")
        .await
        .unwrap_or(false);
    let target = recipe
        .quality_target
        .and_then(|q| u8::try_from(q).ok())
        .filter(|q| *q > 0)
        .or_else(|| recipe.crit_output.as_ref().map(|_| 1))
        .unwrap_or(0);
    let cfg = &state.config.gameplay.crafting;
    let duration_ms = crate::systems::craft_time_ms(
        recipe.time_s,
        recipe.rank,
        u32::try_from(level.max(0)).unwrap_or(0),
        cfg.time_scale,
    );
    let now = crate::time::now_ms();
    let (crit_at_ms, quality) = {
        let mut world = state.world.lock().expect("мир");
        let chance = crate::systems::quality_chance(cfg, target, recipe.rank, palenta);
        let crit = target > 0 && world.roll01() < chance;
        let at = crit.then(|| now + (world.roll01() * duration_ms as f64) as i64);
        (at, target)
    };
    let queue = CraftQueue {
        recipe_id: recipe.id.clone(),
        station: recipe.station.clone(),
        total,
        done,
        started_ms: now,
        finishes_ms: now + duration_ms,
        duration_ms,
        crit_at_ms,
        quality,
        gold: false,
        refund: refund.clone(),
    };
    if let Err(e) = db::craft::set_active_inputs(&state.pool, char_id, &refund).await {
        warn!("крафт-очередь (возврат): {e}");
        return Err("internal".into());
    }
    {
        let mut world = state.world.lock().expect("мир");
        world.set_craft_queue(char_id, queue.clone());
    }
    Ok(event(
        ld2_protocol::names::EVT_CRAFT_STARTED,
        &ld2_protocol::evt::CraftStarted {
            recipe_id: recipe.id.clone(),
            started_ms: now,
            finishes_ms: now + duration_ms,
            index: done + 1,
            total,
            quality: target,
        },
    ))
}

/// Шаг очереди: крит/завершение; вызывается каждый тик.
pub(crate) async fn craft_queue_step(state: &SharedState) {
    let now = crate::time::now_ms();
    let mut crits = Vec::new();
    let mut finished = Vec::new();
    {
        let mut world = state.world.lock().expect("мир");
        let ids: Vec<String> = world.craft_queues.keys().cloned().collect();
        for char_id in ids {
            let Some(queue) = world.craft_queue_mut(&char_id) else {
                continue;
            };
            if !queue.gold {
                if let Some(at) = queue.crit_at_ms {
                    if now >= at {
                        queue.gold = true;
                        queue.started_ms = at;
                        queue.finishes_ms = at + queue.duration_ms;
                        queue.crit_at_ms = None;
                        crits.push((char_id.clone(), queue.clone()));
                    }
                }
            }
            if now >= queue.finishes_ms {
                if let Some(queue) = world.take_craft_queue(&char_id) {
                    finished.push((char_id, queue));
                }
            }
        }
    }
    for (char_id, queue) in crits {
        let text = event(
            ld2_protocol::names::EVT_CRAFT_CRIT,
            &ld2_protocol::evt::CraftCrit {
                recipe_id: queue.recipe_id,
                quality: queue.quality,
                started_ms: queue.started_ms,
                finishes_ms: queue.finishes_ms,
            },
        );
        send(state, &char_id, text);
    }
    for (char_id, queue) in finished {
        finish_one(state, &char_id, queue).await;
    }
}

async fn finish_one(state: &SharedState, char_id: &str, queue: CraftQueue) {
    let Ok(Some(recipe)) = db::craft::recipe(&state.pool, &queue.recipe_id).await else {
        warn!("крафт-очередь: рецепт {} пропал", queue.recipe_id);
        let _ = db::craft::clear_active(&state.pool, char_id).await;
        return;
    };
    let success = if recipe.destroy_on_fail {
        queue.gold
    } else {
        true
    };
    let output_type = if queue.gold {
        recipe
            .crit_output
            .clone()
            .unwrap_or_else(|| recipe.output_type.clone())
    } else {
        recipe.output_type.clone()
    };
    let mut made = Vec::new();
    if success {
        match db::items::insert_by_type(&state.pool, char_id, &output_type, 1).await {
            Ok(Some(row)) => made.push(serde_json::json!({ "uid": row.uid, "qty": 1 })),
            Ok(None) => warn!("крафт-очередь: нет предмета {output_type}"),
            Err(e) => warn!("крафт-очередь (выдача): {e}"),
        }
    }
    let result = ld2_protocol::evt::CraftResult {
        recipe_id: recipe.id.clone(),
        ok: success,
        made: made
            .iter()
            .filter_map(|m| {
                Some(ld2_protocol::evt::MadeItem {
                    uid: m["uid"].as_str()?.to_string(),
                    qty: m["qty"].as_i64()?,
                })
            })
            .collect(),
        consumed: if success {
            Vec::new()
        } else {
            recipe.inputs.as_array().cloned().unwrap_or_default()
        },
        extra: Default::default(),
    };
    send(
        state,
        char_id,
        event(ld2_protocol::names::EVT_CRAFT_RESULT, &result),
    );
    if success && recipe.xp_profession > 0 {
        if let Some(text) =
            profession_xp_step(state, char_id, &recipe.id, i64::from(recipe.xp_profession)).await
        {
            send(state, char_id, text);
        }
    }
    // M43e: прогресс целей `craft <recipe>` после успешного предмета.
    if success {
        for (addr, text) in quest_craft_progress(state, char_id, &recipe.id, 1).await {
            send(state, &addr, text);
        }
    }
    let _ = db::craft::clear_active(&state.pool, char_id).await;
    let next = queue.done + 1;
    if next < queue.total {
        match begin_queue(state, char_id, &recipe, queue.total, next).await {
            Ok(text) => send(state, char_id, text),
            Err(reason) => {
                let _ = db::craft::clear_active(&state.pool, char_id).await;
                let reason = if reason == "ingredients" {
                    "ingredients".to_string()
                } else {
                    "internal".to_string()
                };
                send(
                    state,
                    char_id,
                    event(
                        ld2_protocol::names::EVT_CRAFT_QUEUE_CLEARED,
                        &ld2_protocol::evt::CraftQueueCleared { reason },
                    ),
                );
            }
        }
    }
}

/// Отменить очередь и вернуть текущие входы (уход/урон/выход/кнопка).
/// Возвращает текст `evt/craft/queue_cleared`; адресат решает вызывающий.
pub(crate) async fn cancel_queue(
    state: &SharedState,
    char_id: &str,
    reason: &str,
) -> Option<String> {
    let queue = {
        let mut world = state.world.lock().expect("мир");
        world.take_craft_queue(char_id)
    };
    let queue = queue?;
    if let Err(e) = refund_inputs(state, char_id, &queue.refund).await {
        warn!("крафт-очередь (возврат {char_id}): {e}");
    }
    let _ = db::craft::clear_active(&state.pool, char_id).await;
    Some(event(
        ld2_protocol::names::EVT_CRAFT_QUEUE_CLEARED,
        &ld2_protocol::evt::CraftQueueCleared {
            reason: reason.to_string(),
        },
    ))
}

/// Возврат активных крафтов при старте сервера (рестарт).
pub(crate) async fn refund_on_start(state: &SharedState) {
    let rows = match db::craft::all_active(&state.pool).await {
        Ok(rows) => rows,
        Err(e) => {
            warn!("крафт-очередь (старт): {e}");
            return;
        }
    };
    for (char_id, inputs) in rows {
        if let Err(e) = refund_inputs(state, &char_id, &inputs).await {
            warn!("крафт-очередь (возврат при старте {char_id}): {e}");
        }
        if let Err(e) = db::craft::clear_active(&state.pool, &char_id).await {
            warn!("крафт-очередь (очистка при старте {char_id}): {e}");
        }
    }
}

fn send(state: &SharedState, char_id: &str, text: String) {
    if text.is_empty() {
        return;
    }
    let world = state.world.lock().expect("мир");
    world.send_to_char(char_id, text);
}
