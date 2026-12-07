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
        if recipe.learned_by_default {
            continue;
        }
        if !seen.contains(recipe.id.as_str()) {
            problems.push(format!(
                "тренировочные рецепты: {} не в каталоге",
                recipe.id
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// M101: Ракша — мастер алхимии: маркер тренера с профессией
    /// `alchemist` и реплика «Обучение» в диалоге (раздел рецептов и
    /// обучение профессии).
    #[test]
    fn alchemist_teaches_through_dialog() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let creatures: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("creatures.json")).expect("creatures.json"),
        )
        .expect("creatures.json JSON");
        let npc = creatures["creatures"]
            .as_array()
            .expect("creatures")
            .iter()
            .find(|npc| npc["id"] == "npc_alchemist")
            .expect("нет npc_alchemist");
        assert!(
            npc["trainer"]["professions"]
                .as_array()
                .expect("professions")
                .iter()
                .any(|p| p == "alchemist"),
            "Ракша не обучает алхимии"
        );

        let dialogs: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("dialogs.json")).expect("dialogs.json"),
        )
        .expect("dialogs.json JSON");
        let npc = dialogs["npcs"]
            .as_array()
            .expect("npcs")
            .iter()
            .find(|npc| npc["id"] == "npc_alchemist")
            .expect("нет диалога npc_alchemist");
        let has_train = npc["lines"]
            .as_array()
            .expect("lines")
            .iter()
            .flat_map(|line| line["replies"].as_array().into_iter().flatten())
            .any(|reply| reply["action"] == "train");
        assert!(has_train, "у Ракши нет реплики «Обучение»");
    }
}
