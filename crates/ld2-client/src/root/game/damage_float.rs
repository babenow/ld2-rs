//! M108: всплывающий урон — последний удар игрока поднимается вверх и
//! растворяется; M108-fix: по настройке у цели или в списке, массовые
//! удары — у каждой цели в списке.

use std::collections::BTreeMap;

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

/// Один всплывающий удар по цели.
#[derive(Debug, Clone)]
pub(crate) struct DamageFloat {
    pub(crate) amount: i64,
    pub(crate) crit: bool,
    pub(crate) at_ms: i64,
}

/// Активные числа по entity_id + последний обработанный seq.
#[derive(Debug, Clone, Default)]
pub(crate) struct DamageFloats {
    seen: u64,
    map: BTreeMap<String, DamageFloat>,
}

impl Root {
    /// Подхватывает новые удары из стора и гасит истёкшие (M108).
    pub(crate) fn tick_damage_float(&mut self) {
        let now = self.now_ms();
        for hit in &self.store.hits {
            if hit.seq > self.damage_float.seen {
                self.damage_float.map.insert(
                    hit.target.clone(),
                    DamageFloat {
                        amount: hit.amount,
                        crit: hit.crit,
                        at_ms: now,
                    },
                );
                self.damage_float.seen = hit.seq;
            }
        }
        self.damage_float
            .map
            .retain(|_, f| now - f.at_ms < FLOAT_MS);
    }

    /// Идёт ли анимация — повод для частого тика.
    pub(crate) fn damage_float_active(&self) -> bool {
        !self.damage_float.map.is_empty()
    }

    /// Заголовок блока цели с числом урона у правого края (M108-fix).
    pub(crate) fn damage_float_target_header(
        &self,
        title: String,
        target_id: &str,
        pal: &Palette,
    ) -> Div {
        let mut head = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(div().font_weight(gpui::FontWeight::BOLD).child(title));
        if self.config.damage_float_place == ld2_core::config::DAMAGE_FLOAT_TARGET {
            if let Some(cell) = self.damage_float_cell(target_id, pal) {
                head = head.child(cell);
            }
        }
        head
    }

    /// Ячейка числа у имени цели; `None` — по ней не бьют сейчас.
    pub(crate) fn damage_float_cell(&self, target_id: &str, pal: &Palette) -> Option<Div> {
        let f = self.damage_float.map.get(target_id)?;
        let (rise, opacity) = float_pose(self.now_ms(), f.at_ms);
        Some(
            div().relative().w(px(52.0)).h(px(16.0)).child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(-rise))
                    .opacity(opacity)
                    .text_size(px(crate::ui_tokens::FONT_MD))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(if f.crit { pal.gold } else { pal.danger }))
                    .child(format!("-{}", f.amount)),
            ),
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
