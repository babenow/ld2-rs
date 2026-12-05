//! Квесты персонажа (ФР-12, M12.6): журнал, принятие/сдача, прогресс целей.

use sqlx::PgPool;

/// Контент-квест `(id, title, giver, goals, reward, reward_label,
/// shared, cooldown_s, requires_quest)`.
pub type QuestDefRow = (
    String,
    String,
    Option<String>,
    serde_json::Value,
    serde_json::Value,
    Option<String>,
    bool,
    i32,
    Option<String>,
);

/// M43e: итог взятия поручения.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcceptOutcome {
    Accepted,
    /// У персонажа уже есть этот квест.
    Already,
    /// Общее поручение на серверном кулдауне.
    Cooldown,
}

/// Прогресс `(quest_id, state, progress)`; state: active|turn_in|done.
pub type QuestProgressRow = (String, String, serde_json::Value);

/// Все квесты контента.
pub async fn defs(pool: &PgPool) -> Result<Vec<QuestDefRow>, sqlx::Error> {
    sqlx::query_as::<_, QuestDefRow>(
        "SELECT id, title, giver, goals, reward, reward_label, shared, cooldown_s, \
                requires_quest \
         FROM quests ORDER BY id",
    )
    .fetch_all(pool)
    .await
}

/// Прогресс всех квестов персонажа.
pub async fn progress(pool: &PgPool, char_id: &str) -> Result<Vec<QuestProgressRow>, sqlx::Error> {
    sqlx::query_as::<_, QuestProgressRow>(
        "SELECT quest_id, state, progress FROM character_quests \
         WHERE character_id = $1 ORDER BY quest_id",
    )
    .bind(char_id)
    .fetch_all(pool)
    .await
}

/// Принять квест (state = active, нулевой прогресс). Для общих
/// поручений (`shared`) в той же транзакции занимается серверный
/// кулдаун — другой игрок не возьмёт поручение до его конца.
#[allow(clippy::too_many_arguments)]
pub async fn accept(
    pool: &PgPool,
    char_id: &str,
    quest_id: &str,
    goal_count: usize,
    shared: bool,
    cooldown_s: i32,
    one_shot: bool,
    accept_items: &[(String, i64)],
) -> Result<(AcceptOutcome, Vec<super::items::ItemRow>), sqlx::Error> {
    let zero: Vec<serde_json::Value> = (0..goal_count)
        .map(|_| serde_json::json!({ "cur": 0 }))
        .collect();
    let mut tx = pool.begin().await?;
    // M43e: цепочка ещё не готова (unlock-таймер) — как кулдаун.
    let blocked: Option<i32> =
        sqlx::query_scalar("SELECT 1 FROM quest_cooldowns WHERE quest_id = $1 AND until > now()")
            .bind(quest_id)
            .fetch_optional(&mut *tx)
            .await?;
    if blocked.is_some() {
        tx.rollback().await?;
        return Ok((AcceptOutcome::Cooldown, Vec::new()));
    }
    if shared && one_shot {
        // Уникальный заказ (починенный замок): первый забравший
        // закрывает заказ до следующего цикла ремонта.
        let claimed = sqlx::query(
            "INSERT INTO quest_cooldowns (quest_id, until, char_id, reason) \
             VALUES ($1, 'infinity'::timestamptz, $2, 'claimed') \
             ON CONFLICT (quest_id) DO UPDATE SET \
               until = 'infinity'::timestamptz, char_id = EXCLUDED.char_id, \
               reason = 'claimed', updated_at = now() \
             WHERE quest_cooldowns.until <= now()",
        )
        .bind(quest_id)
        .bind(char_id)
        .execute(&mut *tx)
        .await?;
        if claimed.rows_affected() == 0 {
            tx.rollback().await?;
            return Ok((AcceptOutcome::Cooldown, Vec::new()));
        }
    } else if shared && cooldown_s > 0 {
        let claimed = sqlx::query(
            "INSERT INTO quest_cooldowns (quest_id, until, char_id, reason) \
             VALUES ($1, now() + ($2::BIGINT * INTERVAL '1 second'), $3, 'cooldown') \
             ON CONFLICT (quest_id) DO UPDATE SET \
               until = EXCLUDED.until, char_id = EXCLUDED.char_id, \
               reason = EXCLUDED.reason, updated_at = now() \
             WHERE quest_cooldowns.until <= now()",
        )
        .bind(quest_id)
        .bind(i64::from(cooldown_s))
        .bind(char_id)
        .execute(&mut *tx)
        .await?;
        if claimed.rows_affected() == 0 {
            tx.rollback().await?;
            return Ok((AcceptOutcome::Cooldown, Vec::new()));
        }
    }
    let result = sqlx::query(
        "INSERT INTO character_quests (character_id, quest_id, state, progress) \
         VALUES ($1, $2, 'active', $3) \
         ON CONFLICT (character_id, quest_id) DO UPDATE \
         SET state = 'active', progress = EXCLUDED.progress \
         WHERE $4 AND character_quests.state = 'done'",
    )
    .bind(char_id)
    .bind(quest_id)
    .bind(serde_json::Value::Array(zero))
    .bind(shared)
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() != 1 {
        tx.rollback().await?;
        return Ok((AcceptOutcome::Already, Vec::new()));
    }
    // M43e: предметы, выдаваемые при взятии (сломанный замок и т.п.).
    let mut granted = Vec::new();
    for (item_type, qty) in accept_items {
        if let Some(row) =
            super::items::insert_by_type_tx(&mut tx, char_id, item_type, *qty).await?
        {
            granted.push(row);
        }
    }
    tx.commit().await?;
    Ok((AcceptOutcome::Accepted, granted))
}

