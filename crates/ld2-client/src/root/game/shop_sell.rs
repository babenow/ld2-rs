//! M69/M70: продажа предметов торговцу (вкладка «Продажа»).

use super::*;
use crate::root::quantity::{QuantityAction, QuantityPick};

impl Root {
    /// M70: продажа — предметы рюкзака; ЛКМ (или «Продать…») — количество.
    pub(crate) fn shop_sell_block(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        dialog: &NpcDialogView,
        tab: &NpcShopTab,
        mut col: Div,
    ) -> Div {
        let lang = self.lang;
        let Some(snap) = self.store.snapshot.clone() else {
            return col;
        };
        let ratio = dialog.shop.as_ref().map_or(0.5, |shop| shop.sell_ratio);
        let mut any = false;
        let mut rows = div().flex().flex_col().gap_1();
        for item in &snap.char.inventory {
            if item.slot.is_some() || item.container.as_deref() == Some("bags") {
                continue;
            }
            let Some(gold) = item.gold_value else {
                continue;
            };
            let unit = Self::sell_unit_price(gold, ratio, tab.rate);
            if unit <= 0 {
                continue;
            }
            any = true;
            rows = rows.child(self.shop_sell_row(cx, pal, dialog, item, unit));
        }
        if !any {
            rows = rows.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .text_color(rgb(pal.muted))
                    .child(t(lang, Key::ShopSellEmpty)),
            );
        }
        col = col.child(
            div()
                .id("ld2-shop-sell-scroll")
                .flex()
                .flex_col()
                .gap_1()
                .flex_grow_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(rows),
        );
        col
    }

    /// M70: строка продажи — ЛКМ/ПКМ-меню («Продать…», «Описание»).
    pub(crate) fn shop_sell_row(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        dialog: &NpcDialogView,
        item: &ld2_protocol::types::ItemSnapshot,
        unit: i64,
    ) -> AnyElement {
        let lang = self.lang;
        let qty = item.qty.unwrap_or(1).max(1);
        let uid = item.uid.clone();
        let entity_id = dialog.id.clone();
        let name = item.name.clone();
        let detail = serde_json::to_value(item).ok();
        let mut left = div().flex().flex_row().gap_2().items_center();
        left = left.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_MD))
                .child(name.clone()),
        );
        if qty > 1 {
            left = left.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .text_color(rgb(pal.muted))
                    .child(format!("×{qty}")),
            );
        }
        let row = div()
            .id(format!("ld2-shop-sell-{}", item.uid))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_2()
            .px_1()
            .py_1()
            .rounded_md()
            .bg(rgb(pal.panel))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(pal.selection)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener({
                    let entity_id = entity_id.clone();
                    let uid = uid.clone();
                    let name = name.clone();
                    move |this, _, _, cx| {
                        this.shop_pick_sell(entity_id.clone(), uid.clone(), name.clone(), qty);
                        cx.notify();
                    }
                }),
            )
            .child(left)
            .child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_MD))
                    .child(format!("{}", unit * qty)),
            );
        let mut menu = Menu::new();
        let this = cx.entity();
        let (sell_entity, sell_uid, sell_name) = (entity_id.clone(), uid.clone(), name.clone());
        menu = menu.item(MenuItem::new(t(lang, Key::BtnSell).to_string()).on_click(
            move |_window, acx| {
                let (entity_id, uid, name) =
                    (sell_entity.clone(), sell_uid.clone(), sell_name.clone());
                this.update(acx, |root, cx| {
                    root.shop_pick_sell(entity_id, uid, name, qty);
                    cx.notify();
                });
            },
        ));
        let this = cx.entity();
        let detail_menu = detail;
        menu = menu.item(MenuItem::new(t(lang, Key::MenuDesc).to_string()).on_click(
            move |_window, acx| {
                let detail = detail_menu.clone();
                this.update(acx, |root, cx| {
                    if let Some(detail) = &detail {
                        root.store.close_upgrade();
                        root.upgrade_progress = None;
                        root.store.item_detail = Some(detail.clone());
                        root.open_popup(PopupKind::Item);
                    }
                    cx.notify();
                });
            },
        ));
        ContextMenu::new(format!("ld2-shop-sell-{}", item.uid), menu)
            .child(row)
            .into_any_element()
    }

    /// M70: продажа — окно количества, если стак больше одного.
    pub(crate) fn shop_pick_sell(
        &mut self,
        entity_id: String,
        item_uid: String,
        item_name: String,
        qty: i64,
    ) {
        tracing::debug!("shop: клик по продаже {item_name} ×{qty}");
        if qty > 1 {
            self.quantity_pick = Some(QuantityPick {
                action: QuantityAction::Sell {
                    entity_id,
                    item_uid,
                },
                item_name,
                max: qty,
                qty,
            });
            self.open_popup(PopupKind::Quantity);
        } else {
            let cmd = ld2_protocol::cmd::ShopSell {
                entity_id,
                item_uid,
                qty: None,
            };
            self.send_cmd(&cmd, Act::ShopSell);
        }
    }

    /// M69: строка цены продажи за штуку — та же формула, что на сервере.
    fn sell_unit_price(gold: i64, ratio: f64, rate: f64) -> i64 {
        if gold <= 0 {
            return 0;
        }
        let gold = (gold as f64 * ratio.clamp(0.0, 1.0)).floor().max(1.0);
        (gold * rate).round().max(1.0) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M69: цена продажи — floor(цена × доля), минимум 1, затем курс.
    #[test]
    fn sell_unit_price_uses_ratio_and_rate() {
        assert_eq!(Root::sell_unit_price(120, 0.5, 1.0), 60);
        assert_eq!(Root::sell_unit_price(25, 0.5, 1.0), 12);
        assert_eq!(Root::sell_unit_price(1, 0.5, 1.0), 1);
        assert_eq!(Root::sell_unit_price(0, 0.5, 1.0), 0);
        assert_eq!(Root::sell_unit_price(120, 0.5, 0.05), 3);
    }
}
