//! M70b: вкладка «Выкуп» — проданные торговцу вещи по цене продажи
//! с наценкой конкретного торговца (`markup` в `shops.json`).

use super::*;

impl Root {
    /// M70b: список лотов выкупа (свежие первыми), ЛКМ — выкупить целиком.
    pub(crate) fn shop_buyback_block(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        dialog: &NpcDialogView,
        col: Div,
    ) -> Div {
        let lang = self.lang;
        let lots = dialog
            .shop
            .as_ref()
            .map(|shop| shop.buyback.clone())
            .unwrap_or_default();
        if lots.is_empty() {
            return col.child(
                div()
                    .px_1()
                    .py_2()
                    .text_size(px(crate::ui_tokens::FONT_SM))
                    .text_color(rgb(pal.muted))
                    .child(t(lang, Key::ShopBuybackEmpty)),
            );
        }
        let mut list = div().flex().flex_col().gap_1().w_full();
        for lot in &lots {
            list = list.child(self.shop_buyback_row(cx, pal, dialog, lot));
        }
        col.child(
            ScrollArea::new("ld2-shop-buyback-scroll")
                .flex_grow_1()
                .min_h_0()
                .child(list),
        )
    }

    /// M70b: строка лота — имя, количество, цена выкупа и ПКМ-меню.
    fn shop_buyback_row(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        dialog: &NpcDialogView,
        lot: &NpcBuybackLot,
    ) -> AnyElement {
        let lang = self.lang;
        let entity_id = dialog.id.clone();
        let lot_id = lot.id.clone();
        let name = lot.name.clone();
        let qty = lot.qty.max(1);
        let price = lot.price;
        let detail = lot
            .item
            .as_ref()
            .and_then(|item| serde_json::to_value(item).ok());
        let mut left = div().flex().flex_row().gap_2().items_center().min_w_0();
        left = left.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_MD))
                .child(if qty > 1 {
                    format!("{name} ×{qty}")
                } else {
                    name.clone()
                }),
        );
        let row = div()
            .id(format!("ld2-shop-buyback-{}", lot.id))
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
                    let lot_id = lot_id.clone();
                    move |this, _, _, cx| {
                        this.shop_buyback_buy(&entity_id, &lot_id);
                        cx.notify();
                    }
                }),
            )
            .child(left)
            .child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_MD))
                    .child(super::money::money(price)),
            );
        let mut menu = Menu::new();
        let this = cx.entity();
        let (buy_entity, buy_lot) = (entity_id.clone(), lot_id.clone());
        menu = menu.item(
            MenuItem::new(t(lang, Key::BtnBuyback).to_string()).on_click(move |_window, acx| {
                let (entity_id, lot_id) = (buy_entity.clone(), buy_lot.clone());
                this.update(acx, |root, cx| {
                    root.shop_buyback_buy(&entity_id, &lot_id);
                    cx.notify();
                });
            }),
        );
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
        ContextMenu::new(format!("ld2-shop-bb-{}", lot.id), menu)
            .child(row)
            .into_any_element()
    }

    /// M70b: выкупить лот целиком (цена — продажа × наценка торговца).
    pub(crate) fn shop_buyback_buy(&mut self, entity_id: &str, lot_id: &str) {
        tracing::debug!("shop: выкуп лота {lot_id}");
        let cmd = ld2_protocol::cmd::ShopBuyback {
            entity_id: entity_id.to_string(),
            lot_id: lot_id.to_string(),
        };
        self.send_cmd(&cmd, Act::ShopBuyback);
    }
}