/// M43e: цепочки поручений — на сдаче открыть следующие квесты.
/// `unlocks: [{quest, after_s}]`; `after_s` — общая задержка (ремонт).
pub async fn apply_unlocks(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    reward: &serde_json::Value,
) -> Result<(), sqlx::Error> {
    let Some(list) = reward.get("unlocks").and_then(|v| v.as_array()) else {
        return Ok(());
    };
    for unlock in list {
        let Some(quest_id) = unlock.get("quest").and_then(|v| v.as_str()) else {
            continue;
        };
        let after_s = unlock.get("after_s").and_then(|v| v.as_i64()).unwrap_or(0);
        sqlx::query(
            "INSERT INTO quest_cooldowns (quest_id, until, char_id, reason) \
             VALUES ($1, now() + ($2::BIGINT * INTERVAL '1 second'), NULL, 'unlock') \
             ON CONFLICT (quest_id) DO UPDATE SET \
               until = CASE \
                   WHEN quest_cooldowns.until <= now() OR quest_cooldowns.reason = 'claimed' \
                   THEN EXCLUDED.until \
                   ELSE LEAST(quest_cooldowns.until, EXCLUDED.until) \
               END, \
               reason = EXCLUDED.reason, updated_at = now()",
        )
        .bind(quest_id)
        .bind(after_s)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// M43e: общие поручения, сейчас находящиеся на серверном кулдауне.
pub async fn active_cooldowns(pool: &PgPool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT quest_id FROM quest_cooldowns WHERE until > now() ORDER BY quest_id")
        .fetch_all(pool)
        .await
}

/// Смена состояния (active → turn_in → done); `false` — квеста нет.
/// Смена состояния (active → turn_in → done); `false` — квеста нет.
/// R6: исполнитель — параметр (pool или внешняя транзакция).
pub async fn set_state<'e, E: sqlx::Executor<'e, Database = sqlx::Postgres>>(
    exec: E,
    char_id: &str,
    quest_id: &str,
    state: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE character_quests SET state = $3 \
         WHERE character_id = $1 AND quest_id = $2",
    )
    .bind(char_id)
    .bind(quest_id)
    .bind(state)
    .execute(exec)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Записать прогресс целей (JSON-массив `[{cur}]`).
pub async fn set_progress(
    pool: &PgPool,
    char_id: &str,
    quest_id: &str,
    progress: serde_json::Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE character_quests SET progress = $3 \
         WHERE character_id = $1 AND quest_id = $2",
    )
    .bind(char_id)
    .bind(quest_id)
    .bind(progress)
    .execute(pool)
    .await?;
    Ok(())
}

/// Бросить квест (удаление прогресса; контент-квест снова «доступен»).
pub async fn abandon(pool: &PgPool, char_id: &str, quest_id: &str) -> Result<bool, sqlx::Error> {
    let result =
        sqlx::query("DELETE FROM character_quests WHERE character_id = $1 AND quest_id = $2")
            .bind(char_id)
            .bind(quest_id)
            .execute(pool)
            .await?;
    Ok(result.rows_affected() == 1)
}

/// Собрать `QuestState` (§6) из контента + прогресса персонажа.
/// `progress`/`state` из БД; без строки — квест «доступен».
pub fn build_state(
    def: &QuestDefRow,
    row: Option<&QuestProgressRow>,
) -> ld2_protocol::types::QuestState {
    use ld2_protocol::types::{QuestGoal, QuestPhase, QuestState, RewardPreview};

    let (id, title, _, goals_json, reward_json, reward_label, shared, _, _) = def;
    let content_goals: Vec<serde_json::Value> = goals_json.as_array().cloned().unwrap_or_default();
    let progress: Vec<serde_json::Value> = row
        .map(|(_, _, p)| p.as_array().cloned().unwrap_or_default())
        .unwrap_or_default();
    let phase = match row.map(|(_, state, _)| state.as_str()) {
        Some("active") => QuestPhase::Active,
        Some("turn_in") => QuestPhase::TurnIn,
        Some("done") => QuestPhase::Done,
        _ => QuestPhase::Available,
    };
    let goals = content_goals
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let cur = progress.get(i).and_then(|p| p["cur"].as_i64()).unwrap_or(0);
            QuestGoal {
                text: g.get("text").and_then(|t| t.as_str()).unwrap_or("").into(),
                cur: Some(cur),
                need: g.get("need").and_then(|n| n.as_i64()),
            }
        })
        .collect();
    let reward_preview = Some(RewardPreview {
        xp: reward_json.get("xp").and_then(|x| x.as_i64()),
        items: reward_json
            .get("items")
            .and_then(|i| i.as_array())
            .cloned()
            .unwrap_or_default(),
    });
    QuestState {
        id: id.clone(),
        title: Some(title.clone()),
        state: phase,
        goals,
        reward_preview,
        reward_label: reward_label.clone(),
        shared: *shared,
        extra: Default::default(),
    }
}

