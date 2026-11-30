//! Поручения (M43e/M43f): цели `collect`/`deliver` — пересчёт по
//! рюкзаку и локации. Вынесено из quests.rs (бюджет RF0e) и дополнено
//! событиями для клиента: добыча/подбор предметов теперь продвигают
//! трекер без переоткрытия журнала или диалога NPC.

use std::collections::HashMap;

use ld2_protocol::names;
use tracing::warn;

use crate::db;

/// M43e: количество предметов в рюкзаке по id и типу (ключи слиты;
/// при совпадении id/type не удваиваем).
pub(crate) async fn target_counts(
    pool: &sqlx::PgPool,
    char_id: &str,
) -> Result<HashMap<String, i64>, sqlx::Error> {
    let rows = db::items::inventory_counts(pool, char_id).await?;
    let mut counts = HashMap::new();
    for (def_id, item_type, qty) in rows {
        *counts.entry(def_id.clone()).or_insert(0) += qty;
        if item_type != def_id {
            *counts.entry(item_type).or_insert(0) += qty;
        }
    }
    Ok(counts)
}

/// M43e: обновить цели `collect`/`deliver` активных квестов по
/// текущему инвентарю и локации; выполненные → state `turn_in`.
/// Возвращает изменившиеся квесты: `(id, стало turn_in)`.
pub(crate) async fn refresh_errand_progress(
    pool: &sqlx::PgPool,
    char_id: &str,
    location: &str,
    defs: &[db::quests::QuestDefRow],
    progress: &mut [db::quests::QuestProgressRow],
) -> Result<Vec<(String, bool)>, sqlx::Error> {
    let needs_counts = progress.iter().any(|(id, state, _)| {
        state == "active"
            && defs
                .iter()
                .find(|d| &d.0 == id)
                .and_then(|d| d.3.as_array())
                .is_some_and(|goals| {
                    goals.iter().any(|g| {
                        matches!(
                            g.get("type").and_then(|t| t.as_str()),
                            Some("collect") | Some("deliver")
                        )
                    })
                })
    });
    if !needs_counts {
        return Ok(Vec::new());
    }
    let counts = target_counts(pool, char_id).await?;
    let mut changed: Vec<(String, bool)> = Vec::new();
    for row in progress.iter_mut() {
        if row.1 != "active" {
            continue;
        }
        let Some(def) = defs.iter().find(|d| d.0 == row.0) else {
            continue;
        };
        let has_errand_goal = def.3.as_array().is_some_and(|goals| {
            goals.iter().any(|g| {
                matches!(
                    g.get("type").and_then(|t| t.as_str()),
                    Some("collect") | Some("deliver")
                )
            })
        });
        if !has_errand_goal {
            continue;
        }
        let (new_progress, all_done) =
            db::quests::advance_collect(&def.3, &row.2, &counts, location);
        if new_progress == row.2 {
            continue;
        }
        db::quests::set_progress(pool, char_id, &row.0, new_progress.clone()).await?;
        row.2 = new_progress;
        let mut done = false;
        if all_done {
            db::quests::set_state(pool, char_id, &row.0, "turn_in").await?;
            row.1 = "turn_in".into();
            done = true;
        }
        changed.push((row.0.clone(), done));
    }
    Ok(changed)
}

/// M43f: пересчёт целей `collect`/`deliver` после изменения инвентаря
/// (добыча ресурса, подбор лута): по каждому изменившемуся квесту —
/// событие `(тип, payload)`; клиент обновляет трекер через
/// `evt/quest/progress`/`evt/quest/updated`.
pub(crate) async fn quest_errand_updates(
    pool: &sqlx::PgPool,
    char_id: &str,
    location: &str,
) -> Vec<(String, serde_json::Value)> {
    let defs = match db::quests::defs(pool).await {
        Ok(defs) => defs,
        Err(e) => {
            warn!("квесты (defs {char_id}): {e}");
            return Vec::new();
        }
    };
    let mut progress = match db::quests::progress(pool, char_id).await {
        Ok(rows) => rows,
        Err(e) => {
            warn!("квесты (прогресс {char_id}): {e}");
            return Vec::new();
        }
    };
    let changed = match refresh_errand_progress(pool, char_id, location, &defs, &mut progress).await
    {
        Ok(changed) => changed,
        Err(e) => {
            warn!("квесты (прогресс поручений {char_id}): {e}");
            return Vec::new();
        }
    };
    changed
        .into_iter()
        .filter_map(|(qid, all_done)| {
            let def = defs.iter().find(|d| d.0 == qid)?;
            let row = progress.iter().find(|(id, _, _)| id == &qid);
            let state = db::quests::build_state(def, row);
            let ty = if all_done {
                names::EVT_QUEST_UPDATED
            } else {
                names::EVT_QUEST_PROGRESS
            };
            Some((ty.to_string(), serde_json::json!({ "quest": state })))
        })
        .collect()
}
