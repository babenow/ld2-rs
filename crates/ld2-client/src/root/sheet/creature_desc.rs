//! M63 (заказчик): окно «Описание» монстра — текст из контента и
//! таблица лута с шансами; материалы снятия шкуры видны, если изучена
//! профессия «Кожевник».

use super::*;
use ld2_protocol::types::{Entity, EntityKind};

/// «Добыча»: строки лута и материалы разделки.
const CREATURE_SCROLL: &str = "ld2-creature-detail";

impl Root {
    /// Окно описания монстра (открывается из меню карточки).
    pub(crate) fn creature_window(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
    ) -> Option<AnyElement> {
        // M65b: окно живёт только при открытом флаге — иначе крестик и
        // scrim закрывали бы popup, а карточка оставалась на экране.
        if !self.popup(PopupKind::Creature).open {
            return None;
        }
        let entity = self.creature_detail.clone()?;
        let title = entity.name.clone();
        let body = div().flex().flex_col().flex_grow_1().min_h_0().child(
            ScrollArea::new(CREATURE_SCROLL)
                .vertical()
                .flex_grow_1()
                .min_h_0()
                .child(self.creature_view(pal, &entity)),
        );
        Some(self.popup_window(
            window,
            cx,
            pal,
            PopupKind::Creature,
            title,
            None,
            body,
            None,
        ))
    }

    fn creature_view(&self, pal: &Palette, entity: &Entity) -> Div {
        let lang = self.lang;
        let mut col = div().flex().flex_col().gap_2();
        if entity.kind != EntityKind::Monster {
            return col;
        }
        // Категория (как значок в карточке).
        if let Some(category) = crate::root::game::entities::monster_category_label(entity, lang) {
            col = col.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .text_color(rgb(pal.muted))
                    .child(category),
            );
        }
        if let Some(description) = entity.extra.get("description").and_then(|v| v.as_str()) {
            col = col.child(
                div()
                    .text_color(rgb(pal.text))
                    .line_height(px(20.0))
                    .child(description.to_string()),
            );
        }
        col = col.child(self.creature_loot(pal, entity));
        if self.knows_skinning() {
            if let Some(skin) = entity.extra.get("skin").filter(|v| v.is_object()) {
                col = col.child(self.creature_skin(pal, skin));
            }
        }
        col
    }

    /// Изучена ли профессия «Кожевник» (материалы шкуры видит только он).
    fn knows_skinning(&self) -> bool {
        // id профессии кожевника — как в `content/professions.json`.
        self.store
            .snapshot
            .as_ref()
            .is_some_and(|snap| snap.char.professions.iter().any(|p| p.id == "skinning"))
    }

    fn creature_loot(&self, pal: &Palette, entity: &Entity) -> Div {
        let lang = self.lang;
        let mut block = div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded_md()
            .bg(rgb(pal.panel))
            .border_1()
            .border_color(rgb(pal.border))
            .child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_SM))
                    .text_color(rgb(pal.muted))
                    .child(t(lang, Key::CreatureLoot).to_string()),
            );
        let rows = entity
            .extra
            .get("loot")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        if rows.is_empty() {
            block = block.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_SM))
                    .text_color(rgb(pal.muted))
                    .child(t(lang, Key::CreatureNoLoot).to_string()),
            );
        }
        for row in rows {
            let name = row.get("name").and_then(|v| v.as_str()).unwrap_or("?");
            let chance = row.get("chance").and_then(|v| v.as_f64());
            block = block.child(loot_row(pal, name, chance));
        }
        block
    }

    fn creature_skin(&self, pal: &Palette, skin: &serde_json::Value) -> Div {
        let lang = self.lang;
        let level = skin.get("level").and_then(|v| v.as_i64()).unwrap_or(1);
        let mut block = div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded_md()
            .bg(rgb(pal.panel))
            .border_1()
            .border_color(rgb(pal.border))
            .child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_SM))
                    .text_color(rgb(pal.muted))
                    .child(t(lang, Key::CreatureSkin).to_string()),
            )
            .child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .text_color(rgb(pal.muted))
                    .child(tf(
                        lang,
                        Key::CreatureSkinLevel,
                        &[("{level}", &level.to_string())],
                    )),
            );
        for row in skin
            .get("materials")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            let name = row.get("name").and_then(|v| v.as_str()).unwrap_or("?");
            let chance = row.get("chance").and_then(|v| v.as_f64());
            block = block.child(loot_row(pal, name, chance));
        }
        block
    }
}

/// Строка таблицы: название слева, шанс справа (`—` — без шанса).
fn loot_row(pal: &Palette, name: &str, chance: Option<f64>) -> Div {
    let chance = match chance {
        None => "—".to_string(),
        Some(p) => {
            let pct = (p * 100.0).clamp(0.0, 100.0);
            if pct >= 10.0 {
                format!("{pct:.0}%")
            } else if pct >= 1.0 {
                format!("{pct:.1}%")
            } else {
                format!("{pct:.2}%")
            }
        }
    };
    div()
        .flex()
        .flex_row()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex_grow_1()
                .text_size(px(crate::ui_tokens::FONT_SM))
                .text_color(rgb(pal.text))
                .child(name.to_string()),
        )
        .child(
            div()
                .text_size(px(crate::ui_tokens::FONT_SM))
                .text_color(rgb(pal.muted))
                .child(chance),
        )
}

#[cfg(test)]
mod tests {
    #[test]
    fn loot_row_formats_percent_by_scale() {
        // Формат шансов: крупные — целые, редкие — с десятыми/сотами.
        let fmt = |p: f64| {
            let pct = (p * 100.0).clamp(0.0, 100.0);
            if pct >= 10.0 {
                format!("{pct:.0}%")
            } else if pct >= 1.0 {
                format!("{pct:.1}%")
            } else {
                format!("{pct:.2}%")
            }
        };
        assert_eq!(fmt(1.0), "100%");
        assert_eq!(fmt(0.05), "5.0%");
        assert_eq!(fmt(0.003), "0.30%");
        assert_eq!(fmt(0.0), "0.00%");
    }
}
