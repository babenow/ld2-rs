//! M102: бары рунной энергии и строки дебаффов персонажа в левой колонке.
use super::*;

impl Root {
    /// Бар рунной энергии — под баром HP/ресурса.
    pub(crate) fn rune_energy_bar(&self, snap: &StateSnapshot, pal: &Palette) -> Div {
        stat_bar(
            pal.accent,
            i64::from(snap.char.rune_energy_max),
            i64::from(snap.char.rune_energy),
            t(self.lang, Key::RuneEnergyLabel),
            BAR_WIDTH,
            10.0,
            pal,
        )
    }

    /// Дебаффы персонажа; за 5 секунд до конца строка моргает раз в секунду.
    pub(crate) fn afflict_rows(&self, pal: &Palette) -> Vec<Div> {
        let now_ms = self.now_ms();
        let mut rows = Vec::new();
        for afflict in &self.store.afflicts {
            let left = afflict.until_ms - now_ms;
            if left <= 0 {
                continue;
            }
            let dim = left <= 5_000 && (now_ms / 1_000) % 2 == 1;
            rows.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .opacity(if dim { 0.0 } else { 1.0 })
                    .child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_SM))
                            .text_color(rgb(0xd1_3b_3b))
                            .child(afflict.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_XS))
                            .text_color(rgb(pal.muted))
                            .child(format_duration(self.lang, left / 1_000)),
                    ),
            );
        }
        rows
    }
}
