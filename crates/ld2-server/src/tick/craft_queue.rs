//! M43: серверная очередь крафта — старт, прогресс, крит и возврат.

use serde::Serialize;
use serde_json::Value;
use tracing::warn;

use crate::db;
use crate::state::SharedState;
use crate::world::CraftQueue;

use super::jobs::{profession_xp_step, quest_craft_progress};

/// Списать входы одного крафта; `Ok(None)` — не хватает материалов.
/// Второй элемент — события рюкзака для адресной отправки после ack.
pub(super) async fn consume_inputs(
    state: &SharedState,
    char_id: &str,
    recipe: &db::craft::RecipeRow,
) -> Result<Option<(Value, Vec<String>)>, sqlx::Error> {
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
    let mut events = Vec::new();
    for input in &list {
        let need = input["qty"].as_i64().unwrap_or(1);
        if need <= 0 {
            continue;
        }
        let key = input["id"]
            .as_str()
            .or_else(|| input["type"].as_str())
            .unwrap_or_default();
        if key.is_empty() {
            continue;
        }
        // M43e: списание готовит `evt/item/state|removed`, поэтому
        // окно крафта видит остаток материалов в реальном времени.
        let Some(taken) = crate::inventory::take_events(
            state,
            char_id,
            key,
            need,
            ld2_protocol::evt::ItemRemovalReason::Consumed,
        )
        .await?
        else {
            return Ok(None);
        };
        events.extend(taken);
    }
    Ok(Some((inputs, events)))
}

/// Вернуть входы текущего крафта в рюкзак; возвращает события рюкзака.
pub(super) async fn refund_inputs(
    state: &SharedState,
    char_id: &str,
    inputs: &Value,
) -> Result<Vec<String>, sqlx::Error> {
    let mut events = Vec::new();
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
        // M43e: возврат — тоже изменение рюкзака, с журналом.
        match crate::inventory::give_events(state, char_id, key, qty).await? {
            Some((_row, _def, evs)) => events.extend(evs),
            None => warn!("крафт-очередь (возврат): нет предмета {key}"),
        }
    }
    Ok(events)
}

fn event<T: Serialize>(ty: &str, payload: &T) -> String {
    crate::session::event_text(ty, None, serde_json::to_value(payload).unwrap_or_default())
}

