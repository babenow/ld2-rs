//! M69/M70: продажа предметов торговцу (вкладка «Продажа»).
//! M81: продажа через корзину — как покупка, но в обратную сторону.

use super::shop::{shop_categories, shop_name_matches};
use super::*;
use crate::root::backpack::{tab_for_type, BackpackTab};
use crate::root::quantity::{QuantityAction, QuantityPick};
use ely::primitives::DragGhost;

/// M81: строка корзины продажи.
#[derive(Debug, Clone)]
pub(crate) struct SellCartLine {
    pub item_uid: String,
    pub name: String,
    /// Цена за штуку (её платит торговец).
    pub unit: i64,
    pub qty: i64,
    /// Сколько единиц лежит в рюкзаке — предел строки.
    pub max: i64,
}

/// M81: сколько единиц предмета уже отложено в корзине.
pub(crate) fn sell_cart_reserved(lines: &[SellCartLine], uid: &str) -> i64 {
    lines
        .iter()
        .filter(|line| line.item_uid == uid)
        .map(|line| line.qty)
        .sum()
}

/// M81: добавить в корзину продажи (склейка по uid, 1..=max).
pub(crate) fn sell_cart_add(lines: &mut Vec<SellCartLine>, line: SellCartLine) {
    if let Some(existing) = lines.iter_mut().find(|l| l.item_uid == line.item_uid) {
        existing.qty = (existing.qty + line.qty).clamp(1, existing.max);
        return;
    }
    lines.push(SellCartLine {
        qty: line.qty.clamp(1, line.max),
        ..line
    });
}

