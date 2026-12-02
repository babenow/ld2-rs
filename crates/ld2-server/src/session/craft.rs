//! RF1p: ремесло (M23) — профессии, рецепты, изучение, сброс, ранг и
//! запуск работы.
//!
//! Методы `impl Session` переехали как есть; поля `Session` по-прежнему
//! приватны для модуля сессии.

use ld2_protocol::names;

use ld2_protocol::cmd::{
    CraftLearn, CraftLearnRecipe, CraftQueue, CraftRankUp, CraftRecipes, CraftReset, CraftStart,
};
use ld2_protocol::envelope::Envelope;
use ld2_protocol::evt::{CraftProfession, CraftRecipeLearned};
use ld2_protocol::types::{Entity, ProfessionSnapshot};
use ld2_protocol::ErrorCode;
use tracing::warn;

use super::rules::recipe_payload;
use super::{out_event, Out, Session};
use crate::content::ContentInput;
use crate::db;
use crate::trainers;

/// M43e: как у жилы — рецепт выше уровня профессии максимум на 24.
const CRAFT_LEVEL_GAP_MAX: i32 = 25;

/// M44: надетые артефакты качества — по одному на профессию.
///
/// Загружаются одним проходом по `QUALITY_ARTIFACTS`, чтобы список
/// рецептов не делал запрос на каждую строку.
pub(crate) struct QualityArtifacts {
    defs: Vec<&'static str>,
}

impl QualityArtifacts {
    /// Прочитать, какие артефакты качества надеты (ошибки БД → «нет»).
    pub(crate) async fn load(pool: &sqlx::PgPool, char_id: &str) -> Self {
        let mut defs = Vec::new();
        for def in crate::systems::QUALITY_ARTIFACTS {
            if db::items::has_equipped_def(pool, char_id, def)
                .await
                .unwrap_or(false)
            {
                defs.push(def);
            }
        }
        Self { defs }
    }

    /// Надет ли артефакт качества этой профессии.
    pub(crate) fn for_profession(&self, profession: &str) -> bool {
        crate::systems::quality_artifact(profession).is_some_and(|def| self.defs.contains(&def))
    }
}

impl Session {
    /// Профессия персонажа → снапшот §6 (`xp_to_next` из конфига, D25).
    pub(super) fn profession_snapshot(
        &self,
        id: &str,
        xp: i64,
        rank: i32,
        level: u32,
    ) -> ProfessionSnapshot {
        // M21: общая сборка (уровень/ранг/extra) — в systems.
        crate::systems::profession_snapshot(
            &self.state.config.gameplay.professions,
            id,
            xp,
            rank,
            level,
        )
    }