/// Начать текущий крафт очереди: списать входы, посчитать время/крит,
/// записать возврат в БД. Возвращает события: списание материалов и
/// `evt/craft/started` последним.
pub(crate) async fn begin_queue(
    state: &SharedState,
    char_id: &str,
    recipe: &db::craft::RecipeRow,
    total: u32,
    done: u32,
) -> Result<Vec<String>, String> {
    let Some((refund, mut events)) = consume_inputs(state, char_id, recipe)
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
    let artifacts = crate::session::craft::QualityArtifacts::load(&state.pool, char_id).await;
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
    let success_chance = crate::systems::craft_success_chance(
        cfg,
        recipe.required_level.max(1) as u32,
        u32::try_from(level.max(0)).unwrap_or(0),
    );
    let (success, crit_at_ms, quality) = {
        let mut world = state.world.lock().expect("мир");
        let success = world.roll01() < success_chance;
        let chance = crate::systems::quality_chance(
            cfg,
            target,
            recipe.rank,
            artifacts.for_profession(&recipe.profession),
        );
        let crit = success && target > 0 && world.roll01() < chance;
        let at = crit.then(|| now + (world.roll01() * duration_ms as f64) as i64);
        (success, at, target)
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
        success,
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
    events.push(event(
        ld2_protocol::names::EVT_CRAFT_STARTED,
        &ld2_protocol::evt::CraftStarted {
            recipe_id: recipe.id.clone(),
            started_ms: now,
            finishes_ms: now + duration_ms,
            index: done + 1,
            total,
            quality: target,
        },
    ));
    Ok(events)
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
    // M43e: сначала бросок успеха (как добыча), затем качество.
    // Перекрафту для выхода нужен ещё и крит.
    let success = queue.success && (!recipe.destroy_on_fail || queue.gold);
    let output_type = if queue.gold {
        recipe
            .crit_output
            .clone()
            .unwrap_or_else(|| recipe.output_type.clone())
    } else {
        recipe.output_type.clone()
    };
    let mut made = Vec::new();
    let mut made_name = None;
    if success {
        // M69: у экипируемого изделия — история мастера (ник + дата);
        // материалы и расходники копятся в стаки без истории.
        let equippable = db::items::def(&state.pool, &output_type)
            .await
            .ok()
            .flatten()
            .filter(|def| def.slot.is_some());
        let granted = if equippable.is_some() {
            let actor = db::characters::get(&state.pool, char_id)
                .await
                .ok()
                .flatten()
                .map(|row| row.name)
                .unwrap_or_default();
            let history =
                crate::inventory::craft_history(craft_kind(&recipe), &actor, crate::time::now_ms());
            crate::inventory::give_crafted(state, char_id, &output_type, 1, &history).await
        } else {
            crate::inventory::give(state, char_id, &output_type, 1).await
        };
        match granted {
            Ok(Some((row, def))) => {
                made.push(serde_json::json!({ "uid": row.uid, "qty": 1 }));
                made_name = Some(def.name);
            }
            Ok(None) => warn!("крафт-очередь: нет предмета {output_type}"),
            Err(e) => warn!("крафт-очередь (выдача): {e}"),
        }
    }
    // M94: крит алхимии — вторая порция, если в рюкзаке есть ещё колба.
    if success && queue.gold && is_alchemy_crit_recipe(&recipe) && !made.is_empty() {
        if let Some(uid) = crit_second_portion(state, char_id, &recipe, &output_type).await {
            made.push(serde_json::json!({ "uid": uid, "qty": 1 }));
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
    // M99-fix: очистка активных входов — ДО события результата. Иначе
    // resync сразу после него (или вход в мир) видит активные входы и
    // возвращает материалы уже завершённого крафта (refund_on_login).
    let _ = db::craft::clear_active(&state.pool, char_id).await;
    send(
        state,
        char_id,
        event(ld2_protocol::names::EVT_CRAFT_RESULT, &result),
    );
    if let Some(name) = made_name {
        announce_craft(state, char_id, &recipe, &name).await;
    } else {
        let name = crate::inventory::item_name(state, &output_type)
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| output_type.clone());
        announce_craft_failure(state, char_id, &recipe, &name).await;
    }
    // M43e: провал даёт часть опыта (`fail_xp_ratio`), успех — полный.
    let xp_gain = if success {
        i64::from(recipe.xp_profession)
    } else {
        (f64::from(recipe.xp_profession) * state.config.gameplay.professions.fail_xp_ratio).round()
            as i64
    };
    if xp_gain > 0 {
        if let Some(text) = profession_xp_step(state, char_id, &recipe.id, xp_gain).await {
            send(state, char_id, text);
        }
    }
    // M43e: прогресс целей `craft <recipe>` после успешного предмета.
    if success {
        for (addr, text) in quest_craft_progress(state, char_id, &recipe.id, 1).await {
            send(state, &addr, text);
        }
    }
    let next = queue.done + 1;
    if next < queue.total {
        match begin_queue(state, char_id, &recipe, queue.total, next).await {
            Ok(events) => {
                for text in events {
                    send(state, char_id, text);
                }
            }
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
                        &ld2_protocol::evt::CraftQueueCleared {
                            reason,
                            item_name: None,
                        },
                    ),
                );
            }
        }
    }
}

/// Отменить очередь и вернуть текущие входы (уход/урон/выход/кнопка).
/// Возвращает события возврата и `evt/craft/queue_cleared` последним;
/// адресат решает вызывающий.
pub(crate) async fn cancel_queue(
    state: &SharedState,
    char_id: &str,
    reason: &str,
) -> Option<Vec<String>> {
    let queue = {
        let mut world = state.world.lock().expect("мир");
        world.take_craft_queue(char_id)
    };
    let queue = queue?;
    // M60: имя изделия — для строки журнала об отмене.
    let item_name = db::craft::output_name(&state.pool, &queue.recipe_id)
        .await
        .ok()
        .flatten();
    let mut events = match refund_inputs(state, char_id, &queue.refund).await {
        Ok(events) => events,
        Err(e) => {
            warn!("крафт-очередь (возврат {char_id}): {e}");
            Vec::new()
        }
    };
    let _ = db::craft::clear_active(&state.pool, char_id).await;
    events.push(event(
        ld2_protocol::names::EVT_CRAFT_QUEUE_CLEARED,
        &ld2_protocol::evt::CraftQueueCleared {
            reason: reason.to_string(),
            item_name: item_name.clone(),
        },
    ));
    Some(events)
}

