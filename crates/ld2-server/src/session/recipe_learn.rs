//! M101: обучение рецепту у мастера профессии — за золото, без свитка.
//! Рецепт должен быть доступен по рангу и уровню профессии (как крафт).

use super::*;

use super::craft::CRAFT_LEVEL_GAP_MAX;
use crate::{db, trainers};
use ld2_protocol::cmd::CraftLearnRecipe;
use ld2_protocol::evt::CraftRecipeLearned;
use ld2_protocol::names;

impl Session {
    /// M101: мастер учит рецепту за золото, свитки остаются в магазине.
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
        let Some((_, _, rank, level)) = learned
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
        // M101: рецепт выше уровня профессии — как у крафта: не больше
        // чем на 24 уровня (иначе мастер не учит).
        if recipe.required_level.saturating_sub(level.max(1)) >= CRAFT_LEVEL_GAP_MAX {
            return vec![Self::err(
                seq,
                ErrorCode::LevelRequired,
                format!(
                    "нужен уровень {} профессии {}",
                    recipe.required_level, recipe.profession
                ),
            )];
        }
        // Цена — из прайса мастера в текущей локации.
        let gold = match trainers::recipe_price(pool, &location, &recipe.id, &self.state.content())
            .await
        {
            Ok(Some(gold)) => gold,
            Ok(None) => {
                return vec![Self::err(
                    seq,
                    ErrorCode::NoTrainer,
                    "здесь не обучают этому рецепту",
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
}
