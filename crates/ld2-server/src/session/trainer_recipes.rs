//! M101: тренировочные рецепты в диалоге мастера — из общего каталога
//! `content/trainer_recipes.json` по профессиям НПС, а не из списка в НПС.
//! Все мастера одной профессии учат одинаково, разница — `recipe_markup`.

use sqlx::PgPool;

use crate::db;
use crate::state::ContentState;

/// Список обучения для диалога: рецепты профессий НПС, доступные по
/// рангу и уровню, с ценой каталога × наценку мастера и пометкой «изучен»;
/// изученные идут в конце списка, внутри — по возрастанию ранга.
pub(super) async fn offers(
    pool: &PgPool,
    char_id: &str,
    professions: &[String],
    markup: f64,
    content: &ContentState,
) -> Result<Vec<serde_json::Value>, sqlx::Error> {
    let groups: Vec<_> = content
        .trainer_recipes
        .iter()
        .filter(|g| professions.iter().any(|p| p == &g.profession))
        .collect();
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let all = db::craft::recipes(pool, None).await?;
    let learned = db::craft::learned_recipes(pool, char_id).await?;
    let ranks = db::professions::learned(pool, char_id).await?;
    let mut list = groups
        .iter()
        .flat_map(|g| g.recipes.iter())
        .filter_map(|offer| {
            let recipe = all.iter().find(|r| r.id == offer.id)?;
            let (rank, level) = ranks
                .iter()
                .find(|(p, _, _, _)| p == &recipe.profession)
                .map(|(_, _, rank, level)| (*rank, *level))
                .unwrap_or((0, 0));
            if recipe.rank > rank {
                return None;
            }
            // M101: как и крафт — рецепт не выше чем на 24 уровня
            // профессии (иначе мастер ему не учит).
            if recipe.required_level.saturating_sub(level.max(1))
                >= super::craft::CRAFT_LEVEL_GAP_MAX
            {
                return None;
            }
            #[allow(clippy::cast_possible_truncation)]
            let gold = (offer.gold as f64 * markup).round() as i64;
            Some(serde_json::json!({
                "id": recipe.id,
                "name": recipe.name,
                "rank": recipe.rank,
                "gold": gold,
                "learned": recipe.learned_by_default || learned.contains(&recipe.id),
            }))
        })
        .collect::<Vec<_>>();
    // M101: сверху невыученные, изученные — в конце; внутри — по рангу
    // от низшего к высшему (порядок каталога сохраняется при равенстве).
    list.sort_by_key(|v| {
        (
            v["learned"].as_bool().unwrap_or(false),
            v["rank"].as_i64().unwrap_or(0),
        )
    });
    Ok(list)
}
