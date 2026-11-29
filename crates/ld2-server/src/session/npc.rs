//! RF1n: NPC и диалоги (M20) — выбор ветки, отправка значений, тренеры,
//! квесты NPC и разговор/ответ.
//!
//! Методы `impl Session` переехали как есть; поля `Session` по-прежнему
//! приватны для модуля сессии.

use ld2_protocol::cmd::{NpcReply, NpcTalk};
use ld2_protocol::envelope::Envelope;
use ld2_protocol::names;
use ld2_protocol::types::Entity;
use ld2_protocol::ErrorCode;
use tracing::warn;

use super::quests::target_counts;
use super::{out_event, Out, Session};
use crate::db;

/// M43e: срез квестов NPC для диалога.
#[derive(Default)]
pub(super) struct NpcQuestGate {
    /// Доступные квесты (гейт строк `quest`).
    pub available: std::collections::HashSet<String>,
    /// Взятые/к сдаче этим персонажем (условие `quest_active`).
    pub active: std::collections::HashSet<String>,
    /// Общие поручения на серверном кулдауне (условие `errand_cooldown`).
    pub cooldowns: std::collections::HashSet<String>,
    /// Карточки квестов (не общие поручения).
    pub cards: Vec<serde_json::Value>,
    pub gives_quests: bool,
}

/// M43e: заказы в работе у исполнителя — для прогресс-бара в диалоге.
async fn order_views(pool: &sqlx::PgPool, npc_id: &str) -> Vec<serde_json::Value> {
    db::quests::active_orders(pool, npc_id)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|(quest_id, title, started_ms, until_ms)| {
            serde_json::json!({
                "quest_id": quest_id,
                "title": title,
                "started_ms": started_ms,
                "until_ms": until_ms,
            })
        })
        .collect()
}