/// M43e: допуск на ранг из награды квеста
/// (`reward.rank_unlock = {profession, rank}`).
pub fn rank_unlock(reward: &serde_json::Value) -> Option<(String, i64)> {
    let unlock = reward.get("rank_unlock")?;
    Some((
        unlock.get("profession")?.as_str()?.to_string(),
        unlock.get("rank")?.as_i64()?,
    ))
}

/// M43e: статус квеста-допуска на ранг: `None` — такого квеста в
/// контенте нет (легаси-повышение), `Some(true)` — сдан, `Some(false)`
/// — ещё не выполнен.
pub async fn rank_unlock_status(
    pool: &PgPool,
    char_id: &str,
    profession: &str,
    rank: i64,
) -> Result<Option<bool>, sqlx::Error> {
    let defs = defs(pool).await?;
    let progress = progress(pool, char_id).await?;
    let mut found = false;
    for def in &defs {
        let Some((prof, r)) = rank_unlock(&def.4) else {
            continue;
        };
        if prof != profession || r != rank {
            continue;
        }
        found = true;
        let done = progress
            .iter()
            .any(|(id, state, _)| id == &def.0 && state == "done");
        if done {
            return Ok(Some(true));
        }
    }
    Ok(found.then_some(false))
}

/// M43e: активные заказы у исполнителя — прогресс-бар в диалоге
/// (`started_ms` — обновление строки, `until_ms` — конец работы).
pub async fn active_orders(
    pool: &PgPool,
    npc_id: &str,
) -> Result<Vec<(String, String, i64, i64)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT c.quest_id, COALESCE(q.reward->>'order_label', q.title), \
                (EXTRACT(EPOCH FROM c.updated_at) * 1000)::BIGINT, \
                (EXTRACT(EPOCH FROM c.until) * 1000)::BIGINT \
         FROM quest_cooldowns c JOIN quests q ON q.id = c.quest_id \
         WHERE c.until > now() AND c.reason = 'unlock' AND q.giver = $1 \
         ORDER BY c.until",
    )
    .bind(npc_id)
    .fetch_all(pool)
    .await
}

