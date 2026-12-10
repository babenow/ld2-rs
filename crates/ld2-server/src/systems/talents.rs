//! M97: таланты — чистые правила (очки, гейты, агрегация бонусов).
//!
//! Деревья — контент (`content/talents.json`, `ContentTalentTree`); здесь
//! нет БД и сети: сервер проверяет изучение и суммирует эффекты, клиент
//! получает готовый каталог в снапшоте.

use std::collections::BTreeMap;

use ld2_content::{ContentTalent, ContentTalentEffect, ContentTalentTree};

/// M97: таланты начинаются с 10 уровня (1 очко за каждый уровень).
pub const TALENT_FIRST_LEVEL: i64 = 10;

/// Очков талантов за уровень: `max(0, level − 9)`.
pub fn points_for_level(level: i64) -> i64 {
    (level - (TALENT_FIRST_LEVEL - 1)).max(0)
}

/// Сумма вложенных в дерево рангов (`character_talents` → `spent`).
/// M97: сколько из новых уровней дают очко талантов (с 10-го).
pub fn levels_with_talents(old_level: u32, new_level: u32) -> u32 {
    new_level.saturating_sub(old_level.max((TALENT_FIRST_LEVEL - 1) as u32))
}

pub fn spent_in_tree(learned: &[(String, u32)], tree: &ContentTalentTree) -> u32 {
    learned
        .iter()
        .filter(|(id, _)| tree.talents.iter().any(|t| &t.id == id))
        .map(|(_, rank)| *rank)
        .sum()
}

/// Найти дерево таланта по id.
pub fn tree_of<'a>(
    trees: &'a [ContentTalentTree],
    talent_id: &str,
) -> Option<(&'a ContentTalentTree, &'a ContentTalent)> {
    trees.iter().find_map(|tree| {
        tree.talents
            .iter()
            .find(|t| t.id == talent_id)
            .map(|t| (tree, t))
    })
}

/// Причина отказа `cmd/talent.learn`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LearnError {
    /// Таланта нет в контенте.
    Unknown,
    /// Дерево не профиля персонажа.
    Profile,
    /// Нет очков талантов.
    NoPoints,
    /// Ранг уже максимален.
    MaxRank,
    /// Ярус закрыт: нужно `need` очков в дереве, вложено `spent`.
    Tier { need: u32, spent: u32 },
}

/// Проверить изучение таланта (без БД).
///
/// Возвращает `(tree_id, новый_ранг)`; правила — как в WoW: ранг ≤
/// `max_rank`, ярус открыт при `requires` очках в дереве, профиль дерева
/// совпадает с профилем персонажа, очки тратятся по одному.
pub fn check_learn(
    trees: &[ContentTalentTree],
    profile: &str,
    points: i64,
    learned: &[(String, u32)],
    talent_id: &str,
) -> Result<(String, u32), LearnError> {
    let Some((tree, talent)) = tree_of(trees, talent_id) else {
        return Err(LearnError::Unknown);
    };
    if tree.profile != profile {
        return Err(LearnError::Profile);
    }
    if points <= 0 {
        return Err(LearnError::NoPoints);
    }
    let current = learned
        .iter()
        .find(|(id, _)| id == talent_id)
        .map(|(_, rank)| *rank)
        .unwrap_or(0);
    if current >= talent.max_rank {
        return Err(LearnError::MaxRank);
    }
    let spent = spent_in_tree(learned, tree);
    if spent < talent.requires {
        return Err(LearnError::Tier {
            need: talent.requires,
            spent,
        });
    }
    Ok((tree.id.clone(), current + 1))
}

/// Суммарные бонусы от изученных талантов.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TalentMods {
    /// Атрибуты (`str/dex/vit/int/spir`) — плоские бонусы.
    pub attrs: BTreeMap<String, i64>,
    /// Производные характеристики — плоские бонусы.
    pub flat: BTreeMap<String, i64>,
    /// Производные характеристики — проценты.
    pub pct: BTreeMap<String, i64>,
    /// `hp`/`mp`/`resource` — проценты от максимума.
    pub pools: BTreeMap<String, i64>,
}

impl TalentMods {
    fn add(&mut self, effect: &ContentTalentEffect, rank: u32) {
        let value = effect.value.saturating_mul(i64::from(rank));
        if effect.pct {
            if matches!(effect.param.as_str(), "hp" | "mp" | "resource") {
                let slot = self.pools.entry(effect.param.clone()).or_insert(0);
                *slot += value;
            } else {
                let slot = self.pct.entry(effect.param.clone()).or_insert(0);
                *slot += value;
            }
        } else if matches!(
            effect.param.as_str(),
            "str" | "dex" | "vit" | "int" | "spir"
        ) {
            let slot = self.attrs.entry(effect.param.clone()).or_insert(0);
            *slot += value;
        } else {
            let slot = self.flat.entry(effect.param.clone()).or_insert(0);
            *slot += value;
        }
    }

    /// Процент от пула (`hp`/`mp`/`resource`), 0 — без бонуса.
    pub fn pool_pct(&self, pool: &str) -> i64 {
        self.pools.get(pool).copied().unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.attrs.is_empty()
            && self.flat.is_empty()
            && self.pct.is_empty()
            && self.pools.is_empty()
    }
}

