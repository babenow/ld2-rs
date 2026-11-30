//! Квестовый прогресс тиков (ФР-12, M43e). Вынесено из jobs.rs
//! (бюджет RF0e): цели `kill`/`craft` продвигаются тиками, выполненные
//! → `evt/quest/progress`/`evt/quest/updated`.

use ld2_protocol::names;
use tracing::warn;

use crate::state::SharedState;

/// Прогресс квестов типа `kill <target>` для убийцы (ФР-12): цели
/// продвигаются, выполненные → `evt/quest/progress`/`evt/quest/updated`.
pub(crate) async fn quest_kill_progress(
    state: &SharedState,
    char_id: &str,
    target: &str,
) -> Vec<(String, String)> {
    let defs = match crate::db::quests::defs(&state.pool).await {
        Ok(defs) => defs,
        Err(e) => {
            warn!("квесты (defs): {e}");
            return Vec::new();
        }
    };
    let progress = match crate::db::quests::progress(&state.pool, char_id).await {
        Ok(rows) => rows,
        Err(e) => {
            warn!("квесты (прогресс {char_id}): {e}");
            return Vec::new();
        }
    };
    let mut events = Vec::new();
    for def in &defs {
        let Some(row) = progress.iter().find(|(id, _, _)| id == &def.0) else {
            continue; // не взят
        };
        if row.1 != "active" {
            continue;
        }
        let (new_progress, all_done) = crate::db::quests::advance_kill(&def.3, &row.2, target);
        if new_progress == row.2 {
            continue; // цель не про эту сущность
        }
        let new_state = if all_done { "turn_in" } else { "active" };
        if let Err(e) =
            crate::db::quests::set_progress(&state.pool, char_id, &def.0, new_progress.clone())
                .await
        {
            warn!("квесты (запись {}): {e}", def.0);
            continue;
        }
        if all_done {
            if let Err(e) =
                crate::db::quests::set_state(&state.pool, char_id, &def.0, "turn_in").await
            {
                warn!("квесты (turn_in {}): {e}", def.0);
            }
        }
        let fresh = crate::db::quests::progress(&state.pool, char_id)
            .await
            .unwrap_or_default();
        let p = fresh.iter().find(|(id, _, _)| id == &def.0);
        let state_obj = crate::db::quests::build_state(def, p);
        let ty = if new_state == "turn_in" {
            names::EVT_QUEST_UPDATED
        } else {
            names::EVT_QUEST_PROGRESS
        };
        let text = crate::session::event_text(ty, None, serde_json::json!({ "quest": state_obj }));
        if !text.is_empty() {
            events.push((char_id.to_string(), text));
        }
    }
    events
}

/// M43e: прогресс целей `craft <recipe>` после успешного крафта:
/// инкремент на количество изготовленного, выполненные → `turn_in`.
pub(crate) async fn quest_craft_progress(
    state: &SharedState,
    char_id: &str,
    recipe_id: &str,
    count: i64,
) -> Vec<(String, String)> {
    let defs = match crate::db::quests::defs(&state.pool).await {
        Ok(defs) => defs,
        Err(e) => {
            warn!("квесты (defs): {e}");
            return Vec::new();
        }
    };
    let progress = match crate::db::quests::progress(&state.pool, char_id).await {
        Ok(rows) => rows,
        Err(e) => {
            warn!("квесты (прогресс {char_id}): {e}");
            return Vec::new();
        }
    };
    let mut events = Vec::new();
    for def in &defs {
        let Some(row) = progress.iter().find(|(id, _, _)| id == &def.0) else {
            continue;
        };
        if row.1 != "active" {
            continue;
        }
        let (new_progress, all_done) =
            crate::db::quests::advance_craft(&def.3, &row.2, recipe_id, count);
        if new_progress == row.2 {
            continue;
        }
        if let Err(e) =
            crate::db::quests::set_progress(&state.pool, char_id, &def.0, new_progress.clone())
                .await
        {
            warn!("квесты (запись {}): {e}", def.0);
            continue;
        }
        if all_done {
            if let Err(e) =
                crate::db::quests::set_state(&state.pool, char_id, &def.0, "turn_in").await
            {
                warn!("квесты (turn_in {}): {e}", def.0);
            }
        }
        let fresh = crate::db::quests::progress(&state.pool, char_id)
            .await
            .unwrap_or_default();
        let p = fresh.iter().find(|(id, _, _)| id == &def.0);
        let state_obj = crate::db::quests::build_state(def, p);
        let ty = if all_done {
            names::EVT_QUEST_UPDATED
        } else {
            names::EVT_QUEST_PROGRESS
        };
        let text = crate::session::event_text(ty, None, serde_json::json!({ "quest": state_obj }));
        if !text.is_empty() {
            events.push((char_id.to_string(), text));
        }
    }
    events
}
