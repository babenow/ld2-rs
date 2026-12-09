//! M108: всплывающий урон у блока цели — последний удар игрока
//! поднимается вверх и растворяется.

use super::super::*;

/// Время жизни всплывающего числа, мс.
pub(crate) const FLOAT_MS: i64 = 1000;
/// Насколько высоко улетает число, px.
const RISE_PX: f32 = 34.0;

/// Смещение вверх и прозрачность числа через `now - at_ms` мс.
pub(crate) fn float_pose(now: i64, at_ms: i64) -> (f32, f32) {
    let t = ((now - at_ms) as f32 / FLOAT_MS as f32).clamp(0.0, 1.0);
    (t * RISE_PX + 2.0, 1.0 - t)
}

/// Состояние всплывающего удара (M108); `at_ms == 0` — анимации нет.
#[derive(Debug, Clone, Default)]
pub(crate) struct DamageFloat {
    pub(crate) seq: u64,
    pub(crate) target: String,
    pub(crate) amount: i64,
    pub(crate) crit: bool,
    pub(crate) at_ms: i64,
}

impl Root {
    /// Запускает/гасит анимацию по `AppStore::last_hit` (M108).
    pub(crate) fn tick_damage_float(&mut self) {
        let now = self.now_ms();
        if let Some(hit) = &self.store.last_hit {
            if hit.seq > self.damage_float.seq {
                self.damage_float = DamageFloat {
                    seq: hit.seq,
                    target: hit.target.clone(),
                    amount: hit.amount,
                    crit: hit.crit,
                    at_ms: now,
                };
            }
        }
        if self.damage_float.at_ms > 0 && now - self.damage_float.at_ms >= FLOAT_MS {
            self.damage_float.at_ms = 0;
        }
    }

    /// Идёт ли анимация — повод для частого тика.
    pub(crate) fn damage_float_active(&self) -> bool {
        self.damage_float.at_ms > 0
    }

    /// Наложение для блока цели `target_id` (если удар был по нему).
    pub(crate) fn damage_float_overlay(&self, target_id: &str, pal: &Palette) -> Option<Div> {
        let f = &self.damage_float;
        if f.at_ms == 0 || f.target != target_id {
            return None;
        }
        let (rise, opacity) = float_pose(self.now_ms(), f.at_ms);
        Some(
            div()
                .absolute()
                .right(px(10.0))
                .top(px(-rise))
                .opacity(opacity)
                .text_size(px(crate::ui_tokens::FONT_MD))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(rgb(if f.crit { pal.gold } else { pal.danger }))
                .child(format!("-{}", f.amount)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_rises_and_fades() {
        let (rise0, alpha0) = float_pose(1_000, 1_000);
        let (rise1, alpha1) = float_pose(1_500, 1_000);
        assert!(rise0 < rise1, "число поднимается");
        assert!(alpha0 > alpha1, "число растворяется");
        assert_eq!(float_pose(2_500, 1_000), (RISE_PX + 2.0, 0.0));
    }
}
