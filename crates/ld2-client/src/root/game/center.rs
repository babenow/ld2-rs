//! M108: две колонки центра — сущности локации и цели «Вдали».

use ld2_protocol::types::LocationSnapshot;

use super::super::*;

impl Root {
    /// Левая колонка — монстры/НПС/объекты, правая — соседние локации.
    pub(crate) fn center_columns(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        loc: &LocationSnapshot,
        safe: bool,
    ) -> Div {
        let afar = self.afar_block(cx, pal, loc, safe);
        let mut cols = div().flex().flex_row().gap_2().min_h_0().child(
            div()
                .flex()
                .flex_col()
                .flex_grow_1()
                .min_w_0()
                .child(self.entities_block(cx, pal, loc)),
        );
        if let Some(afar) = afar {
            cols = cols.child(
                div()
                    .flex()
                    .flex_col()
                    .w(gpui::relative(0.42))
                    .min_w(px(220.0))
                    .child(afar),
            );
        }
        cols
    }
}
