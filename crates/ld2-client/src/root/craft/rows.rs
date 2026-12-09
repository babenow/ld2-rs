//! M105: виртуальные строки списка рецептов (крафт).

use ely::primitives::Tooltip;
use gpui::{div, prelude::*, px, rgb, Context};

use super::Root;
use crate::palette::Palette;
use crate::root::Click;

/// M105: строка виртуального списка крафта.
#[derive(Clone)]
pub(super) enum CraftRow {
    Rank {
        rank: i64,
        count: usize,
        collapsed: bool,
    },
    Recipe(Box<CraftRecipeRow>),
}

#[derive(Clone)]
pub(super) struct CraftRecipeRow {
    pub(super) id: String,
    pub(super) fav_id: String,
    pub(super) favorite: bool,
    pub(super) selected: bool,
    pub(super) short_name: String,
    pub(super) name_color: u32,
    pub(super) xp_label: String,
    pub(super) level_label: String,
    pub(super) time_label: String,
    pub(super) can_make: i64,
    pub(super) can_make_label: String,
    pub(super) name: String,
    pub(super) output_name: String,
    pub(super) meta: String,
    pub(super) success: Option<String>,
    pub(super) quality: Option<String>,
    pub(super) success_danger: bool,
    pub(super) materials_label: String,
    pub(super) materials: Vec<(String, i64, i64)>,
    pub(super) station: String,
    pub(super) tool: Option<String>,
    pub(super) destroy: Option<String>,
}

/// M105: строка рецепта, собранная из готового снимка (`CraftRecipeRow`).
pub(super) fn craft_recipe_row(
    cx: &mut Context<'_, Root>,
    pal: Palette,
    item: Box<CraftRecipeRow>,
) -> gpui::AnyElement {
    let select_id = item.id.clone();
    let fav_id = item.fav_id.clone();
    let data = item.clone();
    let tip_pal = pal;
    div()
        .id(format!("ld2-craft-recipe-{}", item.id))
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .bg(rgb(if item.selected {
            pal.selection
        } else {
            pal.panel
        }))
        .hover(move |s| s.bg(rgb(pal.selection)))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.on_click(Click::CraftSelect(select_id.clone()), cx);
        }))
        .tooltip(Tooltip::rich(move |_, _| {
            let mut tip = div()
                .flex()
                .flex_col()
                .gap_1()
                .w(px(320.0))
                .p_2()
                .rounded_md()
                .bg(rgb(tip_pal.panel))
                .border_1()
                .border_color(rgb(tip_pal.border))
                .text_color(rgb(tip_pal.text))
                .text_size(px(crate::ui_tokens::FONT_SM));
            tip = tip.child(
                div()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(data.name_color))
                    .child(data.name.clone()),
            );
            tip = tip.child(
                div()
                    .text_color(rgb(tip_pal.accent))
                    .child(data.output_name.clone()),
            );
            tip = tip.child(div().child(data.meta.clone()));
            if let Some(label) = &data.success {
                tip = tip.child(
                    div()
                        .text_color(rgb(if data.success_danger {
                            tip_pal.danger
                        } else {
                            tip_pal.muted
                        }))
                        .child(label.clone()),
                );
            }
            if let Some(label) = &data.quality {
                tip = tip.child(div().text_color(rgb(tip_pal.success)).child(label.clone()));
            }
            tip = tip.child(
                div()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(data.materials_label.clone()),
            );
            for (name, have, need) in &data.materials {
                tip = tip.child(
                    div()
                        .text_color(rgb(if have >= need {
                            tip_pal.text
                        } else {
                            tip_pal.danger
                        }))
                        .child(format!("{name}  {have}/{need}")),
                );
            }
            tip = tip.child(
                div()
                    .text_color(rgb(tip_pal.muted))
                    .child(data.station.clone()),
            );
            if let Some(tool) = &data.tool {
                tip = tip.child(div().text_color(rgb(tip_pal.muted)).child(tool.clone()));
            }
            if let Some(label) = &data.destroy {
                tip = tip.child(div().text_color(rgb(tip_pal.danger)).child(label.clone()));
            }
            tip.into_any_element()
        }))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_grow_1()
                .min_w_0()
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_color(rgb(item.name_color))
                        .child(item.short_name.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(pal.muted))
                        .child(item.xp_label.clone())
                        .child(item.level_label.clone())
                        .child(item.time_label.clone())
                        .child(
                            div()
                                .text_color(rgb(if item.can_make > 0 {
                                    pal.success
                                } else {
                                    pal.muted
                                }))
                                .child(item.can_make_label.clone()),
                        ),
                ),
        )
        .child(
            div()
                .id(format!("ld2-craft-fav-{fav_id}"))
                .flex()
                .items_center()
                .justify_center()
                .px_1()
                .text_size(px(22.0))
                .cursor_pointer()
                .text_color(rgb(if item.favorite { pal.warn } else { pal.muted }))
                .child(if item.favorite { "★" } else { "☆" })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.on_click(Click::CraftFav(fav_id.clone()), cx);
                })),
        )
        .into_any_element()
}
