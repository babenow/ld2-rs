//! M92: строки активных бафов в HUD — руны (глиф) и эликсиры
//! мастерства (колба), стаки и остаток времени. Вынесено из
//! `entities.rs` ради бюджета RF0e.

use super::entities::{BUFF_BLINK_LEFT_S, BUFF_BLINK_PERIOD_MS};
use super::*;

impl Root {
    /// M24/M92: строки бафов (руны — глиф, эликсиры — колба),
    /// остаток; когда до конца ≤5 с — строка моргает раз в секунду
    /// (указание заказчика; полупрозрачность — без прыжков строки).
    pub(crate) fn rune_buff_rows(&self, snap: &StateSnapshot, pal: &Palette) -> Vec<Stateful<Div>> {
        let lang = self.lang;
        let now_ms = self.now_ms();
        let now = now_ms / MS_PER_SECOND; // epoch-секунды (expires_at)
        let active = filter_active_buffs(&snap.char.buffs, now);
        if active.is_empty() {
            return Vec::new();
        }
        let equipped: std::collections::HashSet<&str> = snap
            .char
            .equip
            .values()
            .flatten()
            .map(String::as_str)
            .collect();
        let mut glyphs: std::collections::HashMap<&str, Option<String>> =
            std::collections::HashMap::new();
        for item in &snap.char.inventory {
            if !equipped.contains(item.uid.as_str()) {
                continue;
            }
            for socket in item.sockets.iter().flatten() {
                if let Some(rune) = &socket.rune {
                    if let Some(def_id) = rune.def_id.as_deref() {
                        glyphs.insert(def_id, rune.glyph.clone());
                    }
                }
            }
        }
        // M102: один бафф руны может дать несколько строк `char_buffs`
        // (kind `{def_id}:{param}`) — в HUD группируем по названию.
        let mut groups: std::collections::BTreeMap<String, (i64, u32, String)> =
            std::collections::BTreeMap::new();
        for buff in active {
            let elixir = buff.kind.starts_with("elixir_");
            if !buff.kind.starts_with("rune_") && !elixir {
                continue;
            }
            let def_id = buff
                .kind
                .split(':')
                .next()
                .unwrap_or(&buff.kind)
                .to_string();
            let entry = groups
                .entry(buff.title.clone())
                .or_insert((buff.expires_at, 0, def_id));
            entry.0 = entry.0.min(buff.expires_at);
            entry.1 = entry.1.max(buff.stacks);
        }
        let mut rows = Vec::new();
        for (title, (expires_at, stacks, def_id)) in groups {
            let elixir = def_id.starts_with("elixir_");
            let left = (expires_at - now).max(0);
            let dim = left <= BUFF_BLINK_LEFT_S && (now_ms / BUFF_BLINK_PERIOD_MS) % 2 == 1;
            let glyph = glyphs.get(def_id.as_str()).cloned().flatten();
            let title = if stacks > 1 {
                format!("{title} ×{stacks}")
            } else {
                title
            };
            let tip = glyph.clone().map(|g| format!("{title} · {g}"));
            let _ = tip;
            rows.push(
                div()
                    .id(format!("ld2-buff-{def_id}"))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .opacity(if dim { 0.0 } else { 1.0 })
                    .child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_LG))
                            .child(if elixir {
                                crate::fa::fa_icon(
                                    "solid/flask",
                                    px(crate::ui_tokens::FONT_LG),
                                    rgb(pal.accent),
                                )
                                .into_any_element()
                            } else {
                                crate::rune_glyph::glyph_div_for(glyph.as_deref(), &def_id)
                                    .into_any_element()
                            }),
                    )
                    .child(div().text_size(px(crate::ui_tokens::FONT_SM)).child(title))
                    .child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_XS))
                            .text_color(rgb(pal.muted))
                            .child(format_duration(lang, left)),
                    ),
            );
        }
        rows
    }
}
