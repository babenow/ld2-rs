//! M97: вкладка «Таланты» окна персонажа — деревья своего класса.
//!
//! Клиент ничего не считает: деревья и ранги приходят в снапшоте
//! (`char.talent_trees`, `char.talents`), доступность кнопок — по очкам
//! и `requires` яруса; ответ сервера — обновлённый `char` в ack.

use super::*;

impl Root {
    /// Тело вкладки: шапка (очки, сброс) + деревья с талантами.
    pub(crate) fn tab_talents(&mut self, cx: &mut Context<'_, Self>, pal: &Palette) -> Div {
        let lang = self.lang;
        let Some(snap) = self.store.snapshot.clone() else {
            return div()
                .text_color(rgb(pal.muted))
                .child(t(lang, Key::Loading));
        };
        let points = snap.char.talent_points;
        let has_learned = !snap.char.talents.is_empty();
        let mut col = div().flex().flex_col().gap_2();
        let mut head = div().flex().flex_row().items_center().gap_2().child(
            div().font_weight(gpui::FontWeight::BOLD).child(format!(
                "{}: {}",
                t(lang, Key::CharTalentPoints),
                points
            )),
        );
        if has_learned {
            head = head.child(act_btn(
                cx,
                t(lang, Key::TalentReset),
                pal.panel,
                pal.text,
                |this, cx| {
                    this.send_cmd(&ld2_protocol::cmd::TalentReset {}, Act::TalentReset);
                    let _ = cx;
                },
            ));
        }
        col = col.child(head).child(div().h(px(1.0)).bg(rgb(pal.border)));

        if snap.char.talent_trees.is_empty() {
            return col.child(
                div()
                    .text_color(rgb(pal.muted))
                    .child(t(lang, Key::CharComingSoon)),
            );
        }
        for tree in &snap.char.talent_trees {
            let spent: u32 = tree
                .talents
                .iter()
                .map(|talent| {
                    snap.char
                        .talents
                        .iter()
                        .find(|known| known.id == talent.id)
                        .map(|known| known.rank)
                        .unwrap_or(0)
                })
                .sum();
            col = col.child(
                div()
                    .mt(px(crate::ui_tokens::SPACE_6))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(format!("{} — {spent}", tree.name)),
            );
            let mut last_tier = 0;
            for talent in &tree.talents {
                if talent.tier != last_tier {
                    last_tier = talent.tier;
                    col = col.child(
                        div()
                            .mt(px(4.0))
                            .text_size(px(crate::ui_tokens::FONT_XS))
                            .text_color(rgb(pal.muted))
                            .child(format!("Ярус {}", talent.tier)),
                    );
                }
                col = col.child(self.talent_row(cx, pal, tree, talent, spent, points));
            }
        }
        col
    }

    /// Строка таланта: название, ранг, описание, кнопка «+».
    fn talent_row(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        _tree: &ld2_protocol::types::TalentTreeSnapshot,
        talent: &ld2_protocol::types::TalentSnapshot,
        spent: u32,
        points: i64,
    ) -> Div {
        let lang = self.lang;
        let rank = self
            .store
            .snapshot
            .as_ref()
            .and_then(|snap| snap.char.talents.iter().find(|k| k.id == talent.id))
            .map(|known| known.rank)
            .unwrap_or(0);
        let tier_open = spent >= talent.requires;
        let can_learn = points > 0 && rank < talent.max_rank && tier_open;
        let mut row = div().flex().flex_row().items_center().gap_2().py_1().child(
            div()
                .flex()
                .flex_col()
                .flex_grow_1()
                .min_w_0()
                .child(format!(
                    "{}  {}/{}{}",
                    talent.name,
                    rank,
                    talent.max_rank,
                    if talent.active {
                        "  · активный"
                    } else {
                        ""
                    }
                ))
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(pal.muted))
                        .child(if tier_open {
                            talent.description.clone()
                        } else {
                            format!("нужно {} очков в дереве", talent.requires)
                        }),
                ),
        );
        if can_learn {
            let id = talent.id.clone();
            row = row.child(act_btn(
                cx,
                "+",
                pal.accent,
                pal.accent_text,
                move |this, cx| {
                    this.send_cmd(
                        &ld2_protocol::cmd::TalentLearn {
                            talent_id: id.clone(),
                        },
                        Act::TalentLearn,
                    );
                    let _ = cx;
                },
            ));
        } else {
            let label = if rank >= talent.max_rank {
                "max"
            } else if !tier_open {
                "—"
            } else {
                "0"
            };
            row = row.child(div().px_2().py_1().text_color(rgb(pal.muted)).child(label));
        }
        let _ = lang;
        row
    }
}
