//! Структурная валидация контента (дубликаты id, висячие выходы).
//!
//! Общая для сервера (сид/hot reload) и редактора: дубликаты id —
//! фатальны (upsert молча перетёр бы записи в БД), висячие выходы —
//! предупреждение (мерж карт может оставлять их временно).

use crate::model::GameContent;
use crate::ContentError;
use ld2_protocol::types::EntityKind;
mod items;
mod npc;
mod refs;
mod report;
mod talents;
mod trainer_recipes;

pub use items::*;
pub use npc::*;
pub use refs::*;
pub use report::*;

/// Валидация для сервера: `Err(Invalid)` при фатальных проблемах,
/// предупреждения — в лог.
pub fn validate(content: &GameContent) -> Result<(), ContentError> {
    let report = validate_report(content);
    for warning in &report.warnings {
        tracing::warn!("контент (не критично): {warning}");
    }
    if report.is_valid() {
        Ok(())
    } else {
        Err(ContentError::Invalid(report.errors.join("; ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ContentDialogs, ContentShops};
    use crate::{ContentDialogLine, ContentDialogReply};
    use std::path::Path;

    fn repo_content() -> GameContent {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        crate::load(&dir).expect("контент репозитория загружается")
    }

    /// E5: контент репозитория не имеет висячих ссылок.
    #[test]
    fn repository_references_are_clean() {
        let warnings = validate_references(&repo_content());
        assert!(warnings.is_empty(), "висячие ссылки: {warnings:?}");
    }

    /// E5: битая ссылка в квесте — предупреждение (не ошибка).
    #[test]
    fn broken_quest_references_are_warnings() {
        let mut content = repo_content();
        content.quests[0].giver = Some("npc_no_such".into());
        content.quests[0].goals[0].target = Some("m_no_such".into());
        content.quests[0].reward.rank_up = Some("no_profession".into());
        let warnings = validate_references(&content);
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("npc_no_such")));
        assert!(warnings.iter().any(|w| w.contains("m_no_such")));
        assert!(warnings.iter().any(|w| w.contains("no_profession")));
    }

    /// E5: ингредиент по `type` (flask) и по `id` (herb) — оба валидны;
    /// неизвестный предмет — предупреждение.
    #[test]
    fn recipe_inputs_accept_ids_and_types() {
        let mut content = repo_content();
        let index = content
            .recipes
            .iter()
            .position(|recipe| recipe.id == "rec_potion_heal")
            .expect("рецепт");
        content.recipes[index].inputs[0].item_type = "herb".into();
        content.recipes[index].output.item_type = "flask".into();
        assert!(
            validate_references(&content).is_empty(),
            "id и type валидны"
        );

        content.recipes[index].inputs[0].item_type = "no_such_item".into();
        let warnings = validate_references(&content);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("no_such_item"));
    }

    fn repo_npc() -> (ContentDialogs, ContentShops, GameContent) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let raw = crate::RawContent::load(&dir).expect("сырой контент");
        let dialogs = raw.typed_dialogs().expect("dialogs.json");
        let shops = raw.typed_shops().expect("shops.json");
        (dialogs, shops, repo_content())
    }

    /// E5.2: диалоги и магазины репозитория проходят ссылочную валидацию.
    #[test]
    fn repository_npc_content_is_clean() {
        let (dialogs, shops, content) = repo_npc();
        let report = validate_npc_content(&dialogs, &shops, &content);
        assert!(report.errors.is_empty(), "ошибки: {:?}", report.errors);
        assert!(
            report.warnings.is_empty(),
            "предупреждения: {:?}",
            report.warnings
        );
    }

    /// M104-fix: стол начертателя работает по профессии, без инструмента.
    #[test]
    fn scribe_station_and_recipes_need_no_tool() {
        let content = repo_content();
        let station = content
            .locations
            .iter()
            .flat_map(|location| &location.entities)
            .find(|entity| entity.id == "st_scribe")
            .expect("стол начертателя");
        assert!(
            station.extra.get("tool").is_none(),
            "станция не должна требовать инструмент"
        );
        for recipe in content
            .recipes
            .iter()
            .filter(|recipe| recipe.profession == "scribe")
        {
            assert!(
                recipe.tool.is_none(),
                "{} не должен требовать инструмент",
                recipe.id
            );
        }
    }

    /// E5.2: битые ссылки диалогов/магазинов — предупреждения (не ошибки).
    #[test]
    fn broken_npc_references_are_warnings() {
        let (mut dialogs, mut shops, content) = repo_npc();
        dialogs.npcs[0].root = Some("l_missing".into());
        dialogs.npcs[0].lines[0].quest = Some("q_missing".into());
        if let Some(reply) = dialogs.npcs[0].lines[0].replies.first_mut() {
            reply.next = Some("l_missing".into());
        }
        shops.npcs[0].currencies[0]
            .items
            .push("no_such_item".into());
        let report = validate_npc_content(&dialogs, &shops, &content);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let warnings = report.warnings.join("; ");
        for needle in ["l_missing", "q_missing", "no_such_item"] {
            assert!(warnings.contains(needle), "нет {needle}: {warnings}");
        }
    }

    /// E5.2: дубликаты строк и реплик в диалоге — фатальные ошибки.
    #[test]
    fn duplicate_dialog_ids_are_errors() {
        let (mut dialogs, shops, content) = repo_npc();
        let line_id = dialogs.npcs[0].lines[0].id.clone();
        let line_text = dialogs.npcs[0].lines[0].text.clone();
        dialogs.npcs[0].lines.push(ContentDialogLine {
            id: line_id,
            text: line_text,
            ..Default::default()
        });
        let reply_id = dialogs.npcs[0].lines[0]
            .replies
            .first()
            .map(|reply| reply.id.clone())
            .expect("у строки есть реплики");
        dialogs.npcs[0].lines[0].replies.push(ContentDialogReply {
            id: reply_id,
            ..Default::default()
        });
        let report = validate_npc_content(&dialogs, &shops, &content);
        assert_eq!(report.errors.len(), 2, "{:?}", report.errors);
        assert!(report.errors.iter().all(|error| error.contains("дубликат")));
    }

    /// E6.2: предметы репозитория проходят структурную валидацию.
    #[test]
    fn repository_items_are_clean() {
        let warnings = validate_items(&repo_content());
        assert!(warnings.is_empty(), "предметы: {warnings:?}");
    }

    /// E6.2: битые бонусы/статы/руны — предупреждения (не ошибки).
    #[test]
    fn broken_item_rules_are_warnings() {
        let mut content = repo_content();
        let axe = content
            .items
            .iter()
            .position(|item| item.id == "drakkar_axe")
            .expect("drakkar_axe");
        content.items[axe].rarity = "mythic".into();
        content.items[axe].bonuses[0].kind = "talent".into();
        content.items[axe].bonuses[1].value = 0;
        content.items[axe].bonuses[1].pct = true;
        let rune = content
            .items
            .iter()
            .position(|item| item.item_type == "rune")
            .expect("руна");
        content.items[rune].stats.remove("glyph");
        content.items[rune].stats.insert(
            "effect".into(),
            serde_json::json!({"kind": "burn", "duration_s": 6}),
        );
        let warnings = validate_items(&content);
        let joined = warnings.join("; ");
        for needle in ["mythic", "talent", "0", "glyph", "burn"] {
            assert!(joined.contains(needle), "нет {needle}: {joined}");
        }
    }

    /// M42: поля крита/перекрафта и вход по точному id парсятся, старый
    /// контент без них — валиден (дефолты).
    /// M101: рецепт не использует реагенты выше своего ранга — редкость
    /// реагента (common=1 … legendary=5) не выше ранга рецепта.
    #[test]
    fn recipes_use_reagents_not_above_rank() {
        let content = repo_content();
        let tier = |id: &str| {
            let rarity = content
                .items
                .iter()
                .find(|item| item.id == id)
                .map(|item| item.rarity.as_str());
            match rarity {
                Some("uncommon") => 2,
                Some("rare") => 3,
                Some("epic") => 4,
                Some("legendary") => 5,
                _ => 1,
            }
        };
        // M101: тир трав и эссенций задаёт ранг экстрактов: лунный цвет —
        // legendary, значит экстракт 5-го ранга (и свиток legendary).
        for (id, rank) in [
            ("rec_extract_1", 1),
            ("rec_extract_2", 2),
            ("rec_extract_3", 3),
            ("rec_extract_4", 4),
            ("rec_extract_5", 5),
        ] {
            let recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == id)
                .unwrap_or_else(|| panic!("нет рецепта {id}"));
            assert_eq!(recipe.rank, rank, "{id}: ранг по тиру травы");
        }
        for recipe in &content.recipes {
            for input in &recipe.inputs {
                let Some(id) = input.def_id.as_deref() else {
                    continue;
                };
                let reagent = tier(id);
                assert!(
                    reagent <= recipe.rank,
                    "{}: реагент {id} ранга {reagent} выше ранга рецепта {}",
                    recipe.id,
                    recipe.rank
                );
            }
        }
    }

    /// M103: обычные руны — белые, у каждой один уникальный глиф, а
    /// пассивный бонус на 1 больше камня того же ранга.
    #[test]
    fn runes_are_white_and_beat_gems_of_rank() {
        let content = repo_content();
        let mut glyphs = std::collections::BTreeSet::new();
        for item in content.items.iter().filter(|item| item.item_type == "rune") {
            assert_eq!(item.rarity, "common", "{}: руна должна быть белой", item.id);
            let glyph = item
                .stats
                .get("glyph")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            assert_eq!(glyph.chars().count(), 1, "{}: глиф — одна буква", item.id);
            assert!(
                glyphs.insert(glyph.to_string()),
                "{}: глиф {glyph} повторяется",
                item.id
            );
            let rank = item
                .stats
                .get("rank")
                .and_then(|value| value.as_u64())
                .unwrap_or(0);
            assert!((1..=4).contains(&rank), "{}: ранг 1..=4", item.id);
            let bonuses = item
                .stats
                .get("bonuses")
                .and_then(|value| value.as_array())
                .expect("stats.bonuses");
            for row in bonuses {
                let param = row.get("param").and_then(|value| value.as_str()).unwrap();
                let value = row.get("value").and_then(|value| value.as_i64()).unwrap();
                let gem_id = format!("gem_stone_{param}_{}", rank.min(3));
                let gem = content
                    .items
                    .iter()
                    .find(|gem| gem.id == gem_id)
                    .unwrap_or_else(|| panic!("{}: нет камня {gem_id}", item.id));
                let gem_value = gem.bonuses.first().map(|bonus| bonus.value).unwrap_or(0);
                assert!(
                    value > gem_value,
                    "{}: +{value} {param} должно быть больше {gem_id} (+{gem_value})",
                    item.id
                );
            }
        }
        assert_eq!(
            glyphs.len(),
            24,
            "24 руны (18 обычных + 6 великих) с уникальными глифами"
        );
        let words: Vec<_> = content
            .items
            .iter()
            .filter(|item| item.item_type == "rune_word")
            .collect();
        assert_eq!(words.len(), 6, "шесть рунных слов");
        for word in words {
            assert_eq!(word.rarity, "epic", "{}: слово эпическое", word.id);
            let rank = word.stats.get("rank").and_then(|value| value.as_u64());
            assert_eq!(rank, Some(5), "{}: слово 5 ранга", word.id);
            let sockets = word.stats.get("sockets").and_then(|value| value.as_u64());
            assert!(matches!(sockets, Some(2..=3)), "{}: 2–3 сокета", word.id);
            let runes = word.stats.get("runes").and_then(|value| value.as_array());
            assert_eq!(
                runes.map(Vec::len),
                sockets.map(|s| s as usize),
                "{}: руны=сокеты",
                word.id
            );
            let glyph = word
                .stats
                .get("glyph")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            assert!(
                (2..=3).contains(&glyph.chars().count()),
                "{}: глиф слова",
                word.id
            );
        }
    }

    #[test]
    fn recipe_quality_fields_and_input_id_round_trip() {
        let json = serde_json::json!({
            "id": "rec_x",
            "name": "Тест",
            "profession": "blacksmith",
            "inputs": [
                { "type": "gem", "id": "gem_stone_damage_2", "qty": 1 },
                { "type": "ore_copper", "qty": 4 }
            ],
            "output": { "type": "sword_x", "qty": 1 },
            "crit_output": "sword_x_q1",
            "quality_target": 1,
            "destroy_on_fail": true
        });
        let recipe: crate::model::ContentRecipe = serde_json::from_value(json).expect("рецепт M42");
        assert_eq!(
            recipe.inputs[0].def_id.as_deref(),
            Some("gem_stone_damage_2")
        );
        assert_eq!(recipe.crit_output.as_deref(), Some("sword_x_q1"));
        assert_eq!(recipe.quality_target, Some(1));
        assert!(recipe.destroy_on_fail);

        let legacy: crate::model::ContentRecipe = serde_json::from_value(serde_json::json!({
            "id": "rec_old",
            "name": "Старый",
            "profession": "blacksmith",
            "inputs": [{ "type": "ore_copper", "qty": 1 }],
            "output": { "type": "sword_old", "qty": 1 }
        }))
        .expect("старый рецепт");
        assert!(legacy.crit_output.is_none());
        assert!(legacy.quality_target.is_none());
        assert!(!legacy.destroy_on_fail);
        assert!(legacy.inputs[0].def_id.is_none());
    }

    /// M46: простые кузнечные рецепты «для прокачки» — дешёвые, все
    /// базовые (учатся сразу), зелёные вещи с бонусами из белых списков.
    #[test]
    fn blacksmith_simple_recipes_are_consistent() {
        let content = repo_content();
        /// id, вид, слот, редкость, уровень, ранг, слиток, число бонусов.
        type Simple = (
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            i32,
            i32,
            &'static str,
            usize,
        );
        let expected: [Simple; 27] = [
            (
                "dagger_copper",
                "weapon",
                "main_hand",
                "common",
                1,
                1,
                "copper",
                0,
            ),
            ("helm_copper", "armor", "head", "common", 1, 1, "copper", 0),
            (
                "gloves_copper",
                "armor",
                "gloves",
                "uncommon",
                3,
                1,
                "copper",
                1,
            ),
            ("boots_tin", "armor", "feet", "common", 10, 1, "tin", 0),
            (
                "bracers_tin",
                "armor",
                "bracers",
                "uncommon",
                10,
                1,
                "tin",
                1,
            ),
            (
                "buckler_tin",
                "shield",
                "off_hand",
                "uncommon",
                10,
                1,
                "tin",
                1,
            ),
            ("mace_tin", "weapon", "main_hand", "common", 25, 1, "tin", 0),
            (
                "pauldrons_tin",
                "armor",
                "shoulders",
                "uncommon",
                25,
                1,
                "tin",
                1,
            ),
            ("cloak_tin", "armor", "cloak", "uncommon", 25, 1, "tin", 1),
            (
                "sword_iron_short",
                "weapon",
                "main_hand",
                "common",
                50,
                1,
                "iron",
                0,
            ),
            ("legs_iron", "armor", "legs", "uncommon", 50, 1, "iron", 1),
            ("body_iron", "armor", "body", "uncommon", 50, 1, "iron", 1),
            (
                "axe_bronze",
                "weapon",
                "main_hand",
                "common",
                75,
                2,
                "bronze",
                0,
            ),
            (
                "helm_bronze",
                "armor",
                "head",
                "uncommon",
                75,
                2,
                "bronze",
                2,
            ),
            (
                "gauntlets_bronze",
                "armor",
                "gloves",
                "uncommon",
                75,
                2,
                "bronze",
                1,
            ),
            (
                "sword_silver",
                "weapon",
                "main_hand",
                "common",
                100,
                2,
                "silver",
                0,
            ),
            (
                "body_silver",
                "armor",
                "body",
                "uncommon",
                100,
                2,
                "silver",
                1,
            ),
            (
                "bracers_silver",
                "armor",
                "bracers",
                "uncommon",
                100,
                2,
                "silver",
                1,
            ),
            ("helm_gold", "armor", "head", "uncommon", 126, 3, "gold", 2),
            ("legs_gold", "armor", "legs", "uncommon", 126, 3, "gold", 1),
            (
                "buckler_gold",
                "shield",
                "off_hand",
                "uncommon",
                126,
                3,
                "gold",
                1,
            ),
            (
                "sword_platinum",
                "weapon",
                "main_hand",
                "common",
                150,
                4,
                "platinum",
                0,
            ),
            (
                "body_platinum",
                "armor",
                "body",
                "uncommon",
                150,
                4,
                "platinum",
                1,
            ),
            (
                "buckler_platinum",
                "shield",
                "off_hand",
                "uncommon",
                150,
                4,
                "platinum",
                1,
            ),
            (
                "helm_adamantite",
                "armor",
                "head",
                "uncommon",
                176,
                4,
                "adamantite",
                2,
            ),
            (
                "legs_adamantite",
                "armor",
                "legs",
                "uncommon",
                176,
                4,
                "adamantite",
                1,
            ),
            (
                "axe_adamantite",
                "weapon",
                "main_hand",
                "uncommon",
                176,
                4,
                "adamantite",
                1,
            ),
        ];
        let mut names = std::collections::HashSet::new();
        for (id, kind, slot, rarity, level, rank, ingot, bonuses) in expected {
            let item = content
                .items
                .iter()
                .find(|item| item.id == id)
                .unwrap_or_else(|| panic!("нет предмета {id}"));
            assert_eq!(item.item_type, kind, "{id}: тип");
            assert_eq!(item.slot.as_deref(), Some(slot), "{id}: слот");
            assert_eq!(item.rarity, rarity, "{id}: редкость");
            assert_eq!(
                item.requires.as_ref().and_then(|r| r.level),
                Some(level),
                "{id}: уровень"
            );
            assert!(names.insert(item.name.clone()), "{id}: имя не уникально");
            assert_eq!(item.bonuses.len(), bonuses, "{id}: число бонусов");
            for bonus in &item.bonuses {
                let valid = match bonus.kind.as_str() {
                    "attr" => super::items::ITEM_ATTRS.contains(&bonus.id.as_str()),
                    "param" => super::items::ITEM_PARAMS.contains(&bonus.id.as_str()),
                    _ => false,
                };
                assert!(valid, "{id}: бонус {} {}", bonus.kind, bonus.id);
                if bonus.pct {
                    assert_eq!(bonus.kind, "param", "{id}: pct только для param");
                }
            }
            let recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == format!("rec_forge_{id}"))
                .unwrap_or_else(|| panic!("нет рецепта rec_forge_{id}"));
            assert_eq!(recipe.profession, "blacksmith", "{id}: профессия");
            assert_eq!(recipe.rank, rank, "{id}: ранг рецепта");
            assert_eq!(
                recipe.required_level,
                u32::try_from(level).expect("уровень"),
                "{id}: уровень рецепта"
            );
            assert!(
                !recipe.learned_by_default,
                "{id}: M100 — рецепт продаётся свитком"
            );
            assert!(recipe.crit_output.is_none(), "{id}: без крита");
            let ingot_type = format!("ingot_{ingot}");
            assert!(
                recipe
                    .inputs
                    .iter()
                    .any(|input| input.item_type == ingot_type),
                "{id}: нет входа {ingot_type}"
            );
        }
    }

    /// M46b: простые ювелирные украшения — зелёные, без качества,
    /// слиток + сырой камень, рецепт учится сразу.
    #[test]
    fn jeweler_simple_recipes_are_consistent() {
        let content = repo_content();
        /// id, слот, уровень, ранг, слиток, число бонусов, сырой камень.
        type Simple = (
            &'static str,
            &'static str,
            i32,
            i32,
            &'static str,
            usize,
            &'static str,
        );
        let expected: [Simple; 12] = [
            ("ring_tin", "ring", 10, 1, "tin", 1, "raw_stone_dex"),
            ("amulet_tin", "amulet", 25, 1, "tin", 1, "raw_stone_vit"),
            ("ring_iron", "ring", 50, 2, "iron", 2, "raw_stone_str"),
            (
                "amulet_bronze",
                "amulet",
                75,
                2,
                "bronze",
                2,
                "raw_stone_vit",
            ),
            (
                "ring_silver_simple",
                "ring",
                100,
                3,
                "silver",
                1,
                "raw_stone_int",
            ),
            (
                "amulet_gold_simple",
                "amulet",
                126,
                3,
                "gold",
                2,
                "raw_stone_magic_resist",
            ),
            (
                "ring_platinum",
                "ring",
                150,
                4,
                "platinum",
                1,
                "raw_stone_int",
            ),
            (
                "amulet_platinum",
                "amulet",
                150,
                4,
                "platinum",
                2,
                "raw_stone_vit",
            ),
            (
                "ring_platinum_str",
                "ring",
                150,
                4,
                "platinum",
                2,
                "raw_stone_str",
            ),
            (
                "ring_adamantite",
                "ring",
                176,
                4,
                "adamantite",
                2,
                "raw_stone_str",
            ),
            (
                "amulet_adamantite",
                "amulet",
                176,
                4,
                "adamantite",
                2,
                "raw_stone_vit",
            ),
            (
                "ring_adamantite_int",
                "ring",
                176,
                4,
                "adamantite",
                2,
                "raw_stone_int",
            ),
        ];
        let mut names = std::collections::HashSet::new();
        for (id, slot, level, rank, ingot, bonuses, stone) in expected {
            let item = content
                .items
                .iter()
                .find(|item| item.id == id)
                .unwrap_or_else(|| panic!("нет предмета {id}"));
            assert_eq!(item.item_type, "armor", "{id}: тип");
            assert_eq!(item.slot.as_deref(), Some(slot), "{id}: слот");
            assert_eq!(item.rarity, "uncommon", "{id}: редкость");
            assert_eq!(
                item.requires.as_ref().and_then(|r| r.level),
                Some(level),
                "{id}: уровень"
            );
            assert!(names.insert(item.name.clone()), "{id}: имя не уникально");
            assert_eq!(item.bonuses.len(), bonuses, "{id}: число бонусов");
            for bonus in &item.bonuses {
                let valid = match bonus.kind.as_str() {
                    "attr" => super::items::ITEM_ATTRS.contains(&bonus.id.as_str()),
                    "param" => super::items::ITEM_PARAMS.contains(&bonus.id.as_str()),
                    _ => false,
                };
                assert!(valid, "{id}: бонус {} {}", bonus.kind, bonus.id);
                if bonus.pct {
                    assert_eq!(bonus.kind, "param", "{id}: pct только для param");
                }
            }
            let recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == format!("rec_jewel_{id}"))
                .unwrap_or_else(|| panic!("нет рецепта rec_jewel_{id}"));
            assert_eq!(recipe.profession, "jeweler", "{id}: профессия");
            assert_eq!(
                recipe.station.as_deref(),
                Some("jeweler_table"),
                "{id}: станок"
            );
            assert_eq!(
                recipe.tool.as_ref().map(|t| t.item_type.as_str()),
                Some("chisel")
            );
            assert_eq!(recipe.rank, rank, "{id}: ранг рецепта");
            assert_eq!(
                recipe.required_level,
                u32::try_from(level).expect("уровень"),
                "{id}: уровень рецепта"
            );
            assert!(!recipe.learned_by_default, "{id}: M100 — свиток");
            assert!(recipe.crit_output.is_none(), "{id}: без качества");
            let ingot_type = format!("ingot_{ingot}");
            assert!(
                recipe.inputs.iter().any(|input| {
                    input.item_type == ingot_type
                        || input.def_id.as_deref() == Some(ingot_type.as_str())
                }),
                "{id}: нет входа {ingot_type}"
            );
            assert!(
                recipe.inputs.iter().any(|input| input.item_type == stone),
                "{id}: нет входа {stone}"
            );
        }
    }

    /// M42b: у кузнечных изделий есть q0–q4, уникальные имена, базовый
    /// крит и рецепты перекрафта с камнями/боссовым материалом.
    #[test]
    fn blacksmith_quality_tree_is_consistent() {
        let content = repo_content();
        for base in ["sword_copper", "armor_bronze_forged", "shield_iron_forged"] {
            let mut names = std::collections::HashSet::new();
            for quality in 0..=4u8 {
                let id = if quality == 0 {
                    base.to_string()
                } else {
                    format!("{base}_q{quality}")
                };
                let item = content
                    .items
                    .iter()
                    .find(|item| item.id == id)
                    .unwrap_or_else(|| panic!("нет {id}"));
                assert_eq!(item.quality, quality, "{id}: quality");
                assert!(names.insert(item.name.clone()), "{id}: имя не уникально");
            }
            let base_recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == format!("rec_forge_{base}"))
                .unwrap_or_else(|| panic!("нет базового рецепта {base}"));
            assert_eq!(
                base_recipe.crit_output.as_deref(),
                Some(format!("{base}_q1").as_str()),
                "{base}: crit_output"
            );
            assert!(!base_recipe.destroy_on_fail, "{base}: база не уничтожает");
            for quality in 1..=4u8 {
                let recipe_id = format!("rec_forge_{base}_q{quality}");
                let recipe = content
                    .recipes
                    .iter()
                    .find(|recipe| recipe.id == recipe_id)
                    .unwrap_or_else(|| panic!("нет {recipe_id}"));
                assert_eq!(recipe.quality_target, Some(quality), "{recipe_id}");
                assert!(recipe.destroy_on_fail, "{recipe_id}: провал уничтожает");
                let previous = if quality == 1 {
                    base.to_string()
                } else {
                    format!("{base}_q{}", quality - 1)
                };
                assert!(
                    recipe
                        .inputs
                        .iter()
                        .any(|input| input.def_id.as_deref() == Some(previous.as_str())),
                    "{recipe_id}: нет входа {previous}"
                );
            }
        }
        let q4 = content
            .recipes
            .iter()
            .find(|recipe| recipe.id == "rec_forge_sword_copper_q4")
            .expect("q4 меча");
        assert!(
            q4.inputs
                .iter()
                .any(|input| input.def_id.as_deref() == Some("gem_stone_damage_3")),
            "нет камня v3"
        );
        assert!(
            q4.inputs
                .iter()
                .any(|input| input.def_id.as_deref() == Some("boss_core_copper")),
            "нет боссового материала"
        );
        assert!(
            content
                .recipes
                .iter()
                .any(|recipe| recipe.id == "rec_leather_pad"),
            "нет рецепта накладок"
        );
    }

    /// M91: у каждого предмета есть непустое описание — карточка в
    /// клиенте показывает именно его (`item_desc`).
    #[test]
    fn every_item_has_description() {
        let content = repo_content();
        for item in &content.items {
            assert!(
                !item.description.trim().is_empty(),
                "нет описания у предмета {}",
                item.id
            );
        }
    }

    /// M91: травы различаются именами и описаниями (не «Трава 2»).
    #[test]
    fn herbs_have_distinct_names() {
        let content = repo_content();
        let mut names = std::collections::HashSet::new();
        let mut herbs = 0;
        for item in content.items.iter().filter(|item| item.item_type == "herb") {
            herbs += 1;
            assert!(
                names.insert(item.name.clone()),
                "имя травы повторяется: {}",
                item.name
            );
        }
        assert!(herbs >= 5, "травы в контенте есть");
    }

    /// M91: у каждого НПС в `creatures.json` есть описание для
    /// осмотра (`creature_desc`).
    #[test]
    fn every_npc_has_description() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let raw =
            std::fs::read_to_string(dir.join("creatures.json")).expect("creatures.json читается");
        let json: serde_json::Value = serde_json::from_str(&raw).expect("JSON");
        let mut npcs = 0;
        for npc in json["creatures"].as_array().expect("creatures — массив") {
            if npc.get("kind").and_then(|v| v.as_str()) != Some("npc") {
                continue;
            }
            npcs += 1;
            let text = npc
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            assert!(!text.trim().is_empty(), "нет описания у НПС {}", npc["id"]);
        }
        assert!(npcs > 0, "НПС в контенте есть");
    }

    /// M91: у каждого НПС локации есть описание после слияния с
    /// определением существа (окно осмотра берёт `entity.extra`).
    #[test]
    fn every_location_npc_has_description() {
        let content = repo_content();
        let mut count = 0;
        for location in &content.locations {
            for entity in &location.entities {
                if entity.kind != ld2_protocol::types::EntityKind::Npc {
                    continue;
                }
                count += 1;
                let text = entity
                    .extra
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                assert!(
                    !text.trim().is_empty(),
                    "нет описания у НПС {} в локации {}",
                    entity.id,
                    location.id
                );
            }
        }
        assert!(count > 0, "НПС в локациях есть");
    }

    /// M86: кожевенное дело — тиры кожи, ветка качества брони
    /// (q0–q4), перекрафты с кожей старшего ранга и артефакт скребка.
    #[test]
    fn leatherworking_quality_tree_is_consistent() {
        let content = repo_content();
        for rank in 2..=5usize {
            let leather = format!("leather_q{rank}");
            let hide = format!("hide_q{rank}");
            let recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == format!("rec_lw_tan_{rank}"))
                .unwrap_or_else(|| panic!("нет рецепта rec_lw_tan_{rank}"));
            assert_eq!(recipe.profession, "leatherworking", "{rank}: профессия");
            assert_eq!(recipe.rank, i32::try_from(rank).expect("ранг"), "{rank}");
            assert!(
                recipe
                    .inputs
                    .iter()
                    .any(|input| input.def_id.as_deref() == Some(hide.as_str())),
                "{rank}: нет входа {hide}"
            );
            assert_eq!(recipe.output.item_type, leather, "{rank}: выход");
            assert!(
                content.items.iter().any(|item| item.id == leather),
                "нет предмета {leather}"
            );
        }
        let products = [
            ("armor_leather_vest", "rec_lw_leather_vest", "body"),
            ("leggings_leather", "rec_lw_leggings_leather", "legs"),
            ("boots_leather", "rec_lw_boots_leather", "feet"),
        ];
        for (base, recipe_base, slot) in products {
            let mut names = std::collections::HashSet::new();
            for quality in 0..=4u8 {
                let id = if quality == 0 {
                    base.to_string()
                } else {
                    format!("{base}_q{quality}")
                };
                let item = content
                    .items
                    .iter()
                    .find(|item| item.id == id)
                    .unwrap_or_else(|| panic!("нет {id}"));
                assert_eq!(item.item_type, "armor", "{id}: тип");
                assert_eq!(item.slot.as_deref(), Some(slot), "{id}: слот");
                assert_eq!(item.quality, quality, "{id}: качество");
                assert!(names.insert(item.name.clone()), "{id}: имя не уникально");
            }
            let base_recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == recipe_base)
                .unwrap_or_else(|| panic!("нет базового рецепта {recipe_base}"));
            assert_eq!(
                base_recipe.crit_output.as_deref(),
                Some(format!("{base}_q1").as_str()),
                "{base}: crit_output"
            );
            assert!(!base_recipe.destroy_on_fail, "{base}: база не уничтожает");
            // M100: все рецепты учатся свитками, «базовых бесплатных» нет.
            assert!(!base_recipe.learned_by_default, "{base}: только свиток");
            for quality in 1..=4u8 {
                let recipe_id = format!("{recipe_base}_q{quality}");
                let recipe = content
                    .recipes
                    .iter()
                    .find(|recipe| recipe.id == recipe_id)
                    .unwrap_or_else(|| panic!("нет {recipe_id}"));
                assert_eq!(recipe.quality_target, Some(quality), "{recipe_id}");
                assert!(recipe.destroy_on_fail, "{recipe_id}: провал уничтожает");
                assert!(!recipe.learned_by_default, "{recipe_id}: учится у тренера");
                let previous = if quality == 1 {
                    base.to_string()
                } else {
                    format!("{base}_q{}", quality - 1)
                };
                assert!(
                    recipe
                        .inputs
                        .iter()
                        .any(|input| input.def_id.as_deref() == Some(previous.as_str())),
                    "{recipe_id}: нет входа {previous}"
                );
                let tier = format!("leather_q{}", quality + 1);
                assert!(
                    recipe
                        .inputs
                        .iter()
                        .any(|input| input.def_id.as_deref() == Some(tier.as_str())),
                    "{recipe_id}: нет кожи {tier}"
                );
            }
        }
        let artifact = content
            .items
            .iter()
            .find(|item| item.id == "artifact_tanner")
            .expect("нет скребка кожевника");
        assert_eq!(artifact.item_type, "artifact");
        assert_eq!(artifact.slot.as_deref(), Some("artifact"));
        assert!(artifact.personal, "артефакт персональный");
    }

    /// M88: портняжное дело — ткачество тиров, ветки качества одежды,
    /// артефакт-веретено.
    #[test]
    fn tailoring_quality_tree_is_consistent() {
        let content = repo_content();
        let weave = [
            ("rec_tailor_weave_linen", 1, "cloth_linen", "wool"),
            ("rec_tailor_weave_silk", 2, "cloth_silk", "cloth_linen"),
            ("rec_tailor_weave_magic", 3, "cloth_magic", "cloth_silk"),
            ("rec_tailor_weave_rune", 4, "cloth_rune", "cloth_magic"),
            (
                "rec_tailor_weave_celestial",
                5,
                "cloth_celestial",
                "cloth_rune",
            ),
        ];
        for (rid, rank, out, mat) in weave {
            let recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == rid)
                .unwrap_or_else(|| panic!("нет рецепта {rid}"));
            assert_eq!(recipe.profession, "tailor", "{rid}: профессия");
            assert_eq!(recipe.rank, rank, "{rid}: ранг");
            assert_eq!(recipe.output.item_type, out, "{rid}: выход");
            assert!(
                recipe
                    .inputs
                    .iter()
                    .any(|input| input.def_id.as_deref() == Some(mat) || input.item_type == mat),
                "{rid}: нет входа {mat}"
            );
            assert!(
                content.items.iter().any(|item| item.id == out),
                "нет предмета {out}"
            );
        }
        for (base, slot) in [
            ("robe_linen", "body"),
            ("hat_wool", "head"),
            ("cloak_linen", "cloak"),
        ] {
            let mut names = std::collections::HashSet::new();
            for quality in 0..=4u8 {
                let id = if quality == 0 {
                    base.to_string()
                } else {
                    format!("{base}_q{quality}")
                };
                let item = content
                    .items
                    .iter()
                    .find(|item| item.id == id)
                    .unwrap_or_else(|| panic!("нет {id}"));
                assert_eq!(item.item_type, "armor", "{id}: тип");
                assert_eq!(item.slot.as_deref(), Some(slot), "{id}: слот");
                assert_eq!(item.quality, quality, "{id}: качество");
                assert!(names.insert(item.name.clone()), "{id}: имя не уникально");
            }
            let base_recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == format!("rec_tailor_{base}"))
                .unwrap_or_else(|| panic!("нет базового рецепта rec_tailor_{base}"));
            assert_eq!(
                base_recipe.crit_output.as_deref(),
                Some(format!("{base}_q1").as_str()),
                "{base}: crit_output"
            );
            assert!(!base_recipe.destroy_on_fail, "{base}: база не уничтожает");
            // M100: все рецепты учатся свитками, «базовых бесплатных» нет.
            assert!(!base_recipe.learned_by_default, "{base}: только свиток");
            for quality in 1..=4u8 {
                let recipe_id = format!("rec_tailor_{base}_q{quality}");
                let recipe = content
                    .recipes
                    .iter()
                    .find(|recipe| recipe.id == recipe_id)
                    .unwrap_or_else(|| panic!("нет {recipe_id}"));
                assert_eq!(recipe.quality_target, Some(quality), "{recipe_id}");
                assert!(recipe.destroy_on_fail, "{recipe_id}: провал уничтожает");
                assert!(!recipe.learned_by_default, "{recipe_id}: учится у тренера");
                let previous = if quality == 1 {
                    base.to_string()
                } else {
                    format!("{base}_q{}", quality - 1)
                };
                assert!(
                    recipe
                        .inputs
                        .iter()
                        .any(|input| input.def_id.as_deref() == Some(previous.as_str())),
                    "{recipe_id}: нет входа {previous}"
                );
                let cloth = ["cloth_silk", "cloth_magic", "cloth_rune", "cloth_celestial"]
                    [usize::from(quality) - 1];
                assert!(
                    recipe
                        .inputs
                        .iter()
                        .any(|input| input.def_id.as_deref() == Some(cloth)),
                    "{recipe_id}: нет ткани {cloth}"
                );
            }
        }
        let artifact = content
            .items
            .iter()
            .find(|item| item.id == "artifact_spindle")
            .expect("нет веретена мастера");
        assert_eq!(artifact.item_type, "artifact");
        assert_eq!(artifact.slot.as_deref(), Some("artifact"));
        assert!(artifact.personal, "артефакт персональный");
    }

    /// M89: начертание — пергамент и чернила q2–q5, три ветки свитков
    /// (мороз/огонь/шторм) с уроном, артефакт-перо.
    #[test]
    fn scribing_quality_tree_is_consistent() {
        let content = repo_content();
        for (rid, out, mat) in [
            ("rec_scribe_parchment", "parchment", "branches"),
            ("rec_scribe_parchment_q2", "parchment_q2", "parchment"),
            ("rec_scribe_parchment_q3", "parchment_q3", "parchment_q2"),
            ("rec_scribe_parchment_q4", "parchment_q4", "parchment_q3"),
            ("rec_scribe_parchment_q5", "parchment_q5", "parchment_q4"),
            ("rec_scribe_ink", "ink", "herb"),
            ("rec_scribe_ink_q2", "ink_q2", "ink"),
            ("rec_scribe_ink_q3", "ink_q3", "ink_q2"),
            ("rec_scribe_ink_q4", "ink_q4", "ink_q3"),
            ("rec_scribe_ink_q5", "ink_q5", "ink_q4"),
        ] {
            let recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == rid)
                .unwrap_or_else(|| panic!("нет рецепта {rid}"));
            assert_eq!(recipe.profession, "scribe", "{rid}: профессия");
            assert_eq!(recipe.output.item_type, out, "{rid}: выход");
            assert!(
                recipe
                    .inputs
                    .iter()
                    .any(|input| input.def_id.as_deref() == Some(mat) || input.item_type == mat),
                "{rid}: нет входа {mat}"
            );
            assert!(
                content.items.iter().any(|item| item.id == out),
                "нет предмета {out}"
            );
        }
        for (base, spell, school, damages, levels) in [
            (
                "scroll_frost",
                "frost_bolt",
                "frost",
                [9, 12, 16, 21, 27],
                1,
            ),
            ("scroll_fire", "fire_dart", "fire", [11, 15, 20, 26, 33], 10),
            (
                "scroll_storm",
                "storm_bolt",
                "storm",
                [13, 18, 24, 31, 40],
                20,
            ),
        ] {
            let mut names = std::collections::HashSet::new();
            for quality in 0..=4u8 {
                let id = if quality == 0 {
                    base.to_string()
                } else {
                    format!("{base}_q{quality}")
                };
                let item = content
                    .items
                    .iter()
                    .find(|item| item.id == id)
                    .unwrap_or_else(|| panic!("нет {id}"));
                assert_eq!(item.item_type, "scroll", "{id}: тип");
                assert_eq!(item.quality, quality, "{id}: качество");
                assert_eq!(
                    item.stats.get("spell").and_then(|v| v.as_str()),
                    Some(spell),
                    "{id}: заклинание"
                );
                assert_eq!(
                    item.stats.get("school").and_then(|v| v.as_str()),
                    Some(school),
                    "{id}: школа"
                );
                assert_eq!(
                    item.stats.get("damage").and_then(|v| v.as_i64()),
                    Some(damages[usize::from(quality)]),
                    "{id}: урон"
                );
                assert!(names.insert(item.name.clone()), "{id}: имя не уникально");
                assert_eq!(
                    item.requires.as_ref().and_then(|req| req.level),
                    Some(levels),
                    "{id}: уровень"
                );
            }
            let base_recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == format!("rec_{base}"))
                .unwrap_or_else(|| panic!("нет рецепта rec_{base}"));
            assert_eq!(
                base_recipe.crit_output.as_deref(),
                Some(format!("{base}_q1").as_str()),
                "{base}: crit_output"
            );
            assert!(!base_recipe.destroy_on_fail, "{base}: база не уничтожает");
            // M100: все рецепты учатся свитками, «базовых бесплатных» нет.
            assert!(!base_recipe.learned_by_default, "{base}: только свиток");
            for quality in 1..=4u8 {
                let recipe_id = format!("rec_{base}_q{quality}");
                let recipe = content
                    .recipes
                    .iter()
                    .find(|recipe| recipe.id == recipe_id)
                    .unwrap_or_else(|| panic!("нет {recipe_id}"));
                assert_eq!(recipe.quality_target, Some(quality), "{recipe_id}");
                assert!(recipe.destroy_on_fail, "{recipe_id}: провал уничтожает");
                assert!(!recipe.learned_by_default, "{recipe_id}: учится у тренера");
                let previous = if quality == 1 {
                    base.to_string()
                } else {
                    format!("{base}_q{}", quality - 1)
                };
                assert!(
                    recipe
                        .inputs
                        .iter()
                        .any(|input| input.def_id.as_deref() == Some(previous.as_str())),
                    "{recipe_id}: нет входа {previous}"
                );
                let tier = usize::from(quality) - 1;
                for material in ["parchment", "ink"] {
                    let id = format!("{material}_q{}", tier + 2);
                    assert!(
                        recipe
                            .inputs
                            .iter()
                            .any(|input| input.def_id.as_deref() == Some(id.as_str())),
                        "{recipe_id}: нет {id}"
                    );
                }
            }
        }
        let artifact = content
            .items
            .iter()
            .find(|item| item.id == "artifact_quill")
            .expect("нет пера архивариуса");
        assert_eq!(artifact.item_type, "artifact");
        assert_eq!(artifact.slot.as_deref(), Some("artifact"));
        assert!(artifact.personal, "артефакт персональный");
    }

    /// M87: алхимия — травы q2–q5 в логовах, эссенции, две ветки качества
    /// (лечение/мана), артефакт-куб и продажа перекрафтов у тренера.
    #[test]
    fn alchemy_quality_tree_is_consistent() {
        let content = repo_content();
        for rank in 2..=5usize {
            let herb = format!("herb_q{rank}");
            let item = content
                .items
                .iter()
                .find(|item| item.id == herb)
                .unwrap_or_else(|| panic!("нет травы {herb}"));
            assert_eq!(item.item_type, "herb", "{herb}: тип");
            let node = content
                .locations
                .iter()
                .flat_map(|location| location.entities.iter())
                .find(|node| node.extra.get("resource").and_then(|v| v.as_str()) == Some(&herb))
                .unwrap_or_else(|| panic!("нет узла травы {herb}"));
            assert_eq!(
                node.extra.get("min_rank").and_then(|v| v.as_u64()),
                Some(rank as u64),
                "{herb}: ранг узла"
            );
            let essence = format!("essence_q{rank}");
            assert!(
                content
                    .recipes
                    .iter()
                    .any(|recipe| recipe.id == format!("rec_alc_essence_{rank}")
                        && recipe.output.item_type == essence),
                "нет дистилляции {essence}"
            );
        }
        for (base, stat) in [("potion_heal", "heal"), ("potion_mana", "restore_mp")] {
            let mut names = std::collections::HashSet::new();
            for quality in 0..=4u8 {
                let id = if quality == 0 {
                    base.to_string()
                } else {
                    format!("{base}_q{quality}")
                };
                let item = content
                    .items
                    .iter()
                    .find(|item| item.id == id)
                    .unwrap_or_else(|| panic!("нет {id}"));
                assert_eq!(item.item_type, "potion", "{id}: тип");
                assert_eq!(item.quality, quality, "{id}: качество");
                assert!(item.stats.get(stat).is_some(), "{id}: нет stats.{stat}");
                assert!(names.insert(item.name.clone()), "{id}: имя не уникально");
            }
            let base_recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == format!("rec_{base}"))
                .unwrap_or_else(|| panic!("нет базового рецепта rec_{base}"));
            assert_eq!(base_recipe.profession, "alchemist");
            assert_eq!(
                base_recipe.crit_output.as_deref(),
                Some(base),
                "{base}: M94 — крит даёт вторую порцию"
            );
            // M100: все рецепты учатся свитками, «базовых бесплатных» нет.
            assert!(!base_recipe.learned_by_default, "{base}: только свиток");
            for quality in 1..=4u8 {
                let recipe_id = format!("rec_{base}_q{quality}");
                let recipe = content
                    .recipes
                    .iter()
                    .find(|recipe| recipe.id == recipe_id)
                    .unwrap_or_else(|| panic!("нет {recipe_id}"));
                assert_eq!(recipe.quality_target, Some(quality), "{recipe_id}");
                assert!(recipe.destroy_on_fail, "{recipe_id}: провал уничтожает");
                assert!(!recipe.learned_by_default, "{recipe_id}: учится у тренера");
                let previous = if quality == 1 {
                    base.to_string()
                } else {
                    format!("{base}_q{}", quality - 1)
                };
                let previous_input = recipe
                    .inputs
                    .iter()
                    .find(|input| input.def_id.as_deref() == Some(previous.as_str()))
                    .unwrap_or_else(|| panic!("{recipe_id}: нет входа {previous}"));
                assert_eq!(previous_input.qty, 3, "{recipe_id}: три {previous}");
                assert!(
                    recipe.inputs.iter().any(|input| input.def_id.as_deref()
                        == Some(format!("essence_q{}", quality + 1).as_str())),
                    "{recipe_id}: нет эссенции q{}",
                    quality + 1
                );
            }
        }
        // M92: эликсиры мастерства — +5/8/12/17/25 ко всем основным
        // характеристикам на 30 минут и покупные реагенты в рецептах.
        for recipe in content
            .recipes
            .iter()
            .filter(|recipe| recipe.profession == "alchemist")
        {
            // M94: крит есть только у напитков с колбой и без качества;
            // перекрафты и материалы не критуют.
            let flask = recipe.inputs.iter().any(|input| input.item_type == "flask");
            let expected =
                (recipe.quality_target.is_none() && flask && recipe.output.item_type != "material")
                    .then_some(recipe.output.item_type.as_str());
            assert_eq!(
                recipe.crit_output.as_deref(),
                expected,
                "{}: крит",
                recipe.id
            );
            // M95: стартовые рецепты не «выстреливают» опытом — даже с
            // премиумом 1.5× прирост держится ниже ~200 XP за порцию.
            if recipe.required_level <= 50 {
                assert!(
                    recipe.xp.profession <= 130,
                    "{}: слишком много опыта за порцию ({})",
                    recipe.id,
                    recipe.xp.profession
                );
            }
        }
        let reagents = ["reagent_amber", "reagent_crystal", "reagent_void_salt"];
        for rid in reagents {
            let def = content
                .items
                .iter()
                .find(|item| item.id == rid)
                .unwrap_or_else(|| panic!("нет реагента {rid}"));
            assert_eq!(def.item_type, "material", "{rid}: тип");
            assert!(def.gold_value >= 120, "{rid}: цена");
        }
        let mut elixir_values = Vec::new();
        for (tier, value) in (1u8..=5).zip([5i64, 8, 12, 17, 25]) {
            let id = format!("elixir_mastery_{tier}");
            let item = content
                .items
                .iter()
                .find(|item| item.id == id)
                .unwrap_or_else(|| panic!("нет {id}"));
            assert_eq!(item.item_type, "potion", "{id}: тип");
            let buff = item
                .stats
                .get("buff")
                .unwrap_or_else(|| panic!("{id}: нет stats.buff"));
            assert_eq!(
                buff.get("param").and_then(|v| v.as_str()),
                Some("main"),
                "{id}: param"
            );
            assert_eq!(buff.get("value").and_then(|v| v.as_i64()), Some(value));
            assert_eq!(
                buff.get("duration_s").and_then(|v| v.as_i64()),
                Some(1800),
                "{id}: 30 минут"
            );
            assert!(buff.get("value").is_some(), "{id}: характеристика эликсира");
            elixir_values.push(value);
            let recipe_id = format!("rec_{id}");
            let recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == recipe_id)
                .unwrap_or_else(|| panic!("нет {recipe_id}"));
            // M101: ранг поднимается до редкости реагентов, поэтому
            // эликсир ступени t может требовать ранг выше t.
            assert!(
                recipe.rank >= i32::from(tier) && recipe.rank <= 5,
                "{recipe_id}: ранг {}",
                recipe.rank
            );
            assert!(!recipe.learned_by_default, "{recipe_id}: у тренера");
            assert!(
                recipe.inputs.iter().any(|input| input
                    .def_id
                    .as_deref()
                    .is_some_and(|id| reagents.contains(&id))),
                "{recipe_id}: нет покупного реагента"
            );
        }
        assert!(
            elixir_values.windows(2).all(|pair| pair[0] < pair[1]),
            "эликсиры растут по ступеням"
        );
        let artifact = content
            .items
            .iter()
            .find(|item| item.id == "artifact_alembic")
            .expect("нет перегонного куба");
        assert_eq!(artifact.item_type, "artifact");
        assert_eq!(artifact.slot.as_deref(), Some("artifact"));
        assert!(artifact.personal, "артефакт персональный");

        // M90: колбы — расходник на зелье, стол без инструмента;
        // лаборатория алхимии — за дверью академии магии.
        for tier in 1..=5u8 {
            let flask = format!("flask_q{tier}");
            assert!(
                content.items.iter().any(|item| item.id == flask),
                "нет колбы {flask}"
            );
        }
        for recipe in content
            .recipes
            .iter()
            .filter(|r| r.profession == "alchemist")
        {
            assert!(recipe.tool.is_none(), "{}: инструмент у стола", recipe.id);
            if !recipe.id.starts_with("rec_potion") {
                continue;
            }
            // M93: у отваров ступень задаёт экстракт, иначе — суффикс качества.
            let extract_tier = [
                "extract_mint",
                "extract_yarrow",
                "extract_wormwood",
                "extract_centaury",
                "extract_moon",
            ]
            .iter()
            .position(|eid| {
                recipe
                    .inputs
                    .iter()
                    .any(|input| input.def_id.as_deref() == Some(eid))
            });
            let tier = extract_tier.map_or_else(
                || {
                    recipe
                        .id
                        .rsplit_once("_q")
                        .and_then(|(_, n)| n.parse::<u8>().ok())
                        .map_or(1, |q| q + 1)
                },
                |i| i as u8 + 1,
            );
            assert!(
                recipe
                    .inputs
                    .iter()
                    .any(|input| input.def_id.as_deref() == Some(format!("flask_q{tier}").as_str())),
                "{}: нет колбы q{tier}",
                recipe.id
            );
        }
        let lab = content
            .locations
            .iter()
            .find(|location| location.id == "l_alchemy")
            .expect("нет лаборатории");
        assert!(
            lab.entities.iter().any(|e| e.id == "st_alchemy_city"),
            "стол не в лаборатории"
        );
        let village = content
            .locations
            .iter()
            .find(|location| location.id == "l_village")
            .expect("нет деревни");
        assert!(
            !village.entities.iter().any(|e| e.id == "st_alchemy"),
            "стол остался в деревне"
        );
        let academy = content
            .locations
            .iter()
            .find(|location| location.id == "l_magic_academy")
            .expect("нет академии магии");
        assert!(
            academy.exits.iter().any(|exit| exit.to == "l_alchemy"),
            "из академии нет входа в лабораторию"
        );

        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let shops: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("shops.json")).expect("shops.json"),
        )
        .expect("shops.json JSON");
        let city = shops["npcs"]
            .as_array()
            .expect("npcs")
            .iter()
            .find(|npc| npc["id"] == "npc_city_elder")
            .expect("нет npc_city_elder");
        assert!(
            city["currencies"][0]["items"]
                .as_array()
                .expect("items")
                .iter()
                .any(|item| item == "artifact_alembic"),
            "куб не продаётся у городского старосты"
        );
        // M101: тренировочные рецепты — общий каталог по профессиям.
        let catalog: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("trainer_recipes.json"))
                .expect("trainer_recipes.json"),
        )
        .expect("trainer_recipes.json JSON");
        let alchemy = catalog["trainers"]
            .as_array()
            .expect("trainers")
            .iter()
            .find(|g| g["profession"] == "alchemist")
            .expect("нет группы алхимии");
        let heal = alchemy["recipes"]
            .as_array()
            .expect("recipes")
            .iter()
            .find(|r| r["id"] == "rec_potion_heal")
            .expect("М101: зелье лечения в обучении");
        assert_eq!(heal["gold"], 150, "базовая цена обучения");
        let items_doc: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("items.json")).expect("items.json"),
        )
        .expect("items.json JSON");
        let items = items_doc["items"].as_array().expect("items");
        for base in ["potion_heal", "potion_mana"] {
            for quality in 1..=4u8 {
                let id = format!("rec_{base}_q{quality}");
                let scroll = items
                    .iter()
                    .find(|it| it["stats"]["recipe_id"] == id.as_str())
                    .unwrap_or_else(|| panic!("M100: нет свитка для {id}"));
                assert_eq!(scroll["type"], "recipe", "M101: свиток-рецепт {id}: тип");
            }
        }
        for tier in 1..=5u8 {
            let id = format!("rec_elixir_mastery_{tier}");
            assert!(
                items
                    .iter()
                    .any(|it| it["stats"]["recipe_id"] == id.as_str()),
                "M100: нет свитка для {id}"
            );
        }
        // M93: экстракты каждой травы и отвары каждые пять уровней —
        // у ранга 1 нет «серой» зоны, где крафт не даёт опыта.
        let extracts = [
            ("extract_mint", 1u8),
            ("extract_yarrow", 2),
            ("extract_wormwood", 3),
            ("extract_centaury", 4),
            ("extract_moon", 5),
        ];
        let herbs = ["herb", "herb_q2", "herb_q3", "herb_q4", "herb_q5"];
        for (eid, tier) in extracts {
            let item = content
                .items
                .iter()
                .find(|item| item.id == eid)
                .unwrap_or_else(|| panic!("нет экстракта {eid}"));
            assert_eq!(item.item_type, "material", "{eid}: тип");
            let recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == format!("rec_extract_{tier}"))
                .unwrap_or_else(|| panic!("нет рецепта rec_extract_{tier}"));
            assert_eq!(recipe.output.item_type, eid, "rec_extract_{tier}: выход");
            assert!(
                !recipe.learned_by_default,
                "rec_extract_{tier}: M100 — свиток"
            );
            let herb = herbs[usize::from(tier) - 1];
            assert!(
                recipe
                    .inputs
                    .iter()
                    .any(|input| input.def_id.as_deref() == Some(herb)),
                "rec_extract_{tier}: нет травы {herb}"
            );
        }
        let tonic_levels: Vec<u32> = content
            .recipes
            .iter()
            .filter(|r| {
                r.profession == "alchemist" && r.id.starts_with("rec_potion_heal_tonic")
                    || r.profession == "alchemist"
                        && [
                            "rec_potion_mana_tonic",
                            "rec_potion_heal_strong",
                            "rec_potion_mana_strong",
                            "rec_potion_heal_greater",
                            "rec_potion_mana_greater",
                            "rec_potion_heal_superior",
                            "rec_potion_mana_superior",
                            "rec_potion_heal_ultimate",
                            "rec_potion_mana_ultimate",
                        ]
                        .contains(&r.id.as_str())
            })
            .map(|r| r.required_level)
            .collect();
        assert_eq!(tonic_levels.len(), 10, "десять отваров");
        let mut levels: Vec<u32> = content
            .recipes
            .iter()
            .filter(|r| r.profession == "alchemist" && r.rank == 1 && r.learned_by_default)
            .map(|r| r.required_level)
            .collect();
        levels.sort_unstable();
        levels.dedup();
        assert!(
            levels.windows(2).all(|pair| pair[1] - pair[0] <= 5),
            "дыра в прокачке алхимии: {levels:?}"
        );
        for (eid, tier) in extracts {
            let recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == format!("rec_elixir_mastery_{tier}"));
            if let Some(recipe) = recipe {
                assert!(
                    recipe
                        .inputs
                        .iter()
                        .any(|input| input.def_id.as_deref() == Some(eid)),
                    "rec_elixir_mastery_{tier}: нет экстракта {eid}"
                );
            }
        }
    }

    /// M44: у ювелирных изделий есть q0–q4, уникальные имена, бонус
    /// атрибута растёт со ступенью, базовый крит и перекрафты; q4 берёт
    /// камень v3 и боссовый материал. Артефакт-лупа — в контенте.
    #[test]
    fn jeweler_quality_tree_is_consistent() {
        let content = repo_content();
        let products = [
            (
                "ring_copper",
                "ring",
                "str",
                "gem_stone_str",
                "boss_core_copper",
            ),
            (
                "amulet_bronze_forged",
                "amulet",
                "vit",
                "gem_stone_vit",
                "boss_obsidian_scale",
            ),
            (
                "ring_silver_forged",
                "ring",
                "int",
                "gem_stone_int",
                "boss_deep_tear",
            ),
        ];
        for (base, slot, attr, gem, boss) in products {
            let mut names = std::collections::HashSet::new();
            let mut prev_attr = 0;
            for quality in 0..=4u8 {
                let id = if quality == 0 {
                    base.to_string()
                } else {
                    format!("{base}_q{quality}")
                };
                let item = content
                    .items
                    .iter()
                    .find(|item| item.id == id)
                    .unwrap_or_else(|| panic!("нет {id}"));
                assert_eq!(item.quality, quality, "{id}: quality");
                assert_eq!(item.item_type, "armor", "{id}: type");
                assert_eq!(item.slot.as_deref(), Some(slot), "{id}: slot");
                assert!(names.insert(item.name.clone()), "{id}: имя не уникально");
                let value = item
                    .bonuses
                    .iter()
                    .find(|bonus| bonus.kind == "attr" && bonus.id == attr)
                    .map(|bonus| bonus.value)
                    .unwrap_or_else(|| panic!("{id}: нет бонуса {attr}"));
                assert!(value > prev_attr, "{id}: бонус {attr} не растёт");
                prev_attr = value;
            }
            let base_recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == format!("rec_jewel_{base}"))
                .unwrap_or_else(|| panic!("нет базового рецепта {base}"));
            assert_eq!(base_recipe.profession, "jeweler", "{base}: профессия");
            assert_eq!(
                base_recipe.crit_output.as_deref(),
                Some(format!("{base}_q1").as_str()),
                "{base}: crit_output"
            );
            assert!(!base_recipe.destroy_on_fail, "{base}: база не уничтожает");
            assert_eq!(
                base_recipe
                    .tool
                    .as_ref()
                    .map(|tool| tool.item_type.as_str()),
                Some("chisel"),
                "{base}: нужен резец"
            );
            for quality in 1..=4u8 {
                let recipe_id = format!("rec_jewel_{base}_q{quality}");
                let recipe = content
                    .recipes
                    .iter()
                    .find(|recipe| recipe.id == recipe_id)
                    .unwrap_or_else(|| panic!("нет {recipe_id}"));
                assert_eq!(recipe.quality_target, Some(quality), "{recipe_id}");
                assert!(recipe.destroy_on_fail, "{recipe_id}: провал уничтожает");
                let previous = if quality == 1 {
                    base.to_string()
                } else {
                    format!("{base}_q{}", quality - 1)
                };
                assert!(
                    recipe
                        .inputs
                        .iter()
                        .any(|input| input.def_id.as_deref() == Some(previous.as_str())),
                    "{recipe_id}: нет входа {previous}"
                );
                let gem_tier = if quality == 4 { 3 } else { quality };
                assert!(
                    recipe.inputs.iter().any(|input| input.def_id.as_deref()
                        == Some(format!("{gem}_{gem_tier}").as_str())),
                    "{recipe_id}: нет камня ступени"
                );
                if quality == 4 {
                    assert!(
                        recipe
                            .inputs
                            .iter()
                            .any(|input| input.def_id.as_deref() == Some(boss)),
                        "{recipe_id}: нет боссового материала"
                    );
                }
            }
        }
        // M44b: посох (2 руки) и жезл (1 рука) — та же цепочка q0–q4,
        // оба rank 1, но посох дороже и сильнее по магии; дерево в
        // каждом рецепте (заказчик: «дерево у обоих»).
        let weapons = [
            (
                "staff_copper",
                "staff",
                2,
                "gem_stone_int",
                "boss_core_copper",
            ),
            (
                "wand_copper",
                "wand",
                1,
                "gem_stone_magic_crit_chance",
                "boss_deep_tear",
            ),
        ];
        let mut prices = std::collections::HashMap::new();
        for (base, item_type, hands, gem, boss) in weapons {
            let mut names = std::collections::HashSet::new();
            let mut prev_magic = 0;
            let mut prev_bonus = 0;
            for quality in 0..=4u8 {
                let id = if quality == 0 {
                    base.to_string()
                } else {
                    format!("{base}_q{quality}")
                };
                let item = content
                    .items
                    .iter()
                    .find(|item| item.id == id)
                    .unwrap_or_else(|| panic!("нет {id}"));
                assert_eq!(item.quality, quality, "{id}: quality");
                assert_eq!(item.item_type, item_type, "{id}: type");
                assert_eq!(item.slot.as_deref(), Some("main_hand"), "{id}: слот");
                assert_eq!(item.hands, Some(hands), "{id}: руки");
                assert!(names.insert(item.name.clone()), "{id}: имя не уникально");
                let magic = item
                    .stats
                    .get("magic")
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or_else(|| panic!("{id}: нет stats.magic"));
                assert!(magic >= prev_magic, "{id}: магия падает");
                assert!(magic > 0, "{id}: магия ноль");
                prev_magic = magic;
                let bonus = item
                    .bonuses
                    .iter()
                    .find(|bonus| bonus.kind == "attr" && bonus.id == "int")
                    .map(|bonus| bonus.value)
                    .unwrap_or_else(|| panic!("{id}: нет бонуса int"));
                assert!(bonus >= prev_bonus, "{id}: бонус int падает");
                prev_bonus = bonus;
                assert!(item.sockets > 0, "{id}: сокеты");
                assert_eq!(
                    item.rune_sockets,
                    Some(i32::try_from(item.sockets).expect("сокеты")),
                    "{id}: рунные сокеты (ADR-012)"
                );
                prices.insert(item.id.clone(), item.gold_value);
            }
            let base_recipe = content
                .recipes
                .iter()
                .find(|recipe| recipe.id == format!("rec_jewel_{base}"))
                .unwrap_or_else(|| panic!("нет базового рецепта {base}"));
            assert_eq!(base_recipe.profession, "jeweler", "{base}: профессия");
            assert_eq!(base_recipe.rank, 1, "{base}: база rank 1");
            assert_eq!(base_recipe.required_level, 1, "{base}: база с 1 уровня");
            assert_eq!(
                base_recipe.crit_output.as_deref(),
                Some(format!("{base}_q1").as_str()),
                "{base}: crit_output"
            );
            assert!(!base_recipe.destroy_on_fail, "{base}: база не уничтожает");
            assert!(
                base_recipe
                    .inputs
                    .iter()
                    .any(|input| input.item_type == "wood_oak"),
                "{base}: база без дерева"
            );
            for quality in 1..=4u8 {
                let recipe_id = format!("rec_jewel_{base}_q{quality}");
                let recipe = content
                    .recipes
                    .iter()
                    .find(|recipe| recipe.id == recipe_id)
                    .unwrap_or_else(|| panic!("нет {recipe_id}"));
                assert_eq!(recipe.quality_target, Some(quality), "{recipe_id}");
                assert!(recipe.destroy_on_fail, "{recipe_id}: провал уничтожает");
                let previous = if quality == 1 {
                    base.to_string()
                } else {
                    format!("{base}_q{}", quality - 1)
                };
                assert!(
                    recipe
                        .inputs
                        .iter()
                        .any(|input| input.def_id.as_deref() == Some(previous.as_str())),
                    "{recipe_id}: нет входа {previous}"
                );
                assert!(
                    recipe
                        .inputs
                        .iter()
                        .any(|input| input.item_type == "wood_oak"),
                    "{recipe_id}: перекрафт без дерева"
                );
                let gem_tier = if quality == 4 { 3 } else { quality };
                assert!(
                    recipe.inputs.iter().any(|input| input.def_id.as_deref()
                        == Some(format!("{gem}_{gem_tier}").as_str())),
                    "{recipe_id}: нет камня ступени"
                );
                if quality == 4 {
                    assert!(
                        recipe
                            .inputs
                            .iter()
                            .any(|input| input.def_id.as_deref() == Some(boss)),
                        "{recipe_id}: нет боссового материала"
                    );
                }
            }
        }
        // «Посох дороже»: на каждой ступени цена посоха выше жезла.
        for quality in 0..=4u8 {
            let suffix = if quality == 0 {
                String::new()
            } else {
                format!("_q{quality}")
            };
            let staff = prices[&format!("staff_copper{suffix}")];
            let wand = prices[&format!("wand_copper{suffix}")];
            assert!(
                staff > wand,
                "ступень {quality}: посох {staff} ≤ жезла {wand}"
            );
        }

        let loupe = content
            .items
            .iter()
            .find(|item| item.id == "artifact_loupe")
            .expect("нет лупы ювелира");
        assert_eq!(loupe.item_type, "artifact");
        assert_eq!(loupe.slot.as_deref(), Some("artifact"));
        assert!(loupe.personal, "лупа персональная");
    }

    /// M48: у каждого моба контента известная категория, и в контенте
    /// присутствуют все 8 категорий (заказчик: по 1–2 моба каждой).
    #[test]
    fn monster_categories_cover_all_kinds_and_are_known() {
        let content = repo_content();
        let mut seen: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        for loc in &content.locations {
            for entity in &loc.entities {
                if entity.kind != EntityKind::Monster {
                    continue;
                }
                let category = entity
                    .extra
                    .get("category")
                    .and_then(|value| value.as_str())
                    .unwrap_or_else(|| panic!("моб {} без категории", entity.id));
                assert!(
                    ld2_protocol::types::is_monster_category(category),
                    "моб {}: неизвестная категория {category}",
                    entity.id
                );
                seen.insert(category);
            }
        }
        let expected: std::collections::BTreeSet<&str> = ld2_protocol::types::MONSTER_CATEGORIES
            .into_iter()
            .collect();
        assert_eq!(seen, expected, "все категории монстров покрыты контентом");
    }

    /// M48: бонус `damage_vs` ссылается на известную категорию или `all`.
    #[test]
    fn damage_vs_bonuses_reference_known_categories() {
        let content = repo_content();
        for item in &content.items {
            for bonus in &item.bonuses {
                if bonus.kind != "damage_vs" {
                    continue;
                }
                assert!(
                    bonus.id == ld2_protocol::types::MONSTER_CATEGORY_ALL
                        || ld2_protocol::types::is_monster_category(&bonus.id),
                    "предмет {}: неизвестная категория {}",
                    item.id,
                    bonus.id
                );
            }
        }
    }

    /// M42: неизвестный `id` входа — предупреждение ссылочной проверки.
    #[test]
    fn unknown_input_id_is_warning() {
        let mut content = repo_content();
        content.recipes[0].inputs[0].def_id = Some("no_such_item".into());
        let warnings = validate_references(&content);
        assert!(
            warnings.iter().any(|w| w.contains("no_such_item")),
            "{warnings:?}"
        );
    }
}