impl Session {
    /// NPC из сида текущей локации (паритет с `entity.info`);
    /// не-NPC/несущность → `E_TARGET_GONE`.
    pub(super) async fn require_npc(&self, seq: u32, entity_id: &str) -> Result<Entity, Out> {
        let pool = &self.state.pool;
        let current = self.location_id.clone().unwrap_or_default();
        let entities = match db::locations::get(pool, &current).await {
            Ok(Some(row)) => {
                serde_json::from_value::<Vec<Entity>>(row.entities.clone()).unwrap_or_default()
            }
            Ok(None) => Vec::new(),
            Err(e) => {
                warn!("npc (чтение {current}): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        };
        let Some(entity) = entities.into_iter().find(|e| e.id == entity_id) else {
            return Err(Self::err(seq, ErrorCode::TargetGone, "сущность не найдена"));
        };
        if entity.kind != ld2_protocol::types::EntityKind::Npc {
            return Err(Self::err(seq, ErrorCode::TargetGone, "это не NPC"));
        }
        Ok(entity)
    }

    /// M20 (заготовка): выбор действия в многостраничном диалоге —
    /// подтверждение без переходов (серверные переходы появятся с
    /// контентом игровых диалогов); ack с echo выбора.
    pub(super) async fn dialog_choice(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<ld2_protocol::cmd::DialogChoice>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        tracing::debug!(
            "dialog.choice: dialog={} page={} action={}",
            cmd.dialog_id,
            cmd.page_id,
            cmd.action_id
        );
        vec![Self::ack_payload(
            seq,
            &serde_json::json!({
                "dialog_id": cmd.dialog_id,
                "page_id": cmd.page_id,
                "action_id": cmd.action_id,
            }),
        )]
    }

    /// M20 (заготовка): ввод execute-диалога — сервер принимает набор
    /// значений и возвращает его в ack (обратная связь «ввод получен»);
    /// игровая обработка (квесты/настройки) подключится позже.
    pub(super) async fn dialog_submit(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<ld2_protocol::cmd::DialogSubmit>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        // M24: админ-диалоги количества (выдача/удаление) — своя ветка;
        // прочие диалоги — прежний echo (заготовка M20).
        if let Some(rest) = cmd.dialog_id.strip_prefix("admin.") {
            return self.admin_dialog_submit(rest, &cmd.values, seq).await;
        }
        tracing::debug!(
            "dialog.submit: dialog={} values={:?}",
            cmd.dialog_id,
            cmd.values
        );
        vec![Self::ack_payload(
            seq,
            &serde_json::json!({
                "dialog_id": cmd.dialog_id,
                "values": cmd.values,
            }),
        )]
    }

    /// Контекст персонажа для условий диалога (имя/пол/уровень/attrs/
    /// навыки/профессии/рюкзак — M18/F35).
    pub(super) async fn dialog_context(
        &self,
        char_id: &str,
        seq: u32,
    ) -> Result<crate::dialogs::DialogContext, Out> {
        let pool = &self.state.pool;
        let row = match db::characters::get(pool, char_id).await {
            Ok(Some(row)) => row,
            Ok(None) => return Err(Self::err(seq, ErrorCode::NameTaken, "персонаж не найден")),
            Err(e) => {
                warn!("npc (лист): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        };
        let (level, _, _) =
            crate::systems::level_for_total(row.total_xp, &self.state.config.gameplay.level);
        let attrs: std::collections::BTreeMap<String, i64> =
            serde_json::from_value(row.attrs.clone()).unwrap_or_default();
        let mut skills = std::collections::HashMap::new();
        let mut professions = std::collections::HashMap::new();
        let mut items = std::collections::HashMap::new();
        match db::skills::learned(pool, char_id).await {
            Ok(rows) => {
                for s in rows {
                    skills.insert(s.skill_id, i64::from(s.rank));
                }
            }
            Err(e) => {
                warn!("npc (навыки): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        }
        match db::professions::learned(pool, char_id).await {
            Ok(rows) => {
                for p in rows {
                    professions.insert(p.0, i64::from(p.2));
                }
            }
            Err(e) => {
                warn!("npc (профессии): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        }
        match db::items::inventory(pool, char_id).await {
            Ok(rows) => {
                for it in rows {
                    *items.entry(it.def_id).or_insert(0) += i64::from(it.qty);
                }
            }
            Err(e) => {
                warn!("npc (рюкзак): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        }
        Ok(crate::dialogs::DialogContext {
            name: row.name,
            gender: row.gender,
            level: i64::from(level),
            attrs,
            skills,
            professions,
            items,
        })
    }

    /// Доступные квесты NPC (giver == id, фаза available): id-ы для
    /// гейта строк + wire-список для ack + флаг «NPC вообще даёт
    /// квесты» (кнопка статус-бара, M18/F38).
    pub(super) async fn npc_quests(
        &self,
        char_id: &str,
        npc_id: &str,
        seq: u32,
    ) -> Result<NpcQuestGate, Out> {
        let pool = &self.state.pool;
        let (defs, progress) = match (
            db::quests::defs(pool).await,
            db::quests::progress(pool, char_id).await,
        ) {
            (Ok(d), Ok(p)) => (d, p),
            (Err(e), _) | (_, Err(e)) => {
                warn!("npc (квесты): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        };
        let cooldowns: std::collections::HashSet<String> = db::quests::active_cooldowns(pool)
            .await
            .unwrap_or_default()
            .into_iter()
            .collect();
        let mut gate = NpcQuestGate::default();
        // M43e: активные квесты — глобально по персонажу (сдача у
        // получателя ссылается на квест, выданный другим NPC).
        for (id, state, _) in &progress {
            if matches!(state.as_str(), "active" | "turn_in") {
                gate.active.insert(id.clone());
            }
        }
        for def in &defs {
            if def.2.as_deref() != Some(npc_id) {
                continue;
            }
            gate.gives_quests = true;
            let progress_row = progress.iter().find(|(id, _, _)| id == &def.0);
            // M43e: цепочка — пока предыдущий квест не сдан, не показываем.
            if progress_row.is_none() {
                if let Some(required) = &def.8 {
                    let done = progress
                        .iter()
                        .any(|(id, state, _)| id == required && state == "done");
                    if !done {
                        continue;
                    }
                }
            }
            let state = db::quests::build_state(def, progress_row);
            if state.state == ld2_protocol::types::QuestPhase::Available {
                if cooldowns.contains(&def.0) {
                    // Общее поручение занято — отдельная реплика «нет".
                    gate.cooldowns.insert(def.0.clone());
                    continue;
                }
                gate.available.insert(state.id.clone());
                // Общие поручения берутся из реплики, без карточки квеста.
                if !def.6 {
                    gate.cards
                        .push(serde_json::to_value(&state).unwrap_or_default());
                }
            }
        }
        Ok(gate)
    }

    /// `cmd/npc.talk` (M18/F35/F37): NPC текущей локации → **корень
    /// ветки** (узел с видимыми ответами) и доступные квесты.
    /// ack `{dialog: {id, name}, node: {...}|null, quests[], actions[]}`;
    /// `node: null` — записи диалога нет (квесты отдаются). Поле
    /// `greeting` убрано (M18/F42, ADR-008).
    pub(super) async fn npc_talk(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<NpcTalk>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let entity = match self.require_npc(seq, &cmd.entity_id).await {
            Ok(entity) => entity,
            Err(out) => return vec![out],
        };
        let context = match self.dialog_context(&char_id, seq).await {
            Ok(context) => context,
            Err(out) => return vec![out],
        };
        let gate = match self.npc_quests(&char_id, &entity.id, seq).await {
            Ok(gate) => gate,
            Err(out) => return vec![out],
        };
        // M18/F38: контекстные кнопки статус-бара — только реально
        // существующие системы: «Квесты» (NPC — выдающий) и «Обучение»
        // (trainer в extra сущности); торговля/склад — когда появятся
        // их системы.
        let mut actions: Vec<&str> = Vec::new();
        if gate.gives_quests {
            actions.push("quests");
        }
        if entity.extra.contains_key("trainer") {
            actions.push("train");
        }
        if self.state.content().shops.contains_key(&entity.id) {
            actions.push("shop");
        }
        let pool = &self.state.pool;
        let shown = match db::dialogs::shown_lines(pool, &char_id, &entity.id).await {
            Ok(map) => map,
            Err(e) => {
                warn!("npc.talk (кулдауны строк): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let now = crate::time::now_epoch();
        let ctx = context.line_ctx(&gate.available, &gate.active, &gate.cooldowns);
        let orders = order_views(pool, &entity.id).await;
        let content = self.state.content();
        let node = match content.dialogs.get(&entity.id) {
            Some(def) => {
                let root = def
                    .root
                    .clone()
                    .or_else(|| def.lines.first().map(|l| l.id.clone()))
                    .unwrap_or_default();
                // M18/F42: приветствие убрано (ADR-008) — окно открывается
                // сразу с корневой репликой.
                crate::dialogs::enter_node(def, &root, &ctx, now, &shown)
            }
            None => None,
        };
        if let Some((node, mark)) = &node {
            if *mark {
                if let Err(e) =
                    db::dialogs::mark_shown(pool, &char_id, &entity.id, &node.id, now).await
                {
                    // Показ уже уходит клиенту — кулдаун догонит в следующий раз.
                    warn!("npc.talk (отметка показа {}): {e}", node.id);
                }
            }
        }
        let node =
            serde_json::to_value(node.map(|(node, _)| node)).unwrap_or(serde_json::Value::Null);
        // M18/F44: обучение NPC из контента диалога (ADR-009) — список
        // навыков с ценой; у NPC без training — пустой массив.
        let training = self
            .state
            .content()
            .dialogs
            .get(&entity.id)
            .map(|def| {
                serde_json::to_value(&def.training).unwrap_or_else(|_| serde_json::json!([]))
            })
            .unwrap_or_else(|| serde_json::json!([]));
        // M21: профессии, которым обучает этот NPC (маркер trainer
        // сущности), с ценой `price_profession` — панель «Обучение»
        // учит и профессиям (изучение — cmd/craft.learn).
        let professions = {
            let marker = entity.extra.get("trainer");
            let ids: Vec<&str> = marker
                .and_then(|m| m.get("professions"))
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
                .unwrap_or_default();
            let price = marker
                .and_then(|m| m.get("price_profession"))
                .or_else(|| marker.and_then(|m| m.get("price")));
            let gold = price
                .and_then(|p| p.get("gold_base"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            ids.into_iter()
                .map(|id| serde_json::json!({ "id": id, "gold": gold }))
                .collect::<Vec<_>>()
        };
        // M43e: редкие рецепты, которые продаёт тренер
        // (`trainer.recipes = [{id, gold}]`) — с именами/рангом/статусом.
        let trainer_recipes = {
            let offers = entity
                .extra
                .get("trainer")
                .and_then(|m| m.get("recipes"))
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if offers.is_empty() {
                Vec::new()
            } else {
                let all = match db::craft::recipes(pool, None).await {
                    Ok(rows) => rows,
                    Err(e) => {
                        warn!("npc.talk (рецепты тренера): {e}");
                        return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                    }
                };
                let learned = match db::craft::learned_recipes(pool, &char_id).await {
                    Ok(ids) => ids,
                    Err(e) => {
                        warn!("npc.talk (изученные рецепты): {e}");
                        return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                    }
                };
                let prof_ranks = match db::professions::learned(pool, &char_id).await {
                    Ok(rows) => rows,
                    Err(e) => {
                        warn!("npc.talk (ранги профессий): {e}");
                        return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                    }
                };
                offers
                    .iter()
                    .filter_map(|offer| {
                        let id = offer.get("id")?.as_str()?;
                        let recipe = all.iter().find(|r| r.id == id)?;
                        // Тренер не продаёт рецепты выше текущего ранга.
                        let rank = prof_ranks
                            .iter()
                            .find(|(p, _, _, _)| p == &recipe.profession)
                            .map(|(_, _, rank, _)| *rank)
                            .unwrap_or(0);
                        if recipe.rank > rank {
                            return None;
                        }
                        Some(serde_json::json!({
                            "id": recipe.id,
                            "name": recipe.name,
                            "rank": recipe.rank,
                            "gold": offer.get("gold").and_then(|v| v.as_i64()).unwrap_or(0),
                            "learned": recipe.learned_by_default || learned.contains(&recipe.id),
                        }))
                    })
                    .collect::<Vec<_>>()
            }
        };
        vec![Self::ack_payload(
            seq,
            &serde_json::json!({
                "dialog": {
                    "id": entity.id,
                    "name": entity.name,
                },
                "node": node,
                "quests": gate.cards,
                "actions": actions,
                "training": training,
                "professions": professions,
                "recipes": trainer_recipes,
                "orders": orders,
            }),
        )]
    }

    /// `cmd/npc.reply` (M18/F37): ответ персонажа — переход по связи
    /// `node_id` → `reply_id`; у ответа без `next` диалог заканчивается
    /// (`{node: null}`). ack `{node: {...}|null, quests[]}` — список
    /// квестов освежается (приняли/сдали между открытиями).
    pub(super) async fn npc_reply(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<NpcReply>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let entity = match self.require_npc(seq, &cmd.entity_id).await {
            Ok(entity) => entity,
            Err(out) => return vec![out],
        };
        let content = self.state.content();
        let Some(def) = content.dialogs.get(&entity.id).cloned() else {
            return vec![Self::err(seq, ErrorCode::TargetGone, "диалога нет")];
        };
        let context = match self.dialog_context(&char_id, seq).await {
            Ok(context) => context,
            Err(out) => return vec![out],
        };
        let mut gate = match self.npc_quests(&char_id, &entity.id, seq).await {
            Ok(gate) => gate,
            Err(out) => return vec![out],
        };
        let pool = self.state.pool.clone();
        let shown = match db::dialogs::shown_lines(&pool, &char_id, &entity.id).await {
            Ok(map) => map,
            Err(e) => {
                warn!("npc.reply (кулдауны строк): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let now = crate::time::now_epoch();
        let ctx = context.line_ctx(&gate.available, &gate.active, &gate.cooldowns);

        // Валидация связи (stateless): строка → ответ → цель.
        let Some(node_line) = def.lines.iter().find(|line| line.id == cmd.node_id) else {
            return vec![Self::err(seq, ErrorCode::TargetGone, "нет такой строки")];
        };
        let Some(reply) = node_line
            .replies
            .iter()
            .find(|reply| reply.id == cmd.reply_id)
        else {
            return vec![Self::err(seq, ErrorCode::TargetGone, "нет такой реплики")];
        };
        if !crate::dialogs::reply_allowed(reply, &ctx) {
            return vec![Self::err(seq, ErrorCode::TargetGone, "реплика недоступна")];
        }
        let accept_quest = reply.accept_quest.clone();
        let complete_quest = reply.complete_quest.clone();
        let next_id = reply.next.clone();
        let quest_changed = accept_quest.is_some() || complete_quest.is_some();

        // M43e: реплика-взятие поручения / сдача у получателя.
        let mut extra_outs = Vec::new();
        if let Some(quest_id) = accept_quest {
            match self.accept_quest_by_id(seq, &char_id, &quest_id).await {
                Ok(events) => extra_outs.extend(events),
                Err(out) => return vec![out],
            }
        }
        if let Some(quest_id) = complete_quest {
            match self.complete_errand(seq, &char_id, &quest_id).await {
                Ok(events) => extra_outs.extend(events),
                Err(out) => return vec![out],
            }
        }
        // Состояние квестов могло измениться — свежий срез для узла/ack.
        if quest_changed {
            gate = match self.npc_quests(&char_id, &entity.id, seq).await {
                Ok(gate) => gate,
                Err(out) => return vec![out],
            };
        }
        let ctx = context.line_ctx(&gate.available, &gate.active, &gate.cooldowns);
        let node = match next_id {
            // Конец диалога — без следующего узла.
            None => serde_json::Value::Null,
            Some(next_id) => {
                let Some((view, mark)) =
                    crate::dialogs::enter_node(&def, &next_id, &ctx, now, &shown)
                else {
                    return vec![Self::err(seq, ErrorCode::TargetGone, "строка недоступна")];
                };
                if mark {
                    if let Err(e) =
                        db::dialogs::mark_shown(&pool, &char_id, &entity.id, &next_id, now).await
                    {
                        warn!("npc.reply (отметка показа {next_id}): {e}");
                    }
                }
                serde_json::to_value(&view).unwrap_or_default()
            }
        };
        let orders = order_views(&pool, &entity.id).await;
        let mut outs = vec![Self::ack_payload(
            seq,
            &serde_json::json!({ "node": node, "quests": gate.cards, "orders": orders }),
        )];
        outs.extend(extra_outs);
        outs
    }

    /// M43e: сдача поручения «отнести предмет» в диалоге получателя:
    /// проверка локации/предметов, списание, награда, state=done.
    async fn complete_errand(
        &mut self,
        seq: u32,
        char_id: &str,
        quest_id: &str,
    ) -> Result<Vec<Out>, Out> {
        let pool = self.state.pool.clone();
        let defs = match db::quests::defs(&pool).await {
            Ok(defs) => defs,
            Err(e) => {
                warn!("поручение (квесты): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        };
        let Some(def) = defs.iter().find(|d| d.0 == quest_id) else {
            return Err(Self::err(seq, ErrorCode::TargetGone, "квеста нет"));
        };
        let progress = match db::quests::progress(&pool, char_id).await {
            Ok(rows) => rows,
            Err(e) => {
                warn!("поручение (прогресс): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        };
        let Some((_, state, _)) = progress.iter().find(|(id, _, _)| id == quest_id) else {
            return Err(Self::err(seq, ErrorCode::TargetGone, "квест не взят"));
        };
        if state != "active" && state != "turn_in" {
            return Err(Self::err(seq, ErrorCode::Internal, "квест уже завершён"));
        }
        let location = self.current_location(char_id).await;
        let counts = match target_counts(&pool, char_id).await {
            Ok(counts) => counts,
            Err(e) => {
                warn!("поручение (предметы): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        };
        // Цели deliver: локация получателя и предметы; забираем всё в tx.
        let goals = def.3.as_array().cloned().unwrap_or_default();
        let mut take: Vec<(String, i64)> = Vec::new();
        for goal in &goals {
            let kind = goal.get("type").and_then(|v| v.as_str());
            if kind != Some("deliver") {
                continue;
            }
            let target = goal
                .get("target")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if target != location {
                return Err(Self::err(
                    seq,
                    ErrorCode::NotInLocation,
                    "предмет нужно отнести в другое место",
                ));
            }
            let item = goal
                .get("item")
                .and_then(|v| v.as_str())
                .unwrap_or(target)
                .to_string();
            let need = goal.get("need").and_then(|v| v.as_i64()).unwrap_or(1);
            let have = counts.get(&item).copied().unwrap_or(0);
            if have < need {
                return Err(Self::err(
                    seq,
                    ErrorCode::Ingredients,
                    format!("нужно {item} ×{need} (есть {have})"),
                ));
            }
            take.push((item, need));
        }
        if take.is_empty() {
            return Err(Self::err(
                seq,
                ErrorCode::Internal,
                "у квеста нет цели доставки",
            ));
        }
        let reward_xp = def.4.get("xp").and_then(|v| v.as_i64()).unwrap_or(0);
        let reward_items: Vec<(String, i64)> = def
            .4
            .get("items")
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
            .unwrap_or_default();
        let mut tx = match pool.begin().await {
            Ok(tx) => tx,
            Err(e) => {
                warn!("поручение (tx): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        };
        let mut item_events = Vec::new();
        for (item, need) in take {
            let changes = match db::items::consume_goal_item_tx(&mut tx, char_id, &item, need).await
            {
                Ok(Some(changes)) => changes,
                Ok(None) => {
                    return Err(Self::err(
                        seq,
                        ErrorCode::Ingredients,
                        format!("не хватает {item}"),
                    ));
                }
                Err(e) => {
                    warn!("поручение (списание {item}): {e}");
                    return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
                }
            };
            item_events.extend(changes);
        }
        if reward_xp > 0 {
            if let Err(e) = db::characters::add_xp_pool(&mut *tx, char_id, reward_xp).await {
                warn!("поручение (XP): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        }
        for (item_type, qty) in &reward_items {
            if let Err(e) = db::items::insert_by_type_tx(&mut tx, char_id, item_type, *qty).await {
                warn!("поручение (награда): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        }
        if let Err(e) = db::quests::set_state(&mut *tx, char_id, quest_id, "done").await {
            warn!("поручение (done): {e}");
            return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
        }
        if let Err(e) = db::quests::apply_unlocks(&mut tx, &def.4).await {
            warn!("поручение (unlocks): {e}");
            return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
        }
        if let Err(e) = tx.commit().await {
            warn!("поручение (commit): {e}");
            return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
        }
        let fresh = db::quests::progress(&pool, char_id)
            .await
            .unwrap_or_default();
        let row = fresh.iter().find(|(id, _, _)| id == quest_id);
        let state = db::quests::build_state(def, row);
        let mut outs = Self::money_events(item_events);
        outs.push(out_event(
            names::EVT_QUEST_UPDATED,
            None,
            serde_json::json!({ "quest": state }),
        ));
        if let Ok(Some(row)) = db::characters::get(&pool, char_id).await {
            if let Some(snap) = self.char.as_mut() {
                snap.xp_pool = row.xp_pool;
            }
        }
        Ok(outs)
    }
}