    /// `cmd/craft.list` (§7): мои профессии `{professions[]}`.
    pub(super) async fn craft_list(&mut self, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let rows = match db::professions::learned(&self.state.pool, &char_id).await {
            Ok(rows) => rows,
            Err(e) => {
                warn!("craft.list: {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let professions: Vec<ProfessionSnapshot> = rows
            .iter()
            .map(|(id, xp, rank, level)| self.profession_snapshot(id, *xp, *rank, *level as u32))
            .collect();
        vec![Self::ack_payload(
            seq,
            &serde_json::json!({ "professions": professions }),
        )]
    }

    /// `cmd/craft.recipes` (§7): список рецептов `{recipes[]}` (payload
    /// skills.md §5.4; фильтр по профессии опционален).
    pub(super) async fn craft_recipes(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<CraftRecipes>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let artifacts = QualityArtifacts::load(&self.state.pool, &char_id).await;
        let prof_levels = match db::professions::learned(&self.state.pool, &char_id).await {
            Ok(rows) => rows,
            Err(e) => {
                warn!("craft.recipes (уровни профессий): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let rows = match db::craft::recipes(&self.state.pool, cmd.profession.as_deref()).await {
            Ok(rows) => rows,
            Err(e) => {
                warn!("craft.recipes: {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        // M43e: редкие рецепты видны только после изучения (тренер/свиток).
        let learned_recipes = match db::craft::learned_recipes(&self.state.pool, &char_id).await {
            Ok(ids) => ids,
            Err(e) => {
                warn!("craft.recipes (изученные): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let rows: Vec<_> = rows
            .into_iter()
            .filter(|r| r.learned_by_default || learned_recipes.contains(&r.id))
            // M43e: окно конкретного верстака — только его рецепты.
            .filter(|r| {
                cmd.station
                    .as_deref()
                    .is_none_or(|station| r.station.as_deref() == Some(station))
            })
            .collect();
        let defs = match db::items::defs_all(&self.state.pool).await {
            Ok(defs) => defs,
            Err(e) => {
                warn!("craft.recipes (имена предметов): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let cfg = &self.state.config.gameplay.crafting;
        let def_of = |key: &str| {
            defs.iter()
                .find(|item| item.id == key || item.item_type == key)
        };
        let name_of = |key: &str| {
            def_of(key)
                .map(|item| item.name.clone())
                .unwrap_or_else(|| key.to_string())
        };
        let recipes: Vec<serde_json::Value> = rows
            .iter()
            .map(|recipe| {
                let mut payload = recipe_payload(recipe);
                if let Some(output) = payload.get_mut("output") {
                    let output_type = output
                        .get("type")
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    if let Some(item_type) = output_type {
                        let item_type = item_type.as_str();
                        output["name"] = serde_json::json!(name_of(item_type));
                        // M54e (заказчик): полная карточка результата для
                        // тултипа в правой колонке — тот же вид, что у
                        // предмета в рюкзаке.
                        if let Some(def) = def_of(item_type) {
                            output["detail"] = serde_json::json!({
                                "def_id": def.id,
                                "type": def.item_type,
                                "name": def.name,
                                "rarity": def.rarity,
                                "quality": def.quality,
                                "upgrade": def.upgrade,
                                "description": def.description,
                                "personal": def.personal,
                                "stats": def.stats,
                                "requires": def.requires,
                                "gold_value": def.gold_value,
                                "bonuses": def.bonuses,
                            });
                        }
                    }
                }
                if let Some(inputs) = payload.get_mut("inputs").and_then(|v| v.as_array_mut()) {
                    for input in inputs {
                        let key = input
                            .get("id")
                            .and_then(|v| v.as_str())
                            .or_else(|| input.get("type").and_then(|v| v.as_str()))
                            .unwrap_or_default();
                        if !key.is_empty() {
                            input["name"] = serde_json::json!(name_of(key));
                        }
                    }
                }
                // M43e: имя инструмента — для точной подсказки
                // «Нужен инструмент: Кузнечные клещи».
                if let Some(tool) = payload.get_mut("tool") {
                    if let Some(item_type) = tool.get("type").and_then(|v| v.as_str()) {
                        tool["name"] = serde_json::json!(name_of(item_type));
                    }
                }
                // M43e: шанс успеха зависит от уровня рецепта и профессии.
                let prof_level = prof_levels
                    .iter()
                    .find(|(id, _, _, _)| *id == recipe.profession)
                    .map(|(_, _, _, level)| (*level).max(0) as u32)
                    .unwrap_or(0);
                payload["success_chance"] =
                    serde_json::json!(crate::systems::craft_success_chance(
                        cfg,
                        recipe.required_level.max(1) as u32,
                        prof_level,
                    ));
                // M43e: эффективный опыт и цвет рецепта в списке.
                let xp_mult = crate::systems::craft_xp_multiplier(
                    recipe.required_level.max(1) as u32,
                    prof_level,
                );
                payload["xp"]["effective"] = serde_json::json!(crate::systems::craft_xp_gain(
                    i64::from(recipe.xp_profession),
                    recipe.required_level.max(1) as u32,
                    prof_level,
                ));
                payload["xp"]["multiplier"] = serde_json::json!(xp_mult);
                let target = recipe
                    .quality_target
                    .and_then(|q| u8::try_from(q).ok())
                    .filter(|q| *q > 0)
                    .or_else(|| recipe.crit_output.as_ref().map(|_| 1))
                    .unwrap_or(0);
                if target > 0 {
                    payload["quality_chance"] = serde_json::json!(crate::systems::quality_chance(
                        cfg,
                        target,
                        recipe.rank,
                        artifacts.for_profession(&recipe.profession),
                    ));
                }
                payload
            })
            .collect();
        vec![Self::ack_payload(
            seq,
            &serde_json::json!({ "recipes": recipes }),
        )]
    }

    /// `cmd/craft.learn` (§7): изучение профессии; лимит первичных —
    /// `profession_limit` (D25) → `E_PROFESSION_LIMIT`.
    pub(super) async fn craft_learn(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<CraftLearn>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        // Локация до заимствования pool (current_location требует &mut self).
        let location = self.current_location(&char_id).await;
        let pool = &self.state.pool;

        let prof_type = match sqlx::query_scalar::<_, String>(
            "SELECT prof_type FROM professions WHERE id = $1",
        )
        .bind(&cmd.profession_id)
        .fetch_optional(pool)
        .await
        {
            Ok(Some(t)) => t,
            Ok(None) => {
                return vec![Self::err(seq, ErrorCode::Profession, "нет такой профессии")];
            }
            Err(e) => {
                warn!("craft.learn (профессия): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        // Уже изучена → идемпотентный ack без повторной оплаты (§7, M14).
        // Профессии живут в character_professions, а не в character_skills.
        match db::professions::learned(pool, &char_id).await {
            Ok(rows) => {
                if let Some((_, xp, rank, level)) = rows
                    .into_iter()
                    .find(|(id, _, _, _)| id == &cmd.profession_id)
                {
                    let snapshot =
                        self.profession_snapshot(&cmd.profession_id, xp, rank, level as u32);
                    return vec![Self::ack_payload(
                        seq,
                        &serde_json::json!({ "profession": snapshot }),
                    )];
                }
            }
            Err(e) => {
                warn!("craft.learn (изученные): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        }

        // M14: обучение только у тренера в локации (E_NO_TRAINER).
        let Some(price) = (match trainers::trainer_price(
            pool,
            &location,
            trainers::TrainerKind::Profession,
            &cmd.profession_id,
        )
        .await
        {
            Ok(price) => price,
            Err(e) => {
                warn!("craft.learn (тренер): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        }) else {
            return vec![Self::err(
                seq,
                ErrorCode::NoTrainer,
                "здесь нет тренера по этой профессии",
            )];
        };

        if prof_type == "primary" {
            let limit = i64::from(self.state.config.gameplay.profession_limit);
            match db::professions::primary_count(pool, &char_id).await {
                Ok(count) if count >= limit => {
                    return vec![Self::err(
                        seq,
                        ErrorCode::ProfessionLimit,
                        format!("лимит первичных профессий: {limit}"),
                    )];
                }
                Ok(_) => {}
                Err(e) => {
                    warn!("craft.learn (счётчик): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            }
        }

        // M14: оплата тренеру (новая профессия — ранг 0 → базовая цена).
        let gold = trainers::gold_price(&price, 0);
        // F29a: оплата монетами — события списания в конце ответа.
        let money_events = match self.pay_trainer(seq, &char_id, &price, gold).await {
            Ok(events) => events,
            Err(e) => return vec![e],
        };

        match db::professions::learn(pool, &char_id, &cmd.profession_id).await {
            Ok(_) => {}
            Err(e) => {
                warn!("craft.learn: {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        }
        let snapshot = self.profession_snapshot(&cmd.profession_id, 0, 1, 0);
        let mut outs = vec![Self::ack_payload(
            seq,
            &serde_json::json!({ "profession": snapshot }),
        )];
        outs.push(out_event(
            names::EVT_CRAFT_PROFESSION,
            None,
            serde_json::to_value(CraftProfession {
                profession: snapshot,
                name: None,
                gain: None,
            })
            .unwrap_or_default(),
        ));
        outs.extend(money_events);
        outs
    }

    /// M43e: изучение редкого рецепта у тренера (`cmd/craft.learn_recipe`)
    /// — профессия изучена, ранг достаточен, золото по прайсу тренера;
    /// ack `{recipe_id, name}`, событие `evt/craft/recipe_learned`.
    pub(super) async fn craft_learn_recipe(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<CraftLearnRecipe>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let location = self.current_location(&char_id).await;
        let pool = &self.state.pool;
        let recipe = match db::craft::recipe(pool, &cmd.recipe_id).await {
            Ok(Some(recipe)) => recipe,
            Ok(None) => return vec![Self::err(seq, ErrorCode::ItemGone, "рецепта нет")],
            Err(e) => {
                warn!("craft.learn_recipe (рецепт): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        // Уже известен → идемпотентный ack без оплаты.
        let known = match db::craft::learned_recipes(pool, &char_id).await {
            Ok(ids) => ids,
            Err(e) => {
                warn!("craft.learn_recipe (изученные): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        if recipe.learned_by_default || known.contains(&recipe.id) {
            return vec![Self::ack_payload(
                seq,
                &serde_json::json!({ "recipe_id": recipe.id, "name": recipe.name }),
            )];
        }
        // Профессия изучена, ранг не ниже ранга рецепта.
        let learned = match db::professions::learned(pool, &char_id).await {
            Ok(rows) => rows,
            Err(e) => {
                warn!("craft.learn_recipe (профессии): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let Some((_, _, rank, _)) = learned
            .into_iter()
            .find(|(id, _, _, _)| id == &recipe.profession)
        else {
            return vec![Self::err(
                seq,
                ErrorCode::Profession,
                "профессия не изучена",
            )];
        };
        if rank < recipe.rank {
            return vec![Self::err(
                seq,
                ErrorCode::RankCap,
                format!("нужен ранг {} профессии", recipe.rank),
            )];
        }
        // Цена — из прайса тренера в текущей локации.
        let gold = match trainers::recipe_price(pool, &location, &recipe.id).await {
            Ok(Some(gold)) => gold,
            Ok(None) => {
                return vec![Self::err(
                    seq,
                    ErrorCode::NoTrainer,
                    "здесь не продают этот рецепт",
                )];
            }
            Err(e) => {
                warn!("craft.learn_recipe (тренер): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let price = trainers::TrainerPrice {
            gold_base: gold,
            gold_per_rank: 0,
            items: Vec::new(),
        };
        let money_events = match self.pay_trainer(seq, &char_id, &price, gold).await {
            Ok(events) => events,
            Err(e) => return vec![e],
        };
        if let Err(e) = db::craft::learn_recipe(pool, &char_id, &recipe.id).await {
            warn!("craft.learn_recipe (запись): {e}");
            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
        }
        let mut outs = vec![Self::ack_payload(
            seq,
            &serde_json::json!({ "recipe_id": recipe.id, "name": recipe.name }),
        )];
        outs.push(out_event(
            names::EVT_CRAFT_RECIPE_LEARNED,
            None,
            serde_json::to_value(CraftRecipeLearned {
                recipe_id: recipe.id,
                name: recipe.name,
                profession: recipe.profession,
            })
            .unwrap_or_default(),
        ));
        outs.extend(money_events);
        outs
    }

    /// Окно профессий: сброс изученной профессии — прогресс теряется,
    /// слот основной освобождается; ack несёт `profession_id`
    /// (`E_PROFESSION` — не изучена).
    pub(super) async fn craft_reset(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<CraftReset>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        match db::professions::forget(&self.state.pool, &char_id, &cmd.profession_id).await {
            Ok(true) => {
                // M43e: вместе с профессией забываются и её редкие рецепты.
                if let Err(e) =
                    db::craft::forget_recipes(&self.state.pool, &char_id, &cmd.profession_id).await
                {
                    warn!("craft.reset (рецепты): {e}");
                }
                vec![Self::ack_payload(
                    seq,
                    &serde_json::json!({ "profession_id": cmd.profession_id }),
                )]
            }
            Ok(false) => {
                vec![Self::err(
                    seq,
                    ErrorCode::Profession,
                    "профессия не изучена",
                )]
            }
            Err(e) => {
                warn!("craft.reset ({}): {e}", cmd.profession_id);
                vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")]
            }
        }
    }

    /// M21: повышение ранга **у тренера** (`cmd/craft.rank_up`) —
    /// уровень набран до границы (`E_LEVEL_REQUIRED`), высший ранг →
    /// `E_RANK_CAP`, золото по прогрессии `200 × 1.5^ранг`
    /// (`E_INGREDIENTS`); ack несёт `{profession}` + событие.
    pub(super) async fn craft_rank_up(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<CraftRankUp>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let location = self.current_location(&char_id).await;
        let pool = &self.state.pool;
        // Тренер по этой профессии в локации (E_NO_TRAINER).
        let trainer = match trainers::trainer_price(
            pool,
            &location,
            trainers::TrainerKind::Profession,
            &cmd.profession_id,
        )
        .await
        {
            Ok(price) => price,
            Err(e) => {
                warn!("rank_up (тренер): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        if trainer.is_none() {
            return vec![Self::err(
                seq,
                ErrorCode::NoTrainer,
                "здесь нет тренера по этой профессии",
            )];
        }
        // Изучена → (xp, rank, level).
        let learned = match db::professions::learned(pool, &char_id).await {
            Ok(rows) => rows,
            Err(e) => {
                warn!("rank_up (профессии): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let Some((_, xp, rank, level)) = learned
            .into_iter()
            .find(|(id, _, _, _)| id == &cmd.profession_id)
        else {
            return vec![Self::err(
                seq,
                ErrorCode::Profession,
                "профессия не изучена",
            )];
        };
        let cfg = &self.state.config.gameplay.professions;
        let rank_u32 = rank.max(1) as u32;
        if rank_u32 >= crate::systems::profession_rank_max(cfg) {
            return vec![Self::err(seq, ErrorCode::RankCap, "достигнут высший ранг")];
        }
        // M43e: допуск к следующему рангу — сданный квест Ракса, если
        // такой квест есть в контенте (легаси-профессии без квестов
        // повышаются только за золото).
        match db::quests::rank_unlock_status(
            pool,
            &char_id,
            &cmd.profession_id,
            i64::from(rank_u32 + 1),
        )
        .await
        {
            Ok(Some(true)) => {}
            Ok(Some(false)) => {
                return vec![Self::err(
                    seq,
                    ErrorCode::LevelRequired,
                    format!("сначала выполните поручение на ранг {}", rank_u32 + 1),
                )];
            }
            Ok(None) => {}
            Err(e) => {
                warn!("rank_up (допуск квеста): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        }
        // Граница следующего ранга: level ≥ rank × span.
        let need_level = rank_u32.saturating_mul(cfg.rank_span);
        if (level.max(0) as u32) < need_level {
            return vec![Self::err(
                seq,
                ErrorCode::LevelRequired,
                format!("нужен уровень {need_level} для ранга {}", rank_u32 + 1),
            )];
        }
        // Золото по прогрессии (200 × 1.5^ранг) — та же касса, что и
        // обучение (монеты-стаки, F29a).
        let cost = crate::systems::profession_rank_up_cost(cfg, rank_u32);
        let price = trainers::TrainerPrice {
            gold_base: cost,
            gold_per_rank: 0,
            items: Vec::new(),
        };
        let money_events = match self.pay_trainer(seq, &char_id, &price, cost).await {
            Ok(events) => events,
            Err(e) => return vec![e],
        };
        let new_rank = rank + 1;
        if let Err(e) =
            db::professions::grant_progress(pool, &char_id, &cmd.profession_id, xp, new_rank, level)
                .await
        {
            warn!("rank_up ({}): {e}", cmd.profession_id);
            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
        }
        let snapshot =
            self.profession_snapshot(&cmd.profession_id, xp, new_rank, level.max(0) as u32);
        let mut outs = vec![Self::ack_payload(
            seq,
            &serde_json::json!({ "profession": snapshot }),
        )];
        outs.push(out_event(
            names::EVT_CRAFT_PROFESSION,
            None,
            serde_json::to_value(CraftProfession {
                profession: snapshot,
                name: None,
                gain: None,
            })
            .unwrap_or_default(),
        ));
        outs.extend(money_events);
        outs
    }

    /// `cmd/craft.start` (§7): проверки (ранг/станок/инструмент/ингредиенты)
    /// → списание ингредиентов + джоб в БД (D27); итог — `evt/craft/result`
    /// по готовности (тик-луп). Ошибки: `E_RANK_CAP`, `E_STATION_REQUIRED`,
    /// `E_TOOL_MISSING`, `E_INGREDIENTS`.
    pub(super) async fn craft_start(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<CraftStart>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        if cmd.qty < 1 || cmd.qty > 100 {
            return vec![Self::err(
                seq,
                ErrorCode::Internal,
                "qty должно быть 1..=100",
            )];
        }
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let pool = self.state.pool.clone();

        let Some(recipe) = (match db::craft::recipe(&pool, &cmd.recipe_id).await {
            Ok(r) => r,
            Err(e) => {
                warn!("craft.start (рецепт): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        }) else {
            return vec![Self::err(seq, ErrorCode::ItemGone, "рецепта нет")];
        };

        // M43e: редкий рецепт должен быть изучен (базовые — всем).
        if !recipe.learned_by_default {
            let known = match db::craft::learned_recipes(&pool, &char_id).await {
                Ok(ids) => ids,
                Err(e) => {
                    warn!("craft.start (изученные рецепты): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            };
            if !known.contains(&recipe.id) {
                return vec![Self::err(seq, ErrorCode::Profession, "рецепт не изучен")];
            }
        }

        // Ранг профессии.
        let learned = match db::professions::learned(&pool, &char_id).await {
            Ok(rows) => rows,
            Err(e) => {
                warn!("craft.start (профессии): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let (prof_rank, prof_level) = learned
            .iter()
            .find(|(id, _, _, _)| *id == recipe.profession)
            .map(|(_, _, rank, level)| (*rank, *level))
            .unwrap_or((0, 0));
        if prof_rank < recipe.rank {
            return vec![Self::err(
                seq,
                ErrorCode::RankCap,
                format!("нужен ранг {} профессии {}", recipe.rank, recipe.profession),
            )];
        }
        // Уровень 0 — стартовый; рецепт выше уровня допускается с
        // падением шанса, но не более чем на 24 уровня (как жила).
        if recipe.required_level.saturating_sub(prof_level.max(1)) >= CRAFT_LEVEL_GAP_MAX {
            return vec![Self::err(
                seq,
                ErrorCode::LevelRequired,
                format!(
                    "нужен уровень {} профессии {}",
                    recipe.required_level, recipe.profession
                ),
            )];
        }

        // Станок: сущность с `extra.station` в текущей локации.
        if let Some(station) = recipe.station.as_deref() {
            let location = self.current_location(&char_id).await;
            let has_station = match db::locations::get(&pool, &location).await {
                Ok(Some(row)) => {
                    let entities: Vec<Entity> =
                        serde_json::from_value(row.entities.clone()).unwrap_or_default();
                    entities
                        .iter()
                        .any(|e| e.extra.get("station").and_then(|s| s.as_str()) == Some(station))
                }
                _ => false,
            };
            if !has_station {
                return vec![Self::err(
                    seq,
                    ErrorCode::StationRequired,
                    format!("нужен станок: {station}"),
                )];
            }
        }

        // Инструмент: предмет с `item_type` в инвентаре.
        if let Some(tool) = recipe.tool_type.as_deref() {
            let has_tool = match db::items::inventory_has_type(&pool, &char_id, tool).await {
                Ok(has) => has,
                Err(e) => {
                    warn!("craft.start (инструмент): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            };
            if !has_tool {
                return vec![Self::err(
                    seq,
                    ErrorCode::ToolMissing,
                    format!("нет инструмента: {tool}"),
                )];
            }
        }

        // Ингредиенты: qty × inputs.
        let inputs: Vec<ContentInput> =
            serde_json::from_value(recipe.inputs.clone()).unwrap_or_default();
        for input in &inputs {
            let need = input.qty * cmd.qty;
            let (have, label) = if let Some(def_id) = input.def_id.as_deref() {
                (
                    db::items::count_by_def(&pool, &char_id, def_id).await,
                    def_id,
                )
            } else {
                (
                    db::items::count_by_type(&pool, &char_id, &input.item_type).await,
                    input.item_type.as_str(),
                )
            };
            let have = match have {
                Ok(have) => have,
                Err(e) => {
                    warn!("craft.start (ингредиенты): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            };
            if have < need {
                return vec![Self::err(
                    seq,
                    ErrorCode::Ingredients,
                    format!("не хватает {label}: {have}/{need}"),
                )];
            }
        }
        let mut item_events = Vec::new();
        for input in &inputs {
            let need = input.qty * cmd.qty;
            let key = input.def_id.as_deref().unwrap_or(input.item_type.as_str());
            match crate::inventory::take_events(
                &self.state,
                &char_id,
                key,
                need,
                ld2_protocol::evt::ItemRemovalReason::Consumed,
            )
            .await
            {
                Ok(Some(events)) => item_events.extend(events),
                Ok(None) => {
                    return vec![Self::err(
                        seq,
                        ErrorCode::Ingredients,
                        format!("не хватает {key}"),
                    )];
                }
                Err(e) => {
                    warn!("craft.start (списание): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            }
        }

        // Джоб: материалы уже списаны, рестарт не теряет их (D27).
        // M42/M43: time_scale — тестовый/серверный множитель времени.
        let scale = self.state.config.gameplay.crafting.time_scale;
        let seconds = (f64::from(recipe.time_s) * scale).max(0.1);
        let finishes_at = crate::time::now_epoch() as f64 + seconds * cmd.qty as f64;
        if let Err(e) = db::craft::enqueue(&pool, &char_id, &recipe, cmd.qty, finishes_at).await {
            warn!("craft.start (джоб): {e}");
            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
        }
        let mut outs = vec![Self::ack_payload(seq, &serde_json::json!({}))];
        outs.extend(item_events.into_iter().map(Out::Text));
        outs
    }

    /// M43: очередь крафта — N предметов одного рецепта.
    pub(super) async fn craft_queue(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<CraftQueue>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        if cmd.qty < 1 || cmd.qty > 99 {
            return vec![Self::err(
                seq,
                ErrorCode::Internal,
                "qty должно быть 1..=99",
            )];
        }
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let busy = {
            let world = self.state.world.lock().expect("мир");
            world.craft_queue_of(&char_id).is_some()
        };
        if busy {
            return vec![Self::err(seq, ErrorCode::Busy, "крафт уже идёт")];
        }
        let recipe = match db::craft::recipe(&self.state.pool, &cmd.recipe_id).await {
            Ok(Some(recipe)) => recipe,
            Ok(None) => return vec![Self::err(seq, ErrorCode::ItemGone, "рецепта нет")],
            Err(e) => {
                warn!("craft.queue (рецепт): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        // M43e: редкий рецепт должен быть изучен (базовые — всем).
        if !recipe.learned_by_default {
            let known = match db::craft::learned_recipes(&self.state.pool, &char_id).await {
                Ok(ids) => ids,
                Err(e) => {
                    warn!("craft.queue (изученные рецепты): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            };
            if !known.contains(&recipe.id) {
                return vec![Self::err(seq, ErrorCode::Profession, "рецепт не изучен")];
            }
        }
        let learned = match db::professions::learned(&self.state.pool, &char_id).await {
            Ok(rows) => rows,
            Err(e) => {
                warn!("craft.queue (профессии): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let (prof_rank, prof_level) = learned
            .iter()
            .find(|(id, _, _, _)| *id == recipe.profession)
            .map(|(_, _, rank, level)| (*rank, *level))
            .unwrap_or((0, 0));
        if prof_rank < recipe.rank {
            return vec![Self::err(
                seq,
                ErrorCode::RankCap,
                format!("нужен ранг {} профессии {}", recipe.rank, recipe.profession),
            )];
        }
        // Уровень 0 — стартовый; рецепт выше уровня допускается с
        // падением шанса, но не более чем на 24 уровня (как жила).
        if recipe.required_level.saturating_sub(prof_level.max(1)) >= CRAFT_LEVEL_GAP_MAX {
            return vec![Self::err(
                seq,
                ErrorCode::LevelRequired,
                format!(
                    "нужен уровень {} профессии {}",
                    recipe.required_level, recipe.profession
                ),
            )];
        }
        let location = self.current_location(&char_id).await;
        if let Some(station) = recipe.station.as_deref() {
            let has_station = match db::locations::get(&self.state.pool, &location).await {
                Ok(Some(row)) => {
                    let entities: Vec<ld2_protocol::types::Entity> =
                        serde_json::from_value(row.entities.clone()).unwrap_or_default();
                    entities
                        .iter()
                        .any(|e| e.extra.get("station").and_then(|s| s.as_str()) == Some(station))
                }
                _ => false,
            };
            if !has_station {
                return vec![Self::err(
                    seq,
                    ErrorCode::StationRequired,
                    format!("нужен станок: {station}"),
                )];
            }
        }
        if let Some(tool) = recipe.tool_type.as_deref() {
            let has_tool = db::items::inventory_has_type(&self.state.pool, &char_id, tool)
                .await
                .unwrap_or(false);
            if !has_tool {
                return vec![Self::err(
                    seq,
                    ErrorCode::ToolMissing,
                    format!("нет инструмента: {tool}"),
                )];
            }
        }
        let events =
            match crate::tick::begin_queue(&self.state, &char_id, &recipe, cmd.qty as u32, 0).await
            {
                Ok(events) => events,
                Err(reason) if reason == "ingredients" => {
                    return vec![Self::err(
                        seq,
                        ErrorCode::Ingredients,
                        "не хватает материалов",
                    )];
                }
                Err(_) => {
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            };
        let mut outs = vec![Self::ack_payload(seq, &serde_json::json!({}))];
        outs.extend(events.into_iter().map(Out::Text));
        outs
    }

    /// M43: отменить очередь и вернуть материалы текущего крафта.
    pub(super) async fn craft_cancel(&mut self, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let mut outs = vec![Self::ack_payload(seq, &serde_json::json!({}))];
        if let Some(events) = crate::tick::cancel_queue(&self.state, &char_id, "cancelled").await {
            outs.extend(events.into_iter().map(Out::Text));
        }
        outs
    }
}
