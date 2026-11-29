//! M42: шанс качества крафта/перекрафта — чистая функция.

use crate::config::CraftingSection;

/// Шанс получить целевую ступень качества (`target` 1..4).
///
/// `base[target] − penalty × (rank − 1)`, затем × артефакт (если надет
/// «Молот Палента») и кламп в `[min, max]`. `target = 0` — обычный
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
    fn base_chances_follow_target_tier() {
        assert!((quality_chance(&cfg(), 1, 1, false) - 0.40).abs() < 1e-9);
        assert!((quality_chance(&cfg(), 2, 1, false) - 0.25).abs() < 1e-9);
        assert!((quality_chance(&cfg(), 3, 1, false) - 0.12).abs() < 1e-9);
        assert!((quality_chance(&cfg(), 4, 1, false) - 0.06).abs() < 1e-9);
    }

    #[test]
    fn rank_penalty_and_artifact() {
        // Ранг 3: 40% − 4 п.п. = 36%.
        assert!((quality_chance(&cfg(), 1, 3, false) - 0.36).abs() < 1e-9);
        // Артефакт ×2 после штрафа, но не выше капа 60%.
        assert!((quality_chance(&cfg(), 1, 3, true) - 0.60).abs() < 1e-9);
        // Артефакт и верхний кап: 40% × 2 = 80% → 60%.
        let high = quality_chance(&cfg(), 1, 1, true);
        assert!((high - 0.60).abs() < 1e-9, "артефакт ×2: {high}");
        assert!(high <= 0.60 + 1e-9, "кап 60%: {high}");
    }

    #[test]
    fn clamps_and_zero_target() {
        assert_eq!(quality_chance(&cfg(), 0, 1, true), 0.0);
        // Ранг 5, q4: 2% − 8 п.п. → минимум 1%.
        assert!((quality_chance(&cfg(), 4, 5, false) - 0.01).abs() < 1e-9);
        assert!((quality_chance(&cfg(), 4, 5, true) - 0.02).abs() < 1e-9);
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
