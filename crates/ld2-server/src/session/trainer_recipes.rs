//! M101: тренировочные рецепты в диалоге мастера — из общего каталога
//! `content/trainer_recipes.json` по профессиям НПС, а не из списка в НПС.
//! Все мастера одной профессии учат одинаково, разница — `recipe_markup`.

use sqlx::PgPool;

use crate::db;
use crate::state::ContentState;

/// Список обучения для диалога: рецепты профессий НПС не выше ранга
/// персонажа, с ценой каталога × наценку мастера и пометкой «изучен».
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
    Ok(groups
        .iter()
        .flat_map(|g| g.recipes.iter())
        .filter_map(|offer| {
            let recipe = all.iter().find(|r| r.id == offer.id)?;
            let rank = ranks
                .iter()
                .find(|(p, _, _, _)| p == &recipe.profession)
                .map(|(_, _, rank, _)| *rank)
                .unwrap_or(0);
            if recipe.rank > rank {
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
        .collect())
}
