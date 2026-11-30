//! RF1o: квесты (M21) — список, взятие/сдача/отказ и переходы статусов.
//!
//! Методы `impl Session` переехали как есть; поля `Session` по-прежнему
//! приватны для модуля сессии.

use std::collections::HashMap;

use ld2_protocol::names;

use ld2_protocol::envelope::Envelope;
use ld2_protocol::evt::CraftProfession;
use ld2_protocol::types::ProfessionSnapshot;
use ld2_protocol::ErrorCode;
use serde_json::Value;
use tracing::warn;

use super::{out_event, Out, Session};
use crate::db;

impl Session {
    /// Журнал квестов: все контент-квесты + прогресс персонажа (§7).
    pub(super) async fn quest_list(&mut self, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let location = self.current_location(&char_id).await;
        let (defs, mut progress) = match (
            db::quests::defs(&self.state.pool).await,
            db::quests::progress(&self.state.pool, &char_id).await,
        ) {
            (Ok(d), Ok(p)) => (d, p),
            (Err(e), _) | (_, Err(e)) => {
                warn!("quest.list: {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        // M43e: цели collect/deliver пересчитываются по рюкзаку/локации.
        if let Err(e) =
            refresh_errand_progress(&self.state.pool, &char_id, &location, &defs, &mut progress)
                .await
        {
            warn!("quest.list (прогресс поручений): {e}");
            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
        }
        let cooldowns = db::quests::active_cooldowns(&self.state.pool)
            .await
            .unwrap_or_default();
        let quests: Vec<serde_json::Value> = defs
            .iter()
            .filter_map(|def| {
                let row = progress.iter().find(|(id, _, _)| id == &def.0);
                // Общие поручения после сдачи не висят в «Выполненных»:
                // они снова доступны, когда кончится кулдаун.
                if def.6 && row.is_some_and(|(_, state, _)| state == "done") {
                    return None;
                }
                if row.is_none() {
                    // M43e: поручение на кулдауне/ремонте — не показываем.
                    if cooldowns.contains(&def.0) {
                        return None;
                    }
                    // Цепочка: предыдущий квест должен быть сдан.
                    if let Some(required) = &def.8 {
                        let done = progress
                            .iter()
                            .any(|(id, state, _)| id == required && state == "done");
                        if !done {
                            return None;
                        }
                    }
                }
                Some(serde_json::to_value(db::quests::build_state(def, row)).unwrap_or_default())
            })
            .collect();
        vec![Self::ack_payload(
            seq,
            &serde_json::json!({ "quests": quests }),
        )]
    }

    /// `cmd/quest.accept` (§7): взять квест → ack `{quest}` +
    /// `evt/quest/updated`.
    pub(super) async fn quest_accept(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        self.quest_transition(env, seq, "accept").await
    }

    /// `cmd/quest.turn_in` (§7): сдать выполненный → награда (XP в пул +
    /// предметы) → ack `{quest}` + события.
    pub(super) async fn quest_turn_in(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        self.quest_transition(env, seq, "turn_in").await
    }

    /// `cmd/quest.abandon` (§7): бросить → снова «доступен».
    pub(super) async fn quest_abandon(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        self.quest_transition(env, seq, "abandon").await
    }

    /// Общий переход квеста (accept/turn_in/abandon) — одна точка проверок.
    pub(super) async fn quest_transition(
        &mut self,
        env: &Envelope,
        seq: u32,
        op: &str,
    ) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(value) = Self::payload_of::<Value>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let Some(quest_id) = value.get("quest_id").and_then(|q| q.as_str()) else {
            return vec![Self::err(seq, ErrorCode::Internal, "нет quest_id")];
        };
        let quest_id = quest_id.to_string();
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let location = self.current_location(&char_id).await;
        let pool = &self.state.pool;

        let defs = match db::quests::defs(pool).await {
            Ok(defs) => defs,
            Err(e) => {
                warn!("quest (квесты): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let Some(def) = defs.iter().find(|d| d.0 == quest_id) else {
            return vec![Self::err(seq, ErrorCode::TargetGone, "квеста нет")];
        };
        let mut progress = match db::quests::progress(pool, &char_id).await {
            Ok(rows) => rows,
            Err(e) => {
                warn!("quest (прогресс): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        // M43e: перед сдачей пересчитываем collect/deliver — иначе
        // команда видит устаревшее `active`, хотя предметы уже в рюкзаке.
        if op == "turn_in" {
            if let Err(e) =
                refresh_errand_progress(pool, &char_id, &location, &defs, &mut progress).await
            {
                warn!("quest (прогресс поручения): {e}");
            }
        }
        let row = progress.iter().find(|(id, _, _)| *id == quest_id);

        let mut outs = Vec::new();
        // M21: событие награды-ранга — отправляется ПОСЛЕ ack (иначе
        // клиент, ждущий ack, поглощает событие раньше времени).
        let mut rank_up_evt: Option<ProfessionSnapshot> = None;
        // M43e: награда опытом профессии и списание предметов поручения.
        let mut prof_xp_evt: Option<(String, i64, i32, u32, i64)> = None;
        let mut errand_changes: Vec<(String, Option<i64>)> = Vec::new();
        match op {
            "accept" => {
                match Self::accept_quest_with(
                    pool,
                    seq,
                    &char_id,
                    def,
                    &progress,
                    self.state.config.gameplay.quests.max_active,
                )
                .await
                {
                    Ok(events) => outs.extend(events),
                    Err(out) => return vec![out],
                }
            }
            "turn_in" => {
                let Some((_, state, _)) = row else {
                    return vec![Self::err(seq, ErrorCode::TargetGone, "квест не взят")];
                };
                if state != "turn_in" {
                    return vec![Self::err(seq, ErrorCode::Internal, "цели ещё не выполнены")];
                }
                // M43e: цели collect/deliver — предметы в рюкзаке и
                // (для deliver) локация получателя; списываются в tx.
                let goals = def.3.as_array().cloned().unwrap_or_default();
                let mut take_items: Vec<(String, i64)> = Vec::new();
                for goal in &goals {
                    let kind = goal.get("type").and_then(|v| v.as_str());
                    let target = goal
                        .get("target")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default();
                    let need = goal.get("need").and_then(|v| v.as_i64()).unwrap_or(1);
                    match kind {
                        Some("collect") => take_items.push((target.to_string(), need)),
                        Some("deliver") => {
                            if target != location {
                                return vec![Self::err(
                                    seq,
                                    ErrorCode::NotInLocation,
                                    "предмет нужно отнести в другое место",
                                )];
                            }
                            let item = goal
                                .get("item")
                                .and_then(|v| v.as_str())
                                .unwrap_or(target)
                                .to_string();
                            take_items.push((item, need));
                        }
                        _ => {}
                    }
                }
                if !take_items.is_empty() {
                    let counts = match target_counts(pool, &char_id).await {
                        Ok(counts) => counts,
                        Err(e) => {
                            warn!("quest (предметы поручения): {e}");
                            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                        }
                    };
                    for (item, need) in &take_items {
                        let have = counts.get(item).copied().unwrap_or(0);
                        if have < *need {
                            return vec![Self::err(
                                seq,
                                ErrorCode::Ingredients,
                                format!("нужно {item} ×{need} (есть {have})"),
                            )];
                        }
                    }
                }
                // M43e: награда опытом профессии (`reward.profession_xp`).
                if let Some(reward) = def.4.get("profession_xp") {
                    let prof_id = reward
                        .get("profession")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string();
                    let amount = reward.get("amount").and_then(|v| v.as_i64()).unwrap_or(0);
                    if !prof_id.is_empty() && amount > 0 {
                        let learned = match db::professions::learned(pool, &char_id).await {
                            Ok(rows) => rows,
                            Err(e) => {
                                warn!("quest (profession_xp профессии): {e}");
                                return vec![Self::err(
                                    seq,
                                    ErrorCode::Internal,
                                    "внутренняя ошибка",
                                )];
                            }
                        };
                        let Some((_, xp, rank, level)) =
                            learned.into_iter().find(|(id, _, _, _)| id == &prof_id)
                        else {
                            return vec![Self::err(
                                seq,
                                ErrorCode::Profession,
                                "награда: профессия не изучена",
                            )];
                        };
                        let cfg = &self.state.config.gameplay.professions;
                        let (xp_new, level_new) = crate::systems::profession_level_up(
                            cfg,
                            xp,
                            level.max(0) as u32,
                            amount,
                        );
                        prof_xp_evt = Some((prof_id, xp_new, rank, level_new, amount));
                    }
                }
                // M21: награда «повышение ранга» — та же граница
                // уровней (ранг — без золота и тренера); проверка ДО
                // выдачи: квест остаётся «к сдаче» до набора уровня.
                let reward_rank_up = def
                    .4
                    .get("rank_up")
                    .and_then(|v| v.as_str())
                    .map(String::from);
                if let Some(prof_id) = reward_rank_up {
                    let learned = match db::professions::learned(pool, &char_id).await {
                        Ok(rows) => rows,
                        Err(e) => {
                            warn!("quest (rank_up профессии): {e}");
                            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                        }
                    };
                    match learned.into_iter().find(|(id, _, _, _)| *id == prof_id) {
                        None => {
                            return vec![Self::err(
                                seq,
                                ErrorCode::Profession,
                                "награда: профессия не изучена",
                            )];
                        }
                        Some((_, xp, rank, level)) => {
                            let cfg = &self.state.config.gameplay.professions;
                            let rank_u32 = rank.max(1) as u32;
                            if rank_u32 >= crate::systems::profession_rank_max(cfg) {
                                // Высший ранг достигнут — награда
                                // деградирует, квест сдаётся (без
                                // изменения pending).
                            } else {
                                let need_level = rank_u32.saturating_mul(cfg.rank_span);
                                if (level.max(0) as u32) < need_level {
                                    return vec![Self::err(
                                        seq,
                                        ErrorCode::LevelRequired,
                                        format!(
                                            "награда: нужен уровень {need_level} для ранга {}",
                                            rank_u32 + 1
                                        ),
                                    )];
                                }
                                // Применяем после set_state (ниже).
                                self.pending_rank_up = Some((prof_id, xp, rank + 1, level));
                            }
                        }
                    }
                }
                // Награда: XP в пул (D3/D4) + предметы (слоты — из конфига).
                let reward_xp = def.4.get("xp").and_then(|x| x.as_i64()).unwrap_or(0);
                let reward_items: Vec<(String, i64)> = def
                    .4
                    .get("items")
                    .and_then(|i| i.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|it| {
                                Some((
                                    it.get("type")?.as_str()?.to_string(),
                                    it.get("qty").and_then(|q| q.as_i64()).unwrap_or(1),
                                ))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                // R6: награда и завершение — одной транзакцией; обрыв
                // после выдачи награды больше не оставляет квест
                // «к сдаче» (повторная сдача = дюп XP/предметов).
                {
                    let mut tx = match pool.begin().await {
                        Ok(tx) => tx,
                        Err(e) => {
                            warn!("quest (tx): {e}");
                            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                        }
                    };
                    // M43e: предметы поручения списываются до награды.
                    for (item, need) in &take_items {
                        match db::items::consume_goal_item_tx(&mut tx, &char_id, item, *need).await
                        {
                            Ok(Some(changes)) => errand_changes.extend(changes),
                            Ok(None) => {
                                return vec![Self::err(
                                    seq,
                                    ErrorCode::Ingredients,
                                    format!("не хватает {item}"),
                                )];
                            }
                            Err(e) => {
                                warn!("quest (списание {item}): {e}");
                                return vec![Self::err(
                                    seq,
                                    ErrorCode::Internal,
                                    "внутренняя ошибка",
                                )];
                            }
                        }
                    }
                    if reward_xp > 0 {
                        if let Err(e) =
                            db::characters::add_xp_pool(&mut *tx, &char_id, reward_xp).await
                        {
                            warn!("quest (награда XP): {e}");
                            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                        }
                    }
                    // M43e: опыт профессии за поручение.
                    if let Some((prof_id, xp_new, rank, level_new, _)) = &prof_xp_evt {
                        if let Err(e) = db::professions::grant_progress(
                            &mut *tx,
                            &char_id,
                            prof_id,
                            *xp_new,
                            *rank,
                            *level_new as i32,
                        )
                        .await
                        {
                            warn!("quest (profession_xp {prof_id}): {e}");
                            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                        }
                    }
                    for (item_type, qty) in &reward_items {
                        if let Err(e) =
                            db::items::insert_by_type_tx(&mut tx, &char_id, item_type, *qty).await
                        {
                            warn!("quest (награда предмет): {e}");
                            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                        }
                    }
                    if let Err(e) =
                        db::quests::set_state(&mut *tx, &char_id, &quest_id, "done").await
                    {
                        warn!("quest (done): {e}");
                        return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                    }
                    // M43e: открыть следующие поручения цепочки.
                    if let Err(e) = db::quests::apply_unlocks(&mut tx, &def.4).await {
                        warn!("quest (unlocks): {e}");
                        return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                    }
                    // M21: применить награду-ранг (граница проверена выше).
                    if let Some((prof_id, xp, new_rank, level)) = self.pending_rank_up.take() {
                        if let Err(e) = db::professions::grant_progress(
                            &mut *tx, &char_id, &prof_id, xp, new_rank, level,
                        )
                        .await
                        {
                            warn!("quest (rank_up {prof_id}): {e}");
                            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                        }
                        rank_up_evt = Some(self.profession_snapshot(
                            &prof_id,
                            xp,
                            new_rank,
                            level.max(0) as u32,
                        ));
                    }
                    if let Err(e) = tx.commit().await {
                        warn!("quest (commit): {e}");
                        return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                    }
                }
            }
            _ => {
                // abandon: активный квест сбрасывается; завершённый — нельзя.
                if let Some((_, state, _)) = row {
                    if state == "done" {
                        return vec![Self::err(seq, ErrorCode::Internal, "квест завершён")];
                    }
                }
                // M43e: выданные «при взятии» предметы не остаются
                // у игрока после отказа от квеста.
                for (item, qty) in accept_items_of(def) {
                    match db::items::consume_by_def(pool, &char_id, &item, qty).await {
                        Ok(Some(changes)) => errand_changes.extend(changes),
                        Ok(None) => {}
                        Err(e) => warn!("quest (abandon: предмет {item}): {e}"),
                    }
                }
                if let Err(e) = db::quests::abandon(pool, &char_id, &quest_id).await {
                    warn!("quest (abandon): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            }
        }

        // Свежее состояние после перехода → ack `{quest}` + событие.
        let progress = db::quests::progress(pool, &char_id)
            .await
            .unwrap_or_default();
        let row = progress.iter().find(|(id, _, _)| *id == quest_id);
        let state = db::quests::build_state(def, row);
        outs.push(Self::ack_payload(
            seq,
            &serde_json::json!({ "quest": state }),
        ));
        outs.push(out_event(
            names::EVT_QUEST_UPDATED,
            None,
            serde_json::json!({ "quest": state }),
        ));
        // Сдача: обновить пул в снапшоте сессии.
        if op == "turn_in" {
            if let Ok(Some(row)) = db::characters::get(pool, &char_id).await {
                if let Some(snap) = self.char.as_mut() {
                    snap.xp_pool = row.xp_pool;
                }
            }
        }
        // M43e: списанные предметы поручения — патчи/удаления стаков.
        outs.extend(Self::money_events(errand_changes));
        // M21: награда-ранг — событие после ack (см. объявление выше).
        if let Some(profession) = rank_up_evt {
            outs.push(out_event(
                names::EVT_CRAFT_PROFESSION,
                None,
                serde_json::to_value(CraftProfession {
                    profession,
                    name: None,
                    gain: None,
                })
                .unwrap_or_default(),
            ));
        }
        // M43e: опыт профессии за поручение — после ack.
        if let Some((prof_id, xp, rank, level, gain)) = prof_xp_evt {
            let snapshot = self.profession_snapshot(&prof_id, xp, rank, level);
            outs.push(out_event(
                names::EVT_CRAFT_PROFESSION,
                None,
                serde_json::to_value(CraftProfession {
                    profession: snapshot,
                    name: None,
                    gain: Some(gain),
                })
                .unwrap_or_default(),
            ));
        }
        outs
    }

    /// M43e: общая проверка взятия квеста (лимит + общий кулдаун).
    async fn accept_quest_with(
        pool: &sqlx::PgPool,
        seq: u32,
        char_id: &str,
        def: &db::quests::QuestDefRow,
        progress: &[db::quests::QuestProgressRow],
        max_active: u32,
    ) -> Result<Vec<Out>, Out> {
        let quest_id = &def.0;
        let current = progress
            .iter()
            .filter(|(_, state, _)| matches!(state.as_str(), "active" | "turn_in"))
            .count();
        if current >= usize::try_from(max_active).unwrap_or(usize::MAX) {
            return Err(Self::err(
                seq,
                ErrorCode::QuestLimit,
                "лимит текущих квестов достигнут",
            ));
        }
        if let Some((_, state, _)) = progress.iter().find(|(id, _, _)| id == quest_id) {
            // Общие поручения можно брать заново после кулдауна: запись
            // «done» переоткрывается в accept; личные — нет.
            if state != "done" || !def.6 {
                return Err(Self::err(seq, ErrorCode::Internal, "квест уже взят"));
            }
        }
        // M43e: цепочка — предыдущий квест должен быть сдан.
        if let Some(required) = &def.8 {
            let done = progress
                .iter()
                .any(|(id, state, _)| id == required && state == "done");
            if !done {
                return Err(Self::err(
                    seq,
                    ErrorCode::LevelRequired,
                    "сначала выполните предыдущее поручение",
                ));
            }
        }
        let goal_count = def.3.as_array().map(|a| a.len()).unwrap_or(0);
        let one_shot = def
            .4
            .get("one_shot")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let accept_items = accept_items_of(def);
        match db::quests::accept(
            pool,
            char_id,
            quest_id,
            goal_count,
            def.6,
            def.7,
            one_shot,
            &accept_items,
        )
        .await
        {
            Ok((db::quests::AcceptOutcome::Accepted, granted)) => {
                // M43e: предметы «при взятии» — событиями, чтобы клиент
                // сразу увидел их в рюкзаке.
                let mut outs = Vec::new();
                for row in granted {
                    let Some(def) = (match db::items::def(pool, &row.def_id).await {
                        Ok(def) => def,
                        Err(e) => {
                            warn!("quest (accept: предмет): {e}");
                            continue;
                        }
                    }) else {
                        continue;
                    };
                    outs.push(out_event(
                        names::EVT_ITEM_ADDED,
                        None,
                        serde_json::to_value(ld2_protocol::evt::ItemAdded {
                            item: super::rules::item_snapshot(&row, &def),
                        })
                        .unwrap_or_default(),
                    ));
                }
                Ok(outs)
            }
            Ok((db::quests::AcceptOutcome::Already, _)) => {
                Err(Self::err(seq, ErrorCode::Internal, "квест уже взят"))
            }
            Ok((db::quests::AcceptOutcome::Cooldown, _)) => Err(Self::err(
                seq,
                ErrorCode::Cooldown,
                "поручение сейчас на кулдауне",
            )),
            Err(e) => {
                warn!("quest (accept): {e}");
                Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"))
            }
        }
    }

    /// M43e: взять квест по id (реплика диалога `accept_quest`).
    pub(super) async fn accept_quest_by_id(
        &self,
        seq: u32,
        char_id: &str,
        quest_id: &str,
    ) -> Result<Vec<Out>, Out> {
        let pool = &self.state.pool;
        let defs = match db::quests::defs(pool).await {
            Ok(defs) => defs,
            Err(e) => {
                warn!("quest (accept: квесты): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        };
        let Some(def) = defs.iter().find(|d| d.0 == quest_id) else {
            return Err(Self::err(seq, ErrorCode::TargetGone, "квеста нет"));
        };
        let progress = match db::quests::progress(pool, char_id).await {
            Ok(rows) => rows,
            Err(e) => {
                warn!("quest (accept: прогресс): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        };
        Self::accept_quest_with(
            pool,
            seq,
            char_id,
            def,
            &progress,
            self.state.config.gameplay.quests.max_active,
        )
        .await
    }
}

/// M43e: предметы, выдаваемые при взятии квеста (`reward.accept_items`).
fn accept_items_of(def: &db::quests::QuestDefRow) -> Vec<(String, i64)> {
    def.4
        .get("accept_items")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|it| {
                    Some((
                        it.get("type")?.as_str()?.to_string(),
                        it.get("qty").and_then(|q| q.as_i64()).unwrap_or(1),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// M43e: количество предметов в рюкзаке по id и типу (ключи слиты;
/// при совпадении id/type не удваиваем).
pub(super) async fn target_counts(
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
pub(super) async fn refresh_errand_progress(
    pool: &sqlx::PgPool,
    char_id: &str,
    location: &str,
    defs: &[db::quests::QuestDefRow],
    progress: &mut [db::quests::QuestProgressRow],
) -> Result<(), sqlx::Error> {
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
        return Ok(());
    }
    let counts = target_counts(pool, char_id).await?;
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
        if all_done {
            db::quests::set_state(pool, char_id, &row.0, "turn_in").await?;
            row.1 = "turn_in".into();
        }
    }
    Ok(())
}
