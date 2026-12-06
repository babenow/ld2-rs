//! M101: каталог тренировочных рецептов мастеров — общий файл, а не
//! список в каждом НПС. Каждый рецепт контента должен быть ровно в одной
//! группе профессии, цена — положительная.

use std::collections::{HashMap, HashSet};

use super::*;

/// Проверить каталог `content/trainer_recipes.json`.
///
/// Пустой каталог допустим: так редактор (он файл не ведёт) и старые
/// каталоги не получают ложных ошибок.
pub(super) fn validate(
    content: &GameContent,
    problems: &mut Vec<String>,
    _warnings: &mut Vec<String>,
) {
    if content.trainer_recipes.is_empty() {
        return;
    }
    let professions: HashSet<&str> = content.professions.iter().map(|p| p.id.as_str()).collect();
    let recipes: HashMap<&str, &crate::model::ContentRecipe> =
        content.recipes.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut seen: HashSet<&str> = HashSet::new();
    for group in &content.trainer_recipes {
        if !professions.contains(group.profession.as_str()) {
            problems.push(format!(
                "тренировочные рецепты: неизвестная профессия {}",
                group.profession
            ));
        }
        for offer in &group.recipes {
            let Some(recipe) = recipes.get(offer.id.as_str()) else {
                problems.push(format!(
                    "тренировочные рецепты: неизвестный рецепт {}",
                    offer.id
                ));
                continue;
            };
            if recipe.profession != group.profession {
                problems.push(format!(
                    "тренировочные рецепты: {} — профессия {} в группе {}",
                    offer.id, recipe.profession, group.profession
                ));
            }
            if offer.gold <= 0 {
                problems.push(format!(
                    "тренировочные рецепты: у {} цена {}",
                    offer.id, offer.gold
                ));
            }
            if !seen.insert(offer.id.as_str()) {
                problems.push(format!("тренировочные рецепты: дубликат {}", offer.id));
            }
        }
    }
    for recipe in &content.recipes {
        if !seen.contains(recipe.id.as_str()) {
            problems.push(format!(
                "тренировочные рецепты: {} не в каталоге",
                recipe.id
            ));
        }
    }
}
