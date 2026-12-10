//! Загрузка каталога `content/` (6 обязательных файлов) в [`GameContent`].
//!
//! Ошибки — [`ContentError`] без зависимости от БД: сервер сам решает,
//! как сообщить о них (сид/hot reload), редактор показывает в UI.

use std::path::Path;

use serde::Deserialize;

use crate::model::*;
use crate::ContentError;

/// Файлы каталога, участвующие в hot reload/верстке контента: 6
/// обязательных файлов сида + диалоги/магазины (читаются сервером/редактором
/// отдельно, но входят в «каталог контента» как единое целое) +
/// `creatures.json` (M63: определения НПС/монстров).
pub const CONTENT_FILES: [&str; 10] = [
    "locations.json",
    "creatures.json",
    "skills.json",
    "items.json",
    "professions.json",
    "recipes.json",
    "quests.json",
    "talents.json",
    "dialogs.json",
    "shops.json",
];

#[derive(Debug, Deserialize)]
pub(crate) struct LocationsRoot {
    pub(crate) locations: Vec<ContentLocation>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SkillsRoot {
    pub(crate) skills: Vec<ContentSkill>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ItemsRoot {
    pub(crate) items: Vec<ContentItemDef>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ProfessionsRoot {
    pub(crate) professions: Vec<ContentProfession>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RecipesRoot {
    pub(crate) recipes: Vec<ContentRecipe>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct QuestsRoot {
    pub(crate) quests: Vec<ContentQuest>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct TalentsRoot {
    #[serde(default)]
    pub(crate) trees: Vec<ContentTalentTree>,
}

/// M63: определения существ (`creatures.json`): НПС и монстры живут
/// отдельно от локаций; в локации — `def_id`, `respawn` и `drops`.
pub const CREATURES_FILE: &str = "creatures.json";

/// M97: деревья талантов — необязательный файл каталога (старые
/// каталоги без него грузятся с пустым списком деревьев).
pub const TALENTS_FILE: &str = "talents.json";

/// M101: тренировочные рецепты мастеров (файл необязателен).
pub const TRAINER_RECIPES_FILE: &str = "trainer_recipes.json";

/// Подмешать определения существ в локации: локальные поля важнее
/// определения (`respawn`/`drops`/`description`-переопределения),
/// `def_id` — ссылка, в снапшот не попадает.
pub(crate) fn merge_creature_defs(
    locations: &mut serde_json::Value,
    defs: &serde_json::Value,
) -> Result<(), ContentError> {
    let Some(defs) = defs.get("creatures").and_then(|v| v.as_array()) else {
        return Ok(());
    };
    let by_id: std::collections::HashMap<&str, &serde_json::Value> = defs
        .iter()
        .filter_map(|d| d.get("id").and_then(|v| v.as_str()).map(|id| (id, d)))
        .collect();
    let Some(locs) = locations
        .get_mut("locations")
        .and_then(|v| v.as_array_mut())
    else {
        return Ok(());
    };
    for loc in locs {
        let loc_id = loc
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        let Some(entities) = loc.get_mut("entities").and_then(|v| v.as_array_mut()) else {
            continue;
        };
        for ent in entities {
            let kind = ent.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            if kind != "monster" && kind != "npc" {
                continue;
            }
            let Some(def_id) = ent.get("def_id").and_then(|v| v.as_str()) else {
                continue;
            };
            let Some(def) = by_id.get(def_id) else {
                return Err(ContentError::Invalid(format!(
                    "локация {loc_id}: неизвестное определение существа {def_id}"
                )));
            };
            let mut merged = (*def).clone();
            if let (Some(dst), Some(src)) = (merged.as_object_mut(), ent.as_object()) {
                for (key, value) in src {
                    if key != "def_id" {
                        dst.insert(key.clone(), value.clone());
                    }
                }
            }
            *ent = merged;
        }
    }
    Ok(())
}

/// Загрузка обязательных файлов каталога (M27: `pub` — hot reload и
/// подкоманда `seed` переиспользуют её).
/// M97: только деревья талантов (`talents.json`, нет файла — пусто) —
/// серверу нужен каталог без полной перезагрузки/валидации контента.
pub fn load_talents(dir: &Path) -> Result<Vec<ContentTalentTree>, ContentError> {
    let path = dir.join(TALENTS_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(serde_json::from_str::<TalentsRoot>(&text)
            .map_err(|e| ContentError::Json(path, e))?
            .trees),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(ContentError::Io(path, e)),
    }
}

/// M109: каталог навыков (`skills.json`) — базовые активные приёмы.
pub fn load_skills(dir: &Path) -> Result<Vec<ContentSkill>, ContentError> {
    let path = dir.join("skills.json");
    let text = std::fs::read_to_string(&path).map_err(|e| ContentError::Io(path.clone(), e))?;
    Ok(serde_json::from_str::<SkillsRoot>(&text)
        .map_err(|e| ContentError::Json(path, e))?
        .skills)
}

/// M101: каталог тренировочных рецептов; файла нет → пусто (старый каталог).
pub fn load_trainer_recipes(dir: &Path) -> Result<Vec<ContentTrainerRecipes>, ContentError> {
    let path = dir.join(TRAINER_RECIPES_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(serde_json::from_str::<TrainerRecipesRoot>(&text)
            .map_err(|e| ContentError::Json(path, e))?
            .trainers),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(ContentError::Io(path, e)),
    }
}

pub fn load(dir: &Path) -> Result<GameContent, ContentError> {
    let read = |name: &str| -> Result<String, ContentError> {
        let path = dir.join(name);
        std::fs::read_to_string(&path).map_err(|e| ContentError::Io(path, e))
    };

    // M63: определения НПС/монстров подмешиваются в локации до
    // десериализации (в locations.json остаются `def_id`/`respawn`/`drops`).
    let mut locations_value: serde_json::Value = serde_json::from_str(&read("locations.json")?)
        .map_err(|e| ContentError::Json(dir.join("locations.json"), e))?;
    if let Ok(text) = read(CREATURES_FILE) {
        let defs: serde_json::Value = serde_json::from_str(&text)
            .map_err(|e| ContentError::Json(dir.join(CREATURES_FILE), e))?;
        merge_creature_defs(&mut locations_value, &defs)?;
    }
    let locations: LocationsRoot = serde_json::from_value(locations_value)
        .map_err(|e| ContentError::Json(dir.join("locations.json"), e))?;
    let skills: SkillsRoot = serde_json::from_str(&read("skills.json")?)
        .map_err(|e| ContentError::Json(dir.join("skills.json"), e))?;
    let items: ItemsRoot = serde_json::from_str(&read("items.json")?)
        .map_err(|e| ContentError::Json(dir.join("items.json"), e))?;
    let professions: ProfessionsRoot = serde_json::from_str(&read("professions.json")?)
        .map_err(|e| ContentError::Json(dir.join("professions.json"), e))?;
    let recipes: RecipesRoot = serde_json::from_str(&read("recipes.json")?)
        .map_err(|e| ContentError::Json(dir.join("recipes.json"), e))?;
    let quests: QuestsRoot = serde_json::from_str(&read("quests.json")?)
        .map_err(|e| ContentError::Json(dir.join("quests.json"), e))?;
    // M97: деревья талантов необязательны (старый каталог — без них).
    let talents: TalentsRoot = match read(TALENTS_FILE) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| ContentError::Json(dir.join(TALENTS_FILE), e))?,
        Err(_) => TalentsRoot { trees: Vec::new() },
    };
    // M101: каталог тренировочных рецептов необязателен.
    let trainer_recipes = load_trainer_recipes(dir)?;

    if locations.locations.is_empty() {
        return Err(ContentError::Empty(dir.to_path_buf()));
    }
    Ok(GameContent {
        locations: locations.locations,
        skills: skills.skills,
        items: items.items,
        professions: professions.professions,
        recipes: recipes.recipes,
        quests: quests.quests,
        talents: talents.trees,
        trainer_recipes,
    })
}
