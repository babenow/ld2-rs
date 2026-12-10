//! M97: валидация деревьев талантов (`content/talents.json`).

use crate::model::{ContentAbility, GameContent};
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

/// M109: активные приёмы — у навыка (базовый) и у таланта.
const KINDS: [&str; 4] = ["damage", "heal", "stun", "buff"];

/// Проверить один активный приём; `who` — контекст для сообщения.
fn validate_ability(
    who: &str,
    ability: &ContentAbility,
    skills: &HashSet<&str>,
    ids: &mut HashSet<String>,
    errors: &mut Vec<String>,
) {
    let at = format!("{who}/{}", ability.id);
    if ability.id.trim().is_empty() || ability.name.trim().is_empty() {
        errors.push(format!("{who}: пустой id или название приёма"));
    }
    if !ids.insert(ability.id.clone()) {
        errors.push(format!("{at}: дубликат id приёма"));
    }
    if !KINDS.contains(&ability.kind.as_str()) {
        errors.push(format!("{at}: неизвестный вид приёма {}", ability.kind));
    }
    if ability.cooldown_s <= 0.0 {
        errors.push(format!("{at}: cooldown_s должен быть > 0"));
    }
    if ability.cost < 0 {
        errors.push(format!("{at}: cost не может быть отрицательным"));
    }
    if ability.req_rank == 0 {
        errors.push(format!("{at}: req_rank должен быть >= 1"));
    }
    if let Some(profile) = &ability.profile {
        if !PROFILES.contains(&profile.as_str()) {
            errors.push(format!("{at}: неизвестный профиль {profile}"));
        }
    }
    for skill in ability.req_skills.keys() {
        if !skills.contains(skill.as_str()) {
            errors.push(format!("{at}: требование по неизвестному навыку {skill}"));
        }
    }
    match ability.kind.as_str() {
        "damage" | "stun" => {
            if ability.damage_mult <= 0.0 {
                errors.push(format!("{at}: damage_mult должен быть > 0"));
            }
        }
        "heal" => {
            if ability.heal_pct <= 0 {
                errors.push(format!("{at}: heal_pct должен быть > 0"));
            }
        }
        "buff" if ability.buff_pct <= 0 || ability.buff_s <= 0 => {
            errors.push(format!("{at}: buff_pct и buff_s должны быть > 0"));
        }
        _ => {}
    }
    if ability.kind == "stun" && !(1..=100).contains(&ability.stun_chance) {
        errors.push(format!("{at}: stun_chance должен быть 1..=100"));
    }
    if ability.kind == "stun" && ability.stun_s <= 0.0 {
        errors.push(format!("{at}: stun_s должен быть > 0"));
    }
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
    let skills: HashSet<&str> = content.skills.iter().map(|s| s.id.as_str()).collect();
    let mut ability_ids: HashSet<String> = HashSet::new();
    for skill in &content.skills {
        if let Some(active) = &skill.active {
            validate_ability(
                &format!("навык {}", skill.id),
                active,
                &skills,
                &mut ability_ids,
                errors,
            );
        }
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

        // M110: в ярусе несколько талантов (вариативность выбора).
        let mut per_tier: std::collections::BTreeMap<u32, usize> = Default::default();
        let mut active_count = 0usize;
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
            if talent.active.is_some() {
                active_count += 1;
                if talent.max_rank > 3 {
                    errors.push(format!("{who}: активный талант качается до 3"));
                }
            }
            *per_tier.entry(talent.tier).or_insert(0) += 1;
            // M109-fix: порог яруса — сумма max_rank предыдущих ярусов;
            // фиксированные 5·(ярус−1) делали глубокие ярусы недостижимыми.
            let expected: u32 = tree
                .talents
                .iter()
                .filter(|other| other.tier < talent.tier)
                .map(|other| other.max_rank)
                .sum();
            if talent.requires != expected {
                errors.push(format!(
                    "{who}: requires {} для яруса {} (ожидается {expected})",
                    talent.requires, talent.tier
                ));
            }
            if talent.effects.is_empty() && talent.active.is_none() {
                errors.push(format!("{who}: нет эффектов"));
            }
            if let Some(active) = &talent.active {
                validate_ability(&who, active, &skills, &mut ability_ids, errors);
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
        if active_count != 2 {
            errors.push(format!(
                "таланты: дерево {} — активных талантов {active_count} (нужно 2)",
                tree.id
            ));
        }
        // M110: в каждом ярусе минимум два таланта на выбор.
        for (tier, count) in &per_tier {
            if *count < 2 {
                errors.push(format!(
                    "таланты: дерево {} — в ярусе {tier} талантов {count} (нужно 2)",
                    tree.id
                ));
            }
        }
        // Ярусы должны идти подряд 1..N — пропуск делает дерево
        // недостижимым в середине (сервер всё равно проверит requires).
        let mut sorted: Vec<u32> = per_tier.keys().copied().collect();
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
            108,
            "двенадцать талантов на дерево"
        );
        for tree in &content.talents {
            let points: u32 = tree.talents.iter().map(|t| t.max_rank).sum();
            assert_eq!(points, 41, "ветка {} стоит 41 очко", tree.id);
            let mut tiers: std::collections::BTreeMap<u32, usize> = Default::default();
            for t in &tree.talents {
                *tiers.entry(t.tier).or_insert(0) += 1;
            }
            assert_eq!(tiers.len(), 6, "шесть ярусов в {}", tree.id);
            assert!(tiers.values().all(|n| *n >= 2), "варианты выбора в ярусах");
        }
        assert_eq!(
            content.skills.iter().filter(|s| s.active.is_some()).count(),
            7,
            "семь базовых приёмов"
        );
        for tree in &content.talents {
            assert_eq!(
                tree.talents.iter().filter(|t| t.active.is_some()).count(),
                2,
                "два активных таланта в дереве {}",
                tree.id
            );
        }
    }

    #[test]
    fn repository_talents_respect_tier_thresholds() {
        let content = repo_content();
        for tree in &content.talents {
            for talent in &tree.talents {
                let expected: u32 = tree
                    .talents
                    .iter()
                    .filter(|other| other.tier < talent.tier)
                    .map(|other| other.max_rank)
                    .sum();
                assert_eq!(
                    talent.requires, expected,
                    "{}/{}: порог яруса достижим",
                    tree.id, talent.id
                );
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