/// Суммировать эффекты изученных талантов (неизвестные id пропускаются —
/// контент могли пересобрать, очки вернёт сброс).
pub fn mods(trees: &[ContentTalentTree], learned: &[(String, u32)]) -> TalentMods {
    let mut mods = TalentMods::default();
    for (id, rank) in learned {
        if *rank == 0 {
            continue;
        }
        let Some((_, talent)) = tree_of(trees, id) else {
            continue;
        };
        for effect in &talent.effects {
            mods.add(effect, *rank);
        }
    }
    mods
}

/// Применить процент пула: `value + value·pct/100` (round, ≥ 0).
pub fn with_pool_pct(value: i64, pct: i64) -> i64 {
    if pct == 0 {
        return value.max(0);
    }
    ((value as f64) * (1.0 + pct as f64 / 100.0)).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(profile: &str, talents: Vec<ContentTalent>) -> ContentTalentTree {
        ContentTalentTree {
            id: format!("tree_{profile}"),
            profile: profile.into(),
            name: "Дерево".into(),
            talents,
            extra: Default::default(),
        }
    }

    fn talent(id: &str, tier: u32, requires: u32, max_rank: u32) -> ContentTalent {
        ContentTalent {
            id: id.into(),
            name: id.into(),
            max_rank,
            tier,
            requires,
            description: String::new(),
            active: None,
            effects: vec![ContentTalentEffect {
                param: "damage".into(),
                value: 2,
                pct: false,
                extra: Default::default(),
            }],
            extra: Default::default(),
        }
    }

    #[test]
    fn points_start_at_level_ten() {
        assert_eq!(points_for_level(1), 0);
        assert_eq!(levels_with_talents(9, 9), 0);
        assert_eq!(levels_with_talents(1, 2), 0, "до 10 уровня талантов нет");
        assert_eq!(levels_with_talents(9, 10), 1);
        assert_eq!(levels_with_talents(9, 12), 3);
        assert_eq!(levels_with_talents(10, 11), 1);
        assert_eq!(levels_with_talents(15, 20), 5);
        assert_eq!(points_for_level(9), 0);
        assert_eq!(points_for_level(10), 1);
        assert_eq!(points_for_level(11), 2);
        assert_eq!(points_for_level(60), 51);
        assert_eq!(points_for_level(0), 0);
    }

    #[test]
    fn learn_checks_tier_rank_profile_and_points() {
        let trees = vec![tree(
            "warrior",
            vec![talent("a", 1, 0, 2), talent("b", 2, 5, 1)],
        )];
        let none: Vec<(String, u32)> = vec![];
        assert_eq!(
            check_learn(&trees, "warrior", 1, &none, "a").unwrap(),
            ("tree_warrior".into(), 1)
        );
        assert_eq!(
            check_learn(&trees, "warrior", 1, &none, "b"),
            Err(LearnError::Tier { need: 5, spent: 0 })
        );
        assert_eq!(
            check_learn(&trees, "mage", 1, &none, "a"),
            Err(LearnError::Profile)
        );
        assert_eq!(
            check_learn(&trees, "warrior", 0, &none, "a"),
            Err(LearnError::NoPoints)
        );
        assert_eq!(
            check_learn(&trees, "warrior", 1, &[("a".into(), 2)], "a"),
            Err(LearnError::MaxRank)
        );
        assert_eq!(
            check_learn(&trees, "warrior", 1, &none, "nope"),
            Err(LearnError::Unknown)
        );
        // 5 очков в дереве открывают второй ярус.
        let learned = vec![("a".into(), 2), ("a2".into(), 3)];
        let trees = vec![tree(
            "warrior",
            vec![
                talent("a", 1, 0, 2),
                talent("a2", 1, 0, 3),
                talent("b", 2, 5, 1),
            ],
        )];
        assert_eq!(
            check_learn(&trees, "warrior", 1, &learned, "b").unwrap(),
            ("tree_warrior".into(), 1)
        );
    }

    #[test]
    fn mods_scale_with_rank_and_split_pools() {
        let trees = vec![tree(
            "warrior",
            vec![
                talent("a", 1, 0, 3),
                ContentTalent {
                    active: None,
                    effects: vec![
                        ContentTalentEffect {
                            param: "hp".into(),
                            value: 2,
                            pct: true,
                            extra: Default::default(),
                        },
                        ContentTalentEffect {
                            param: "str".into(),
                            value: 1,
                            pct: false,
                            extra: Default::default(),
                        },
                    ],
                    ..talent("s", 1, 0, 2)
                },
            ],
        )];
        let learned = vec![("a".into(), 2), ("s".into(), 1)];
        let mods = mods(&trees, &learned);
        assert_eq!(mods.flat.get("damage"), Some(&4));
        assert_eq!(mods.pools.get("hp"), Some(&2));
        assert_eq!(mods.attrs.get("str"), Some(&1));
        assert_eq!(with_pool_pct(100, 2), 102);
        assert_eq!(with_pool_pct(101, 2), 103);
        assert_eq!(with_pool_pct(100, 0), 100);
    }

    #[test]
    fn spent_in_tree_counts_only_known_talents() {
        let trees = [tree("warrior", vec![talent("a", 1, 0, 5)])];
        let learned = vec![("a".into(), 2), ("ghost".into(), 9)];
        assert_eq!(spent_in_tree(&learned, &trees[0]), 2);
    }
}
