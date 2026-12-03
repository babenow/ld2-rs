//! Магазин (RF3m/M70): вкладки «Товары/Продажа», корзина и таймер склада.

use super::shop_cart::restock_clock;
use super::*;

/// M70b: вкладка окна магазина.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ShopMode {
    /// Список товаров торговца и корзина.
    #[default]
    Goods,
    /// Продажа предметов из рюкзака.
    Sell,
    /// Выкуп ранее проданных вещей (с наценкой торговца).
    Buyback,
}

impl Root {
    /// M18/F39/M70: панель магазина внутри окна диалога: вкладки
    /// «Товары/Продажа», валюты торговца, корзина и таймер склада.
    pub(crate) fn shop_view(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        dialog: &NpcDialogView,
    ) -> Div {
        let lang = self.lang;
        let Some(shop) = dialog.shop.clone() else {
            return div().size_full();
        };
        // M72: магазин занимает почти весь экран (окно NPC было 640×560).
        let (vw, vh) = self.viewport;
        if vw > 0.0 && vh > 0.0 && self.popup(PopupKind::Npc).size.0 < 700.0 {
            let st = self.popup_mut(PopupKind::Npc);
            st.size = ((vw * 0.92).min(1440.0), (vh * 0.92).min(1000.0));
            st.delta = (0.0, 0.0);
        }
        // M71: витрина ещё грузится — скелетон вместо пустого окна.
        if shop.tabs.is_empty() && self.store.is_pending(Act::ShopList) {
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .p(px(crate::ui_tokens::SPACE_8))
                .child(loading_line(self.lang, pal))
                .child(skeleton_rows(pal, 6));
        }
        let active = dialog
            .shop_currency
            .as_deref()
            .and_then(|currency| shop.tabs.iter().find(|tab| tab.currency == currency))
            .or_else(|| shop.tabs.first());
        let Some(tab) = active else {
            return div()
                .px_2()
                .py_1()
                .text_color(rgb(pal.muted))
                .child(t(lang, Key::ShopEmpty));
        };
        // M70: склад обновляется по `restock_at`; срок истёк — запрос.
        // Корзина принадлежит одному торговцу: другой NPC — пустая корзина.
        if self.shop_cart_npc != dialog.id {
            self.shop_cart_npc = dialog.id.clone();
            self.shop_cart.clear();
        }
        // M70h: покупки применяем к резерву корзины до отрисовки строк.
        for (def_id, qty) in std::mem::take(&mut self.store.shop_bought) {
            super::shop_cart::consume_bought(&mut self.shop_cart, &def_id, qty);
        }
        // Корзина живёт только в валютах текущего торговца.
        self.shop_cart
            .retain(|line| shop.tabs.iter().any(|tab| tab.currency == line.currency));
        // M70e: устаревший список (предмет уже продан/выкуплен) — обновляем.
        if self.store.shop_stale {
            self.store.shop_stale = false;
            let cmd = ld2_protocol::cmd::ShopList {
                entity_id: dialog.id.clone(),
            };
            self.send_cmd(&cmd, Act::ShopList);
        }
        let now = self.now_ms();
        if shop.restock_at > 0 && shop.restock_at <= now && now >= self.shop_refresh_at {
            self.shop_refresh_at = now + 3_000;
            let cmd = ld2_protocol::cmd::ShopList {
                entity_id: dialog.id.clone(),
            };
            self.send_cmd(&cmd, Act::ShopList);
        }
        // M70: вкладки режима — вместо кнопок «Купить/Продать»;
        // M70b: третья вкладка — выкуп проданного.
        let mode = self.shop_mode;
        let npc_id = dialog.id.clone();
        let this = cx.entity();
        let modes = Tabs::new(
            "ld2-shop-mode",
            vec![
                Choice::new("goods", t(lang, Key::ShopTabGoods).to_string()),
                Choice::new("sell", t(lang, Key::ShopTabSell).to_string()),
                Choice::new("buyback", t(lang, Key::ShopTabBuyback).to_string()),
            ],
            match mode {
                ShopMode::Goods => "goods",
                ShopMode::Sell => "sell",
                ShopMode::Buyback => "buyback",
            },
        )
        .on_change(move |value, _window, acx| {
            let mode = match value.as_ref() {
                "sell" => ShopMode::Sell,
                "buyback" => ShopMode::Buyback,
                _ => ShopMode::Goods,
            };
            let npc_id = npc_id.clone();
            this.update(acx, |root, cx| {
                root.shop_mode = mode;
                // M70c: списки продажи и выкупа — из свежего `shop.list`
                // (после продаж витрина выкупа могла устареть).
                if !matches!(mode, ShopMode::Goods) {
                    let cmd = ld2_protocol::cmd::ShopList {
                        entity_id: npc_id.clone(),
                    };
                    root.send_cmd(&cmd, Act::ShopList);
                }
                cx.notify();
            });
        });
        let mode_row = div().flex().flex_row().items_center().gap_2().child(modes);
        let balance: i64 = self
            .store
            .snapshot
            .as_ref()
            .map(|snap| {
                snap.char
                    .inventory
                    .iter()
                    .filter(|item| item.def_id.as_deref() == Some(tab.currency.as_str()))
                    .map(|item| item.qty.unwrap_or(0))
                    .sum()
            })
            .unwrap_or(0);
        let mut col = div().flex().flex_col().gap_1().size_full().min_h_0();
        col = col.child(div().h(px(1.0)).bg(rgb(pal.border)));
        col = col.child(mode_row);
        col = col.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_SM))
                .text_color(rgb(pal.muted))
                .child(tf(lang, Key::ShopOwned, &[("n", &balance.to_string())])),
        );
        match mode {
            ShopMode::Goods => {
                col = self.shop_goods_block(cx, pal, dialog, tab, balance, col);
            }
            ShopMode::Sell => col = self.shop_sell_block(cx, pal, dialog, tab, col),
            ShopMode::Buyback => col = self.shop_buyback_block(cx, pal, dialog, col),
        }
        col
    }

    /// M72: части окна NPC для открытого магазина — статус-бар и
    /// вкладки валют в TitleBar (dialog.rs только подставляет их).
    pub(crate) fn shop_window_parts(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        dialog: &NpcDialogView,
    ) -> (Option<Div>, Option<AnyElement>) {
        if dialog.shop.is_none() {
            return (None, None);
        }
        (
            Some(self.shop_status_bar(cx, pal, dialog)),
            self.shop_currency_tabs(cx, pal, dialog),
        )
    }

    /// M72: магазин открыт, таймер склада идёт — нужна перерисовка.
    pub(crate) fn shop_restock_active(&self) -> bool {
        self.store
            .npc_dialog
            .as_ref()
            .and_then(|dialog| dialog.shop.as_ref())
            .is_some_and(|shop| shop.restock_at > 0)
    }

    /// M72: статус-бар окна магазина — таймер склада и кнопки
    /// «Купить»/«К диалогу» (перенесены из тела окна).
    pub(crate) fn shop_status_bar(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        dialog: &NpcDialogView,
    ) -> Div {
        let lang = self.lang;
        let left_s = dialog
            .shop
            .as_ref()
            .map(|shop| ((shop.restock_at - self.now_ms()).max(0) + 999) / 1000)
            .unwrap_or(0);
        let restock = tf(lang, Key::ShopRestockIn, &[("{t}", &restock_clock(left_s))]);
        let pending = self.store.is_pending(Act::ShopBuy);
        let empty = self.shop_cart.is_empty();
        let mut bar = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .px_2()
            .py_1()
            .border_t_1()
            .border_color(rgb(pal.border));
        bar = bar.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_XS))
                .text_color(rgb(pal.muted))
                .child(restock),
        );
        let mut right = div().flex().flex_row().gap_2().items_center();
        right = right.child(loading_act_btn_hover(
            cx,
            t(lang, Key::ShopBuyAll),
            pending,
            pal.panel,
            pal.selection,
            pal.text,
            move |root, cx| {
                if !empty {
                    root.shop_buy_all(cx);
                }
            },
        ));
        right = right.child(act_btn_hover(
            cx,
            t(lang, Key::ShopBack),
            pal.panel,
            pal.selection,
            pal.text,
            |root, cx| {
                if let Some(view) = root.store.npc_dialog.as_mut() {
                    view.shop = None;
                    view.shop_currency = None;
                }
                root.shop_cart.clear();
                let _ = cx;
            },
        ));
        bar.child(right)
    }

    /// M72: вкладки валют торговца — в TitleBar окна диалога.
    pub(crate) fn shop_currency_tabs(
        &mut self,
        cx: &mut Context<'_, Self>,
        _pal: &Palette,
        dialog: &NpcDialogView,
    ) -> Option<AnyElement> {
        let shop = dialog.shop.clone()?;
        if shop.tabs.is_empty() {
            return None;
        }
        let active = dialog
            .shop_currency
            .as_deref()
            .and_then(|c| shop.tabs.iter().find(|t| t.currency == c))
            .or_else(|| shop.tabs.first())?;
        let choices: Vec<Choice> = shop
            .tabs
            .iter()
            .map(|tab| Choice::new(tab.currency.as_str(), tab.currency_name.clone()))
            .collect();
        let this = cx.entity();
        let tabs = Tabs::new("ld2-shop-tabs", choices, active.currency.as_str()).on_change(
            move |value, _window, acx| {
                let value = value.to_string();
                this.update(acx, |root, cx| {
                    if let Some(view) = root.store.npc_dialog.as_mut() {
                        view.shop_currency = Some(value);
                    }
                    // M70: корзина живёт в валюте активной вкладки.
                    root.shop_cart.clear();
                    cx.notify();
                });
            },
        );
        Some(tabs.into_any_element())
    }

    /// M70: товары — список слева, корзина справа.
    fn shop_goods_block(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        dialog: &NpcDialogView,
        tab: &NpcShopTab,
        balance: i64,
        mut col: Div,
    ) -> Div {
        let mut list = div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_grow_1()
            .min_w_0()
            .min_h_0();
        list = list.child(
            div()
                .id("ld2-shop-goods-scroll")
                .flex()
                .flex_col()
                .gap_1()
                .flex_grow_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(
                    tab.items
                        .iter()
                        .map(|item| self.shop_goods_row(cx, pal, tab, item, balance)),
                ),
        );
        col = col.child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .flex_grow_1()
                .min_h_0()
                .child(list)
                .child(self.shop_cart_panel(cx, pal, dialog, tab)),
        );
        col
    }

    /// M70: строка товара — ЛКМ (в корзину / окно количества), ПКМ-меню.
    fn shop_goods_row(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        tab: &NpcShopTab,
        item: &NpcShopItem,
        balance: i64,
    ) -> AnyElement {
        let lang = self.lang;
        let stock = item.stock.max(0);
        // M70c: позиции в корзине резервируют остаток витрины.
        let reserved: i64 = self
            .shop_cart
            .iter()
            .filter(|line| line.def_id == item.def_id && line.currency == tab.currency)
            .map(|line| line.qty)
            .sum();
        let available = super::shop_cart::available_stock(stock, reserved);
        let sold_out = available <= 0;
        let price = item.price;
        let name = item.name.clone();
        let def_id = item.def_id.clone();
        let currency = tab.currency.clone();
        let detail = item.item.clone();
        let afford = balance >= price;
        let mut left = div().flex().flex_row().gap_2().items_center().min_w_0();
        left = left.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_MD))
                .child(name.clone()),
        );
        if item.qty > 1 {
            left = left.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .text_color(rgb(pal.muted))
                    .child(format!("×{}", item.qty)),
            );
        }
        let mut right = div().flex().flex_row().gap_2().items_center();
        right = right.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_XS))
                .text_color(rgb(if sold_out { pal.danger } else { pal.muted }))
                .child(if sold_out {
                    t(lang, Key::ShopSoldOut).to_string()
                } else {
                    format!("{available} шт.")
                }),
        );
        right = right.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_MD))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(rgb(if afford { pal.text } else { pal.danger }))
                .child(format!("{price}")),
        );
        // M70c: распроданный товар — серая строка, клик заблокирован.
        if sold_out {
            return div()
                .id(format!("ld2-shop-item-{}", item.def_id))
                .flex()
                .flex_row()
                .gap_2()
                .items_center()
                .justify_between()
                .px_1()
                .py_1()
                .rounded_md()
                .bg(rgb(pal.panel))
                .opacity(0.6)
                .child(left)
                .child(right)
                .into_any_element();
        }
        let (row_currency, row_def, row_name) = (currency.clone(), def_id.clone(), name.clone());
        let row = div()
            .id(format!("ld2-shop-item-{}", item.def_id))
            .flex()
            .flex_row()
            .gap_2()
            .items_center()
            .justify_between()
            .px_1()
            .py_1()
            .rounded_md()
            .bg(rgb(pal.panel))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(pal.selection)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.shop_pick_cart(
                        row_currency.clone(),
                        row_def.clone(),
                        row_name.clone(),
                        price,
                        stock,
                        available,
                    );
                    cx.notify();
                }),
            )
            .child(left)
            .child(right);
        let mut menu = Menu::new();
        let (add_def, add_name) = (def_id.clone(), name.clone());
        let add_currency = currency.clone();
        let this = cx.entity();
        menu = menu.item(MenuItem::new(t(lang, Key::CartAdd).to_string()).on_click(
            move |_window, acx| {
                let (def_id, name) = (add_def.clone(), add_name.clone());
                let currency = add_currency.clone();
                this.update(acx, |root, cx| {
                    root.shop_pick_cart(
                        currency.clone(),
                        def_id.clone(),
                        name.clone(),
                        price,
                        stock,
                        available,
                    );
                    cx.notify();
                });
            },
        ));
        let this = cx.entity();
        let detail_menu = detail.clone();
        menu = menu.item(MenuItem::new(t(lang, Key::MenuDesc).to_string()).on_click(
            move |_window, acx| {
                let detail = detail_menu.clone();
                this.update(acx, |root, cx| {
                    if let Some(snapshot) = &detail {
                        root.store.close_upgrade();
                        root.upgrade_progress = None;
                        root.store.item_detail = serde_json::to_value(snapshot).ok();
                        root.open_popup(PopupKind::Item);
                    }
                    cx.notify();
                });
            },
        ));
        ContextMenu::new(format!("ld2-shop-ctx-{}", item.def_id), menu)
            .child(row)
            .into_any_element()
    }
}