/// M91: все активные поручения (для вкладки «Поручения» в журнале) —
/// без привязки к NPC, только те, что сейчас в работе.
pub async fn active_orders_all(
    pool: &PgPool,
) -> Result<Vec<(String, String, i64, i64)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT c.quest_id, COALESCE(q.reward->>'order_label', q.title), \
                (EXTRACT(EPOCH FROM c.updated_at) * 1000)::BIGINT, \
                (EXTRACT(EPOCH FROM c.until) * 1000)::BIGINT \
         FROM quest_cooldowns c JOIN quests q ON q.id = c.quest_id \
         WHERE c.until > now() AND c.reason = 'unlock' \
         ORDER BY c.until",
    )
    .fetch_all(pool)
    .await
}

/// M91: активные поручения как JSON-массив для `extra.orders` снапшота.
pub async fn active_orders_map(pool: &PgPool) -> serde_json::Map<String, serde_json::Value> {
    let rows = active_orders_all(pool).await.unwrap_or_default();
    let orders: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(quest_id, title, started_ms, until_ms)| {
            serde_json::json!({
                "quest_id": quest_id,
                "title": title,
                "started_ms": started_ms,
                "until_ms": until_ms,
            })
        })
        .collect();
    let mut extra = serde_json::Map::new();
    extra.insert("orders".into(), serde_json::Value::Array(orders));
    extra
}

/// Продвинуть цели типа `kill <target>` на 1; → `(новый прогресс, все
/// цели выполнены)`. Чистая функция (юнит-тесты, ФР-12).
pub fn advance_kill(
    def_goals: &serde_json::Value,
    progress: &serde_json::Value,
    target: &str,
) -> (serde_json::Value, bool) {
    let goals = def_goals.as_array().cloned().unwrap_or_default();
    let mut cur: Vec<i64> = progress
        .as_array()
        .map(|a| a.iter().map(|p| p["cur"].as_i64().unwrap_or(0)).collect())
        .unwrap_or_default();
    cur.resize(goals.len(), 0);
    let mut all_done = !goals.is_empty();
    for (i, g) in goals.iter().enumerate() {
        let is_kill = g.get("type").and_then(|t| t.as_str()) == Some("kill");
        let matches = g.get("target").and_then(|t| t.as_str()) == Some(target);
        let need = g.get("need").and_then(|n| n.as_i64()).unwrap_or(1);
        if is_kill && matches && cur[i] < need {
            cur[i] += 1;
        }
        if cur[i] < need {
            all_done = false;
        }
    }
    let new_progress = serde_json::Value::Array(
        cur.into_iter()
            .map(|c| serde_json::json!({ "cur": c }))
            .collect(),
    );
    (new_progress, all_done)
}

/// M43e: продвинуть цели `craft <recipe>` на `count` (успешные крафты);
/// → `(новый прогресс, все цели выполнены)`. Чистая функция.
pub fn advance_craft(
    def_goals: &serde_json::Value,
    progress: &serde_json::Value,
    recipe_id: &str,
    count: i64,
) -> (serde_json::Value, bool) {
    let goals = def_goals.as_array().cloned().unwrap_or_default();
    let mut cur: Vec<i64> = progress
        .as_array()
        .map(|a| a.iter().map(|p| p["cur"].as_i64().unwrap_or(0)).collect())
        .unwrap_or_default();
    cur.resize(goals.len(), 0);
    let mut all_done = !goals.is_empty();
    for (i, g) in goals.iter().enumerate() {
        let is_craft = g.get("type").and_then(|t| t.as_str()) == Some("craft");
        let matches = g.get("target").and_then(|t| t.as_str()) == Some(recipe_id);
        let need = g.get("need").and_then(|n| n.as_i64()).unwrap_or(1);
        if is_craft && matches && cur[i] < need {
            cur[i] = (cur[i] + count.max(0)).min(need);
        }
        if cur[i] < need {
            all_done = false;
        }
    }
    let new_progress = serde_json::Value::Array(
        cur.into_iter()
            .map(|c| serde_json::json!({ "cur": c }))
            .collect(),
    );
    (new_progress, all_done)
}