impl Root {
    /// M70/M81: продажа — рюкзак слева, корзина справа.
    pub(crate) fn shop_sell_block(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        dialog: &NpcDialogView,
        _tab: &NpcShopTab,
        mut col: Div,
    ) -> Div {
        let lang = self.lang;
        let Some(snap) = self.store.snapshot.clone() else {
            return col;
        };
        // M70e: точную цену продажи прислал сервер (`shop.sell`).
        let sell: &std::collections::HashMap<String, i64> = dialog
            .shop
            .as_ref()
            .map(|shop| &shop.sell)
            .unwrap_or(&EMPTY_SELL);
        // M83: поиск и категории — чипы строим по всему списку продаваемого,
        // чтобы выбор категории не прятал остальные.
        let query = self.ti(&self.shop_search).read(cx).text().to_lowercase();
        let category = self.shop_category;
        let cats = shop_categories(
            snap.char
                .inventory
                .iter()
                .filter(|item| {
                    item.slot.is_none()
                        && item.container.as_deref() != Some("bags")
                        && sellable(&item.item_type)
                        && item
                            .def_id
                            .as_deref()
                            .is_some_and(|def| sell.get(def).is_some_and(|price| *price > 0))
                })
                .map(|item| item.item_type.as_str()),
        );
        let mut visible: Vec<(usize, i64, i64)> = Vec::new();
        for (ix, item) in snap.char.inventory.iter().enumerate() {
            if item.slot.is_some() || item.container.as_deref() == Some("bags") {
                continue;
            }
            if !sellable(&item.item_type) || !shop_name_matches(&item.name, &query) {
                continue;
            }
            if category != BackpackTab::All && tab_for_type(&item.item_type) != category {
                continue;
            }
            let Some(def_id) = item.def_id.as_deref() else {
                continue;
            };
            let Some(unit) = sell.get(def_id).copied().filter(|p| *p > 0) else {
                continue;
            };
            let qty = item.qty.unwrap_or(1).max(1);
            let available = qty - sell_cart_reserved(&self.sell_cart, &item.uid);
            if available <= 0 {
                continue;
            }
            visible.push((ix, available, unit));
        }
        let mut any = false;
        let mut rows = div().flex().flex_col().gap_1();
        for (ix, available, unit) in visible {
            any = true;
            rows = rows.child(self.shop_sell_row(
                cx,
                pal,
                dialog,
                &snap.char.inventory[ix],
                available,
                unit,
            ));
        }
        if !any {
            rows = rows.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .text_color(rgb(pal.muted))
                    .child(t(lang, Key::ShopSellEmpty)),
            );
        }
        let list = div()
            .id("ld2-shop-sell-scroll")
            .flex()
            .flex_col()
            .gap_1()
            .flex_grow_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(rows);
        col = col.child(self.shop_filter_row(cx, pal, cats));
        col = col.child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .flex_grow_1()
                .min_h_0()
                .child(list)
                .child(self.shop_sell_cart_panel(cx, pal)),
        );
        col
    }

    /// M70/M81: строка продажи — ЛКМ/ПКМ-меню («Продать…», «Описание»).
    pub(crate) fn shop_sell_row(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        dialog: &NpcDialogView,
        item: &ld2_protocol::types::ItemSnapshot,
        available: i64,
        unit: i64,
    ) -> AnyElement {
        let lang = self.lang;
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
        if available > 1 {
            left = left.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .text_color(rgb(pal.muted))
                    .child(format!("×{available}")),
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
                        if cx.has_active_drag() {
                            return;
                        }
                        this.shop_pick_sell(
                            entity_id.clone(),
                            uid.clone(),
                            name.clone(),
                            available,
                        );
                        cx.notify();
                    }
                }),
            )
            .child(left)
            .child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_MD))
                    .child(super::money::money(unit * available)),
            );
        let mut menu = Menu::new();
        let this = cx.entity();
        let (sell_entity, sell_uid, sell_name) = (entity_id.clone(), uid.clone(), name.clone());
        menu = menu.item(MenuItem::new(t(lang, Key::BtnSell).to_string()).on_click(
            move |_window, acx| {
                let (entity_id, uid, name) =
                    (sell_entity.clone(), sell_uid.clone(), sell_name.clone());
                this.update(acx, |root, cx| {
                    root.shop_pick_sell(entity_id, uid, name, available);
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
        // M84: перетаскивание предмета в корзину продажи.
        let ghost_name = name.clone();
        let row = row.on_drag(
            super::shop::ShopSellDrag {
                item_uid: uid.clone(),
            },
            move |_, _, _, cx| DragGhost::new(ghost_name.clone().into(), None, cx),
        );
        ContextMenu::new(format!("ld2-shop-sell-{}", item.uid), menu)
            .child(row)
            .into_any_element()
    }

    /// M70/M81: клик по предмету — количество в корзину, если стак больше одного.
    pub(crate) fn shop_pick_sell(
        &mut self,
        entity_id: String,
        item_uid: String,
        item_name: String,
        qty: i64,
    ) {
        let _ = entity_id;
        tracing::debug!("shop: клик по продаже {item_name} ×{qty}");
        if qty > 1 {
            self.quantity_pick = Some(QuantityPick {
                action: QuantityAction::Sell {
                    item_uid: item_uid.clone(),
                },
                item_name,
                max: qty,
                qty: 1,
            });
            self.open_popup(PopupKind::Quantity);
        } else {
            self.shop_sell_add_uid(&item_uid, 1);
        }
    }

    /// M84: приём перетащенного предмета — то же, что клик по строке.
    pub(crate) fn shop_sell_drop(&mut self, cx: &mut Context<'_, Self>, uid: &str) {
        let Some((name, entity_id, qty)) = self.store.snapshot.as_ref().and_then(|snap| {
            let item = snap.char.inventory.iter().find(|item| item.uid == uid)?;
            let entity_id = self.store.npc_dialog.as_ref()?.id.clone();
            Some((item.name.clone(), entity_id, item.qty.unwrap_or(1).max(1)))
        }) else {
            return;
        };
        let available = qty - sell_cart_reserved(&self.sell_cart, uid);
        if available <= 0 {
            return;
        }
        self.shop_pick_sell(entity_id, uid.to_string(), name, available);
        cx.notify();
    }

    /// M81: положить единицы предмета в корзину продажи (цена — из витрины).
    pub(crate) fn shop_sell_add_uid(&mut self, uid: &str, qty: i64) {
        let Some(item) = self
            .store
            .snapshot
            .as_ref()
            .and_then(|snap| snap.char.inventory.iter().find(|item| item.uid == uid))
            .cloned()
        else {
            return;
        };
        let Some(def_id) = item.def_id.as_deref() else {
            return;
        };
        let unit = self
            .store
            .npc_dialog
            .as_ref()
            .and_then(|dialog| dialog.shop.as_ref())
            .and_then(|shop| shop.sell.get(def_id).copied())
            .unwrap_or(0);
        if unit <= 0 {
            return;
        }
        let max = item.qty.unwrap_or(1).max(1);
        sell_cart_add(
            &mut self.sell_cart,
            SellCartLine {
                item_uid: item.uid.clone(),
                name: item.name.clone(),
                unit,
                qty,
                max,
            },
        );
    }

    /// M81: панель корзины продажи — строки, итог, удаление строки.
    pub(crate) fn shop_sell_cart_panel(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
    ) -> Div {
        let lang = self.lang;
        let lines = self.sell_cart.clone();
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_1()
            .w(px(230.0))
            .flex_shrink_0()
            .rounded_md()
            .bg(rgb(pal.panel))
            .px_2()
            .py_1();
        // M84: корзина продажи — зона приёма перетаскиваемого предмета.
        let drop_this = cx.entity();
        let accent = pal.accent;
        panel = panel
            .drag_over::<super::shop::ShopSellDrag>(move |style, _, _, _| {
                style.border_1().border_color(rgb(accent))
            })
            .on_drop::<super::shop::ShopSellDrag>(move |drag, _, acx| {
                let uid = drag.item_uid.clone();
                drop_this.update(acx, |root, cx| root.shop_sell_drop(cx, &uid));
            });
        panel = panel.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_SM))
                .text_color(rgb(pal.muted))
                .child(t(lang, Key::ShopCartTitle)),
        );
        if lines.is_empty() {
            panel = panel.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .text_color(rgb(pal.muted))
                    .child(t(lang, Key::ShopCartEmpty)),
            );
            return panel;
        }
        let mut total = 0_i64;
        let mut rows = div().flex().flex_col().gap_1();
        for line in &lines {
            total += line.unit * line.qty;
            let uid = line.item_uid.clone();
            rows = rows.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .child(
                        div()
                            .flex_grow_1()
                            .min_w_0()
                            .truncate()
                            .child(format!("{} ×{}", line.name, line.qty)),
                    )
                    .child(div().child(super::money::money(line.unit * line.qty)))
                    .child(
                        div()
                            .id(format!("ld2-sell-cart-del-{uid}"))
                            .px_1()
                            .cursor_pointer()
                            .hover(|s| s.text_color(rgb(pal.accent)))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(move |root, _, _, cx| {
                                    root.sell_cart.retain(|line| line.item_uid != uid);
                                    cx.notify();
                                }),
                            )
                            .child("×"),
                    ),
            );
        }
        panel.child(rows).child(
            div()
                .mt_1()
                .pt_1()
                .border_t_1()
                .border_color(rgb(pal.border))
                .flex()
                .flex_row()
                .justify_between()
                .text_size(px(crate::ui_tokens::FONT_SM))
                .font_weight(gpui::FontWeight::BOLD)
                .child(t(lang, Key::ShopCartTotal))
                .child(div().child(super::money::money(total))),
        )
    }

    /// M81: продать всю корзину — по команде на строку.
    pub(crate) fn shop_sell_all(&mut self) {
        if self.sell_cart.is_empty() {
            return;
        }
        let Some(entity_id) = self
            .store
            .npc_dialog
            .as_ref()
            .map(|dialog| dialog.id.clone())
        else {
            return;
        };
        for line in std::mem::take(&mut self.sell_cart) {
            let cmd = ld2_protocol::cmd::ShopSell {
                entity_id: entity_id.clone(),
                item_uid: line.item_uid,
                qty: Some(line.qty),
            };
            self.send_cmd(&cmd, Act::ShopSell);
        }
    }
}