/// Возврат активных крафтов при старте сервера (рестарт).
/// M68: вернуть материалы крафта, прерванного падением сервера, — при входе
/// персонажа в мир. Очередь, живущую в памяти этого экземпляра, не трогаем:
/// иначе старт второго сервера на общей БД вернул бы чужие материалы.
pub(crate) async fn refund_on_login(state: &SharedState, char_id: &str) {
    if state
        .world
        .lock()
        .expect("мир")
        .craft_queue_of(char_id)
        .is_some()
    {
        return;
    }
    let Ok(Some(inputs)) = db::craft::active_inputs(&state.pool, char_id).await else {
        return;
    };
    if let Err(e) = refund_inputs(state, char_id, &inputs).await {
        warn!("крафт-очередь (возврат при входе {char_id}): {e}");
        return;
    }
    if let Err(e) = db::craft::clear_active(&state.pool, char_id).await {
        warn!("крафт-очередь (очистка при входе {char_id}): {e}");
    }
}

fn send(state: &SharedState, char_id: &str, text: String) {
    if text.is_empty() {
        return;
    }
    let world = state.world.lock().expect("мир");
    world.send_to_char(char_id, text);
}

/// M43e: громкая строка «[имя] выковал медный меч» — всем онлайн.
/// Глагол зависит от станции, окончание — от пола персонажа.
fn craft_verb(recipe: &db::craft::RecipeRow) -> (&'static str, &'static str) {
    match recipe.station.as_deref() {
        Some("smelter") => ("выплавил", "выплавили"),
        Some("anvil") => ("выковал", "выковали"),
        _ => ("создал", "создали"),
    }
}

/// M69: вид работы для истории изготовления (станция).
fn craft_kind(recipe: &db::craft::RecipeRow) -> &'static str {
    match recipe.station.as_deref() {
        Some("smelter") => "smelter",
        Some("anvil") => "anvil",
        _ => "other",
    }
}

fn craft_verb_inf(recipe: &db::craft::RecipeRow) -> &'static str {
    match recipe.station.as_deref() {
        Some("smelter") => "выплавить",
        Some("anvil") => "выковать",
        _ => "создать",
    }
}

/// M94: крит алхимического напитка с колбой (без ветки качества).
pub(super) fn is_alchemy_crit_recipe(recipe: &db::craft::RecipeRow) -> bool {
    recipe.profession == "alchemist" && recipe.quality_target.is_none()
}

/// M94: критический успех наливает вторую порцию, если в рюкзаке есть
/// ещё колба; без лишней колбы крит даёт одну порцию. → uid напитка.
pub(super) async fn crit_second_portion(
    state: &SharedState,
    char_id: &str,
    recipe: &db::craft::RecipeRow,
    output_type: &str,
) -> Option<String> {
    let flask = recipe
        .inputs
        .as_array()
        .into_iter()
        .flatten()
        .find(|input| input["type"].as_str() == Some("flask"))
        .and_then(|input| input["id"].as_str())?;
    match crate::inventory::take_events(
        state,
        char_id,
        flask,
        1,
        ld2_protocol::evt::ItemRemovalReason::Consumed,
    )
    .await
    {
        Ok(Some(events)) => {
            for text in events {
                send(state, char_id, text);
            }
            match crate::inventory::give(state, char_id, output_type, 1).await {
                Ok(Some((row, _def))) => Some(row.uid),
                Ok(None) => {
                    warn!("крафт-очередь: нет предмета {output_type}");
                    None
                }
                Err(e) => {
                    warn!("крафт-очередь (крит, выдача): {e}");
                    None
                }
            }
        }
        Ok(None) => None,
        Err(e) => {
            warn!("крафт-очередь (крит, колба): {e}");
            None
        }
    }
}

