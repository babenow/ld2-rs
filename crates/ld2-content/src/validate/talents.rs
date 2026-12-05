//! M97: валидация деревьев талантов (`content/talents.json`).

use crate::model::GameContent;
use std::collections::HashSet;

/// Профили-классы (совпадают с `ld2_server::consts::PROFILE_*`).
const PROFILES: [&str; 3] = ["warrior", "archer", "mage"];

/// Атрибуты персонажа — только плоские бонусы (`pct` не имеет смысла).
const ATTRS: [&str; 5] = ["str", "dex", "vit", "int", "spir"];

/// Параметры-пулы: процент от максимума.
const POOLS: [&str; 3] = ["hp", "mp", "resource"];

/// Производные характеристики `DerivedParams` (плоско/процентно).
const DERIVED: [&str; 18] = [
    "accuracy",
    "damage",
    "crit_chance",
    "crit_damage",
    "armor",
    "dodge",
    "parry_min",
    "parry_max",
    "parry_chance",
    "block_min",
    "block_max",
    "block_chance",
    "magic_defense",
    "magic_dodge",
    "magic_resist",
    "magic_dispel",
    "magic_crit_damage",
    "magic_crit_chance",
];

fn is_known_param(param: &str) -> bool {
    ATTRS.contains(&param) || POOLS.contains(&param) || DERIVED.contains(&param)
}

/// Проверить деревья талантов; ошибки — фатальные, предупреждения — нет.
pub(crate) fn validate(
    content: &GameContent,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    // Файла талантов может не быть (редактор контента его не ведёт) —
    // тогда проверять нечего; при наличии требуем полный набор.
    if content.talents.is_empty() {
        return;
    }
    let mut tree_by_profile: std::collections::BTreeMap<&str, usize> =
        std::collections::BTreeMap::new();
    let mut tree_ids: HashSet<&str> = HashSet::with_capacity(content.talents.len());
    let mut talent_ids: HashSet<&str> = HashSet::with_capacity(content.talents.len() * 6);

    for tree in &content.talents {
        if !tree_ids.insert(tree.id.as_str()) {
            errors.push(format!("таланты: дубликат дерева {}", tree.id));
        }
        if !PROFILES.contains(&tree.profile.as_str()) {
            errors.push(format!(
                "таланты: дерево {} — неизвестный профиль {}",
                tree.id, tree.profile
            ));
        }
        *tree_by_profile.entry(tree.profile.as_str()).or_insert(0) += 1;
        if tree.name.trim().is_empty() {
            errors.push(format!("таланты: дерево {} без названия", tree.id));
        }
        if tree.talents.is_empty() {
            errors.push(format!("таланты: дерево {} пустое", tree.id));
        }

        let mut tiers: HashSet<u32> = HashSet::with_capacity(tree.talents.len());
        for talent in &tree.talents {
            let who = format!("таланты: {}/{}", tree.id, talent.id);
            if !talent_ids.insert(talent.id.as_str()) {
                errors.push(format!("{who}: дубликат id таланта"));
            }
            if talent.name.trim().is_empty() {
                errors.push(format!("{who}: пустое название"));
            }
            if !(1..=5).contains(&talent.max_rank) {
                errors.push(format!("{who}: max_rank должен быть 1..=5"));
            }
            if !tiers.insert(talent.tier) {
                errors.push(format!("{who}: дубликат яруса {}", talent.tier));
            }
            let expected = 5 * talent.tier.saturating_sub(1);
            if talent.requires != expected {
                errors.push(format!(
                    "{who}: requires {} для яруса {} (ожидается {expected})",
                    talent.requires, talent.tier
                ));
            }
            if talent.effects.is_empty() {
                errors.push(format!("{who}: нет эффектов"));
            }
            let mut seen: HashSet<&str> = HashSet::new();
            for effect in &talent.effects {
                if !is_known_param(&effect.param) {
                    errors.push(format!("{who}: неизвестный параметр {}", effect.param));
                }
                if effect.value <= 0 {
                    errors.push(format!("{who}: значение {} <= 0", effect.param));
                }
                if effect.pct && ATTRS.contains(&effect.param.as_str()) {
                    errors.push(format!(
                        "{who}: атрибут {} не может быть процентным",
                        effect.param
                    ));
                }
                if !seen.insert(effect.param.as_str()) {
                    warnings.push(format!("{who}: параметр {} повторяется", effect.param));
                }
            }
        }
        // Ярусы должны идти подряд 1..N — пропуск делает дерево
        // недостижимым в середине (сервер всё равно проверит requires).
        let mut sorted: Vec<u32> = tree.talents.iter().map(|t| t.tier).collect();
        sorted.sort_unstable();
        if sorted.windows(2).any(|w| w[1] != w[0] + 1) {
            warnings.push(format!(
                "таланты: дерево {} — ярусы идут с пропуском",
                tree.id
            ));
        }
    }

    for profile in PROFILES {
        match tree_by_profile.get(profile).copied().unwrap_or(0) {
            3 => {}
            0 => errors.push(format!("таланты: у профиля {profile} нет деревьев")),
            n => warnings.push(format!(
                "таланты: у профиля {profile} {n} деревьев (ожидается 3)"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn repo_content() -> GameContent {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        crate::load(&dir).expect("контент репозитория загружается")
    }

    #[test]
    fn repository_talents_are_valid() {
        let content = repo_content();
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        validate(&content, &mut errors, &mut warnings);
        assert!(errors.is_empty(), "ошибки валидации талантов: {errors:?}");
        assert!(warnings.is_empty(), "предупреждения талантов: {warnings:?}");
        assert_eq!(content.talents.len(), 9, "три дерева на класс");
        assert_eq!(
            content
                .talents
                .iter()
                .map(|t| t.talents.len())
                .sum::<usize>(),
            54,
            "шесть талантов на дерево"
        );
    }

    #[test]
    fn repository_talents_respect_tier_thresholds() {
        let content = repo_content();
        for tree in &content.talents {
            for talent in &tree.talents {
                assert_eq!(talent.requires, 5 * (talent.tier - 1));
                assert!(talent.max_rank <= 5);
                for effect in &talent.effects {
                    assert!(is_known_param(&effect.param), "{}", effect.param);
                    assert!(effect.value > 0);
                }
            }
        }
    }

    /// Сломанное дерево: дубликат таланта и плохой профиль — ошибки.
    #[test]
    fn broken_talents_are_errors() {
        let mut content = repo_content();
        content.talents[0].profile = "rogue".into();
        content.talents[0].talents[1].id = content.talents[0].talents[0].id.clone();
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        validate(&content, &mut errors, &mut warnings);
        assert!(errors.iter().any(|e| e.contains("неизвестный профиль")));
        assert!(errors.iter().any(|e| e.contains("дубликат id таланта")));
    }
}