/// M70e: пустой прайс (до ответа сервера) — в продаже ничего не показываем.
static EMPTY_SELL: std::sync::LazyLock<std::collections::HashMap<String, i64>> =
    std::sync::LazyLock::new(std::collections::HashMap::new);

/// M70e: валюту и персональные вещи не продаём.
pub(crate) fn sellable(item_type: &str) -> bool {
    !matches!(item_type, "currency")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(uid: &str, unit: i64, max: i64, qty: i64) -> SellCartLine {
        SellCartLine {
            item_uid: uid.into(),
            name: "Зелье".into(),
            unit,
            qty,
            max,
        }
    }

    /// M81: корзина продажи склеивает строки по uid и не даёт продать
    /// больше, чем лежит в рюкзаке.
    #[test]
    fn sell_cart_merges_clamps_and_counts_reserved() {
        let mut cart = Vec::new();
        sell_cart_add(&mut cart, line("a", 22, 3, 1));
        sell_cart_add(&mut cart, line("a", 22, 3, 2));
        sell_cart_add(&mut cart, line("a", 22, 3, 5));
        assert_eq!(cart.len(), 1, "строки одного предмета склеены");
        assert_eq!(cart[0].qty, 3, "количество ограничено остатком");
        sell_cart_add(&mut cart, line("b", 10, 1, 1));
        assert_eq!(sell_cart_reserved(&cart, "a"), 3);
        assert_eq!(sell_cart_reserved(&cart, "b"), 1);
        assert_eq!(sell_cart_reserved(&cart, "c"), 0);
    }
}