/// M12.6/M94: завершить готовый крафт-джоб — выдача (двойная при
/// крите алхимии), результат, опыт профессии, квесты и журнал.
/// → адресные события для отправки владельцу.
pub(super) async fn finish_job(
    state: &SharedState,
    char_id: &str,
    recipe: &db::craft::RecipeRow,
    total_qty: i64,
    xp: i64,
    skill_ok: bool,
    crafted: bool,
) -> Vec<(String, String)> {
    let success = skill_ok && (!recipe.destroy_on_fail || crafted);
    let output_type = if crafted && recipe.crit_output.is_some() {
        recipe
            .crit_output
            .clone()
            .unwrap_or_else(|| recipe.output_type.clone())
    } else {
        recipe.output_type.clone()
    };
    let mut made = Vec::new();
    let mut made_name = None;
    if success {
        match crate::inventory::give(state, char_id, &output_type, total_qty).await {
            Ok(Some((row, def))) => {
                made_name = Some(def.name);
                made.push(serde_json::json!({ "uid": row.uid, "qty": total_qty }));
            }
            Ok(None) => warn!("крафт: нет предмета {output_type}"),
            Err(e) => warn!("крафт (выдача {char_id}): {e}"),
        }
        // M94: крит алхимии — вторая порция, если в рюкзаке есть ещё колба.
        if crafted
            && recipe.crit_output.is_some()
            && is_alchemy_crit_recipe(recipe)
            && !made.is_empty()
        {
            if let Some(uid) = crit_second_portion(state, char_id, recipe, &output_type).await {
                made.push(serde_json::json!({ "uid": uid, "qty": 1 }));
            }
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
    let mut events = vec![(
        char_id.to_string(),
        event(ld2_protocol::names::EVT_CRAFT_RESULT, &result),
    )];
    // M43e: провал даёт часть опыта (`fail_xp_ratio`), успех — полный.
    // M94: успех начисляется по порциям (каждая — не больше одного
    // уровня), иначе партия из двух зелий теряла бы опыт после потолка.
    if success {
        let units = total_qty.max(1);
        let per = (xp / units).max(1);
        for _ in 0..units {
            if let Some(text) = profession_xp_step(state, char_id, &recipe.id, per).await {
                events.push((char_id.to_string(), text));
            }
        }
    } else {
        let xp_gain = (xp as f64 * state.config.gameplay.professions.fail_xp_ratio).round() as i64;
        if xp_gain > 0 {
            if let Some(text) = profession_xp_step(state, char_id, &recipe.id, xp_gain).await {
                events.push((char_id.to_string(), text));
            }
        }
    }
    if success {
        events.extend(quest_craft_progress(state, char_id, &recipe.id, total_qty).await);
    }
    if success {
        if let Some(name) = made_name {
            announce_craft(state, char_id, recipe, &name).await;
        }
    } else {
        let name = crate::inventory::item_name(state, &output_type)
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| output_type.clone());
        announce_craft_failure(state, char_id, recipe, &name).await;
    }
    events
}

pub(crate) async fn announce_craft(
    state: &SharedState,
    char_id: &str,
    recipe: &db::craft::RecipeRow,
    item_name: &str,
) {
    let (name, gender) = match db::characters::get(&state.pool, char_id).await {
        Ok(Some(row)) => (row.name, row.gender),
        Ok(None) => return,
        Err(e) => {
            warn!("крафт (имя для журнала {char_id}): {e}");
            return;
        }
    };
    let (verb, self_verb) = craft_verb(recipe);
    let item_name = item_name.to_lowercase();
    let world = state.world.lock().expect("мир");
    // Себе — «Вы выковали …», остальным — «[имя] выковал …».
    crate::journal::to_char(&world, char_id, format!("Вы {self_verb} {item_name}"));
    let verb = if gender == "female" {
        format!("{verb}а")
    } else {
        verb.to_string()
    };
    let text = format!("{name} {verb} {item_name}");
    crate::journal::broadcast(&world, char_id, text, false, &[char_id]);
}

/// M43e: провал крафта — себе «Вам не удалось выковать …», остальным
/// «У [имя] не получилось выковать …».
pub(crate) async fn announce_craft_failure(
    state: &SharedState,
    char_id: &str,
    recipe: &db::craft::RecipeRow,
    item_name: &str,
) {
    let name = match db::characters::get(&state.pool, char_id).await {
        Ok(Some(row)) => row.name,
        Ok(None) => return,
        Err(e) => {
            warn!("крафт (имя для провала {char_id}): {e}");
            return;
        }
    };
    let verb = craft_verb_inf(recipe);
    let item_name = item_name.to_lowercase();
    let world = state.world.lock().expect("мир");
    crate::journal::to_char(
        &world,
        char_id,
        format!("Вам не удалось {verb} {item_name}"),
    );
    crate::journal::broadcast(
        &world,
        char_id,
        format!("У {name} не получилось {verb} {item_name}"),
        false,
        &[char_id],
    );
}
