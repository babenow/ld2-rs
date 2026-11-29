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
        assert!((quality_chance(&cfg(), 1, 1, false) - 0.25).abs() < 1e-9);
        assert!((quality_chance(&cfg(), 2, 1, false) - 0.12).abs() < 1e-9);
        assert!((quality_chance(&cfg(), 3, 1, false) - 0.05).abs() < 1e-9);
        assert!((quality_chance(&cfg(), 4, 1, false) - 0.02).abs() < 1e-9);
    }

    #[test]
    fn rank_penalty_and_artifact() {
        // Ранг 3: 25% − 4 п.п. = 21%.
        assert!((quality_chance(&cfg(), 1, 3, false) - 0.21).abs() < 1e-9);
        // Артефакт ×2 после штрафа.
        assert!((quality_chance(&cfg(), 1, 3, true) - 0.42).abs() < 1e-9);
        // Артефакт и верхний кап: 25% × 2 = 50%.
        let high = quality_chance(&cfg(), 1, 1, true);
        assert!((high - 0.50).abs() < 1e-9, "артефакт ×2: {high}");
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