/// M43e: пересчитать цели `collect` (предметы в рюкзаке) и `deliver`
/// (предметы + нужная локация) по текущему состоянию; → `(новый
/// прогресс, все цели выполнены)`. Чистая функция.
pub fn advance_collect(
    def_goals: &serde_json::Value,
    progress: &serde_json::Value,
    counts: &std::collections::HashMap<String, i64>,
    location: &str,
) -> (serde_json::Value, bool) {
    let goals = def_goals.as_array().cloned().unwrap_or_default();
    let mut cur: Vec<i64> = progress
        .as_array()
        .map(|a| a.iter().map(|p| p["cur"].as_i64().unwrap_or(0)).collect())
        .unwrap_or_default();
    cur.resize(goals.len(), 0);
    let mut all_done = !goals.is_empty();
    for (i, g) in goals.iter().enumerate() {
        let kind = g.get("type").and_then(|t| t.as_str());
        let need = g.get("need").and_then(|n| n.as_i64()).unwrap_or(1);
        let target = g.get("target").and_then(|t| t.as_str()).unwrap_or_default();
        match kind {
            Some("collect") => {
                cur[i] = counts
                    .get(target)
                    .copied()
                    .unwrap_or(0)
                    .clamp(0, need.max(0));
            }
            Some("deliver") => {
                let item = g.get("item").and_then(|v| v.as_str()).unwrap_or(target);
                if target == location {
                    cur[i] = counts.get(item).copied().unwrap_or(0).clamp(0, need.max(0));
                } else {
                    cur[i] = 0;
                }
            }
            _ => {}
        }
        if cur[i] < need {
            all_done = false;
        }
    }
    let new_progress = serde_json::Value::Array(
        cur.into_iter()
            .map(|c| serde_json::json!({ "cur": c }))
            .collect(),
    );
    (new_progress, all_done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    #[test]
    fn craft_goal_advances_and_completes() {
        let goals = json!([{ "type": "craft", "target": "rec_a", "need": 3 }]);
        let progress = json!([{ "cur": 1 }]);
        let (p, done) = advance_craft(&goals, &progress, "rec_a", 1);
        assert_eq!(p[0]["cur"], 2);
        assert!(!done);
        let (p, done) = advance_craft(&goals, &p, "rec_a", 5);
        assert_eq!(p[0]["cur"], 3, "не выше need");
        assert!(done);
    }

    #[test]
    fn collect_and_deliver_goals_use_inventory_and_location() {
        let goals = json!([
            { "type": "collect", "target": "ore", "need": 5 },
            { "type": "deliver", "target": "l_forge", "item": "lock", "need": 1 }
        ]);
        let progress = json!([{ "cur": 0 }, { "cur": 0 }]);
        let counts = HashMap::from([("ore".to_string(), 7), ("lock".to_string(), 1)]);
        let (p, done) = advance_collect(&goals, &progress, &counts, "l_city");
        assert_eq!(p[0]["cur"], 5, "collect считается везде");
        assert_eq!(p[1]["cur"], 0, "deliver только у получателя");
        assert!(!done);
        let (p, done) = advance_collect(&goals, &p, &counts, "l_forge");
        assert_eq!(p[1]["cur"], 1);
        assert!(done);
    }

    #[test]
    fn rank_unlock_parses_reward() {
        let reward = json!({ "rank_unlock": { "profession": "blacksmith", "rank": 3 } });
        assert_eq!(rank_unlock(&reward), Some(("blacksmith".to_string(), 3)));
        assert_eq!(rank_unlock(&json!({})), None);
    }
}
