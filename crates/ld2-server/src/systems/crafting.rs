//! M42: шанс качества крафта/перекрафта — чистая функция.

use crate::config::CraftingSection;

/// M44: артефакты, повышающие шанс качества, по одной штуке на
/// профессию. Надетый артефакт даёт `quality_artifact_mult` только
/// рецептам своей профессии.
pub const QUALITY_ARTIFACTS: [&str; 6] = [
    "artifact_palenta",
    "artifact_loupe",
    "artifact_tanner",
    "artifact_alembic",
    "artifact_spindle",
    "artifact_quill",
];

/// M44: какой артефакт качества относится к профессии.
pub fn quality_artifact(profession: &str) -> Option<&'static str> {
    match profession {
        "blacksmith" => Some("artifact_palenta"),
        "jeweler" => Some("artifact_loupe"),
        // M86: кожевенник — скребок; M87: алхимик — перегонный куб;
        // M88: портной — веретено; M89: начертатель — перо.
        "leatherworking" => Some("artifact_tanner"),
        "alchemist" => Some("artifact_alembic"),
        "tailor" => Some("artifact_spindle"),
        "scribe" => Some("artifact_quill"),
        _ => None,
    }
}

/// Шанс получить целевую ступень качества (`target` 1..4).
///
/// `base[target] − penalty × (rank − 1)`, затем × артефакт профессии
/// (если надет) и кламп в `[min, max]`. `target = 0` — обычный
/// предмет, шанс не нужен.
pub fn quality_chance(cfg: &CraftingSection, target: u8, recipe_rank: i32, artifact: bool) -> f64 {
    if target == 0 {
        return 0.0;
    }
    let base = cfg
        .quality_chances
        .get(usize::from(target) - 1)
        .copied()
        .unwrap_or(0.0);
    let penalty = cfg.quality_rank_penalty * f64::from(recipe_rank.max(1) - 1);
    let chance = (base - penalty).clamp(cfg.quality_chance_min, cfg.quality_chance_max);
    if artifact {
        (chance * cfg.quality_artifact_mult).min(cfg.quality_chance_max)
    } else {
        chance
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> CraftingSection {
        CraftingSection::default()
    }

    #[test]
    fn base_chances_are_static_twenty_five() {
        for target in 1..=4 {
            assert!(
                (quality_chance(&cfg(), target, 1, false) - 0.25).abs() < 1e-9,
                "q{target}"
            );
        }
    }

    #[test]
    fn rank_penalty_and_artifact() {
        // Ранг 3: 25% − 4 п.п. = 21%.
        assert!((quality_chance(&cfg(), 1, 3, false) - 0.21).abs() < 1e-9);
        // Артефакт ×1.5 после штрафа: 21% × 1.5 = 31.5%.
        assert!((quality_chance(&cfg(), 1, 3, true) - 0.315).abs() < 1e-9);
        // Без штрафа: 25% × 1.5 = 37.5%.
        let high = quality_chance(&cfg(), 1, 1, true);
        assert!((high - 0.375).abs() < 1e-9, "артефакт ×1.5: {high}");
        // Кап всё ещё работает при большом множителе.
        let mut cap_cfg = cfg();
        cap_cfg.quality_artifact_mult = 3.0;
        assert!((quality_chance(&cap_cfg, 1, 1, true) - 0.60).abs() < 1e-9);
    }

    #[test]
    fn clamps_and_zero_target() {
        assert_eq!(quality_chance(&cfg(), 0, 1, true), 0.0);
        // Большой штраф ранга упирается в минимум 1%; артефакт ×1.5
        // от минимума — 1.5% (ниже капа).
        let mut low = cfg();
        low.quality_rank_penalty = 0.10;
        assert!((quality_chance(&low, 4, 4, false) - 0.01).abs() < 1e-9);
        assert!((quality_chance(&low, 4, 4, true) - 0.015).abs() < 1e-9);
    }

    /// M44: артефакт качества привязан к профессии.
    #[test]
    fn quality_artifact_is_per_profession() {
        assert_eq!(quality_artifact("blacksmith"), Some("artifact_palenta"));
        assert_eq!(quality_artifact("jeweler"), Some("artifact_loupe"));
        assert_eq!(quality_artifact("leatherworking"), Some("artifact_tanner"));
        assert_eq!(quality_artifact("alchemist"), Some("artifact_alembic"));
        assert_eq!(quality_artifact("tailor"), Some("artifact_spindle"));
        assert_eq!(quality_artifact("scribe"), Some("artifact_quill"));
        assert_eq!(quality_artifact(""), None);
        // Все id из таблицы уникальны и покрывают обе профессии.
        let mut ids = QUALITY_ARTIFACTS.to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), QUALITY_ARTIFACTS.len());
    }
}

/// M43: длительность крафта, мс — от базового времени, ранга рецепта и
/// уровня профессии. `time_scale` — тестовый/серверный множитель.
pub fn craft_time_ms(base_s: i32, recipe_rank: i32, prof_level: u32, time_scale: f64) -> i64 {
    let base = f64::from(base_s.max(1));
    let rank_factor = 1.0 + 0.08 * f64::from(recipe_rank.max(1) - 1);
    let level_factor = 1.0 + 0.004 * f64::from(prof_level);
    let seconds = (base * rank_factor / level_factor).clamp(base * 0.5, base * 2.0);
    (seconds * time_scale.max(0.01) * 1000.0).max(100.0) as i64
}

#[cfg(test)]
mod time_tests {
    use super::*;

    #[test]
    fn time_grows_with_rank_and_falls_with_level() {
        let base = craft_time_ms(30, 1, 0, 1.0);
        let rank5 = craft_time_ms(30, 5, 0, 1.0);
        let level250 = craft_time_ms(30, 1, 250, 1.0);
        assert!(rank5 > base, "ранг замедляет: {rank5} > {base}");
        assert!(level250 < base, "уровень ускоряет: {level250} < {base}");
        assert!(level250 >= 15_000, "кламп 0.5× base: {level250}");
    }
}
