//! Магазин (RF3m/M70): вкладки «Товары/Продажа», корзина и таймер склада.

use super::shop_cart::restock_clock;
use super::*;
use crate::root::backpack::{tab_for_type, BackpackTab};
use ely::primitives::{DragGhost, Icon};
use ely::theme::IconSize;
use ld2_core::l10n::Lang;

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

/// M74: перетаскивание товара из витрины в корзину.
#[derive(Clone)]
pub(crate) struct ShopCartDrag {
    pub currency: String,
    pub def_id: String,
}

/// M84: перетаскивание предмета рюкзака в корзину продажи.
#[derive(Clone)]
pub(crate) struct ShopSellDrag {
    pub item_uid: String,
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
            // M85: корзины принадлежат торговцу — сбрасываем обе.
            self.shop_cart.clear();
            self.sell_cart.clear();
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
        // M70b/M73: «Выкуп» — отдельная вкладка справа.
        let mode = self.shop_mode;
        let npc_id = dialog.id.clone();
        let this = cx.entity();
        let left_sel = match mode {
            ShopMode::Buyback => "",
            ShopMode::Goods => "goods",
            ShopMode::Sell => "sell",
        };
        let left = Tabs::new(
            "ld2-shop-mode",
            vec![
                Choice::new("goods", t(lang, Key::ShopTabGoods).to_string()),
                Choice::new("sell", t(lang, Key::ShopTabSell).to_string()),
            ],
            left_sel,
        );
        let left = left.on_change({
            let this = this.clone();
            let npc_id = npc_id.clone();
            move |value, _window, acx| {
                let mode = if value.as_ref() == "sell" {
                    ShopMode::Sell
                } else {
                    ShopMode::Goods
                };
                let npc_id = npc_id.clone();
                this.update(acx, move |root, cx| {
                    root.shop_apply_mode(cx, mode, npc_id.clone())
                });
            }
        });
        // M76: «Выкуп» — обычная вкладка справа. Одинокий `Tabs` у Ely
        // бесконечно искал слайд-элемент и заливал журнал ошибками.
        let buyback_active = mode == ShopMode::Buyback;
        let right = div()
            .id("ld2-shop-mode-buyback")
            .px_3()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .text_size(px(crate::ui_tokens::FONT_SM))
            .text_color(rgb(if buyback_active {
                pal.accent
            } else {
                pal.muted
            }))
            .when(buyback_active, |d| {
                d.bg(rgb(pal.selection))
                    .border_b_2()
                    .border_color(rgb(pal.accent))
            })
            .hover(|style| style.bg(rgb(pal.selection)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |root, _, _, cx| {
                    root.shop_apply_mode(cx, ShopMode::Buyback, npc_id.clone())
                }),
            )
            .child(t(lang, Key::ShopTabBuyback).to_string());
        let mode_row = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(left)
            .child(right);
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
        col = col.child(self.shop_currency_row(cx, pal, dialog, tab));
        col = col.child(mode_row);
        let balance_text = super::money::money(balance);
        col = col.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_SM))
                .text_color(rgb(pal.muted))
                .child(tf(lang, Key::ShopOwned, &[("n", &balance_text)])),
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

    /// M72/M73: части окна NPC для открытого магазина — статус-бар
    /// и таймер по центру TitleBar (dialog.rs только подставляет их).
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
            self.shop_title_center(pal, dialog),
        )
    }

    /// M73: переключить вкладку магазина; «Продажа»/«Выкуп» берут
    /// свежий `shop.list` (после продаж витрина могла устареть).
    pub(crate) fn shop_apply_mode(
        &mut self,
        cx: &mut Context<'_, Self>,
        mode: ShopMode,
        npc_id: String,
    ) {
        if self.shop_mode != mode {
            if self.shop_mode == ShopMode::Sell {
                self.sell_cart.clear();
            }
            self.shop_mode = mode;
            if !matches!(mode, ShopMode::Goods) {
                let cmd = ld2_protocol::cmd::ShopList { entity_id: npc_id };
                self.send_cmd(&cmd, Act::ShopList);
            }
            cx.notify();
        }
    }

    /// M72: магазин открыт, таймер склада идёт — нужна перерисовка.
    pub(crate) fn shop_restock_active(&self) -> bool {
        self.store
            .npc_dialog
            .as_ref()
            .and_then(|dialog| dialog.shop.as_ref())
            .is_some_and(|shop| shop.restock_at > 0)
    }

    /// M72/M73: статус-бар окна магазина — «К диалогу» слева,
    /// «Купить» справа (таймер переехал в TitleBar).
    pub(crate) fn shop_status_bar(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        _dialog: &NpcDialogView,
    ) -> Div {
        let lang = self.lang;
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
        bar = bar.child(act_btn_hover(
            cx,
            t(lang, Key::ShopBack),
            pal.panel,
            pal.selection,
            pal.text,
            |root, _cx| {
                if let Some(view) = root.store.npc_dialog.as_mut() {
                    view.shop = None;
                    view.shop_currency = None;
                }
                root.shop_cart.clear();
                root.sell_cart.clear();
            },
        ));
        // M81: кнопка статус-бара зависит от вкладки: покупка → «Купить»,
        // продажа → «Продать»; в «Выкупе» корзины нет.
        match self.shop_mode {
            ShopMode::Goods => {
                let pending = self.store.is_pending(Act::ShopBuy);
                let empty = self.shop_cart.is_empty();
                bar.child(loading_act_btn_hover(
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
                ))
            }
            ShopMode::Sell => {
                let pending = self.store.is_pending(Act::ShopSell);
                let empty = self.sell_cart.is_empty();
                bar.child(loading_act_btn_hover(
                    cx,
                    t(lang, Key::BtnSell),
                    pending,
                    pal.panel,
                    pal.selection,
                    pal.text,
                    move |root, _cx| {
                        if !empty {
                            root.shop_sell_all();
                        }
                    },
                ))
            }
            ShopMode::Buyback => bar,
        }
    }

    /// M77: корзина живёт только в открытом окне торговли; любое закрытие
    /// диалога (в том числе серверное) возвращает резерв продавцу.
    pub(crate) fn drop_cart_without_dialog(&mut self) {
        super::shop_cart::drop_without_dialog(
            &mut self.shop_cart,
            &mut self.shop_cart_npc,
            self.store.npc_dialog.is_some(),
        );
    }

    /// M77: таймер респавна по центру TitleBar — иконка слева, обычная
    /// полоса прогресса, под ней обратный отсчёт.
    pub(crate) fn shop_title_center(
        &self,
        pal: &Palette,
        dialog: &NpcDialogView,
    ) -> Option<AnyElement> {
        let shop = dialog.shop.as_ref()?;
        let left_ms = (shop.restock_at - self.now_ms()).max(0);
        let left_s = (left_ms + 999) / 1000;
        let total = (shop.restock_s.max(1) * 1000) as f32;
        let progress = (left_ms as f32 / total).clamp(0.0, 1.0);
        Some(
            div()
                .relative()
                .w_full()
                .h_full()
                .flex()
                .flex_col()
                // M78: подпись по центру шапки, прогресс — во всю ширину окна
                // по нижней кромке TitleBar.
                .items_center()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(IconName::Clock)
                                .size(IconSize::Xs)
                                .color(rgb(pal.muted)),
                        )
                        .child(
                            div()
                                .text_size(px(crate::ui_tokens::FONT_XS))
                                .text_color(rgb(pal.muted))
                                .child(tf(
                                    self.lang,
                                    Key::ShopRestockIn,
                                    &[("{t}", &restock_clock(left_s))],
                                )),
                        ),
                )
                .child(
                    // M78b: полоса выровнена по контенту — те же отступы,
                    // что у тела окна (SPACE_12 = 12 px).
                    div()
                        .absolute()
                        .left(px(crate::ui_tokens::SPACE_12))
                        .right(px(crate::ui_tokens::SPACE_12))
                        .bottom(px(4.0))
                        .h(px(4.0))
                        .rounded_full()
                        .bg(rgb(pal.border))
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(rgb(pal.accent))
                                .w(gpui::relative(progress)),
                        ),
                )
                .into_any_element(),
        )
    }

    /// M73: выбор валюты торговца в теле окна — иконки с тултипами
    /// (название валюты при наведении), активная подсвечена.
    fn shop_currency_row(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        dialog: &NpcDialogView,
        active: &NpcShopTab,
    ) -> Div {
        let Some(shop) = dialog.shop.clone() else {
            return div();
        };
        let mut row = div().flex().flex_row().items_center().gap_1();
        for tab in &shop.tabs {
            let selected = tab.currency == active.currency;
            let currency = tab.currency.clone();
            let tint = if selected { pal.text } else { pal.muted };
            let button = div()
                .id(format!("ld2-shop-cur-{}", tab.currency))
                .flex()
                .items_center()
                .justify_center()
                .w(px(30.0))
                .h(px(22.0))
                .rounded_md()
                .bg(rgb(if selected { pal.selection } else { pal.panel }))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(pal.selection)))
                .tooltip(Tooltip::text(tab.currency_name.clone()))
                .on_click(cx.listener(move |root, _, _, cx| {
                    if let Some(view) = root.store.npc_dialog.as_mut() {
                        view.shop_currency = Some(currency.clone());
                    }
                    // M70: корзина живёт в валюте активной вкладки.
                    root.shop_cart.clear();
                    cx.notify();
                }))
                .child(fa_icon(currency_icon(&tab.currency), px(15.0), rgb(tint)));
            row = row.child(button);
        }
        row
    }

    /// M83: строка фильтра — поиск по названию и доступные категории.
    pub(super) fn shop_filter_row(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        cats: Vec<BackpackTab>,
    ) -> Div {
        let lang = self.lang;
        let mut chips = div().flex().flex_row().flex_wrap().gap_1();
        for cat in std::iter::once(BackpackTab::All).chain(cats) {
            let active = self.shop_category == cat;
            let label = category_label(lang, cat);
            chips = chips.child(
                div()
                    .id(format!("ld2-shop-cat-{}", cat.as_str()))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(if active { pal.selection } else { pal.panel }))
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .text_color(rgb(if active { pal.text } else { pal.muted }))
                    .hover(|style| style.bg(rgb(pal.selection)))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |root, _, _, cx| {
                            root.shop_category = cat;
                            cx.notify();
                        }),
                    )
                    .child(label),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_1()
            .mb_2()
            .child(div().w(px(300.0)).child(self.ti(&self.shop_search).clone()))
            .child(chips)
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
        let query = self.ti(&self.shop_search).read(cx).text().to_lowercase();
        let category = self.shop_category;
        let visible: Vec<&NpcShopItem> = tab
            .items
            .iter()
            .filter(|item| shop_item_matches(item, category, &query))
            .collect();
        let cats = shop_categories(
            tab.items
                .iter()
                .filter_map(|item| item.item.as_ref())
                .map(|snap| snap.item_type.as_str()),
        );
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
                    visible
                        .iter()
                        .map(|item| self.shop_goods_row(cx, pal, tab, item, balance)),
                ),
        );
        col = col.child(self.shop_filter_row(cx, pal, cats));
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
                .child(super::money::money(price)),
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
                    // M74: после drag клик подавлен самим gpui.
                    if cx.has_active_drag() {
                        return;
                    }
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
        // M74: перетаскивание строки в корзину (альтернатива клику).
        let ghost_name = name.clone();
        let row = row.on_drag(
            ShopCartDrag {
                currency: currency.clone(),
                def_id: def_id.clone(),
            },
            move |_, _, _, cx| DragGhost::new(ghost_name.clone().into(), None, cx),
        );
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

/// M73/M74: иконка валютной вкладки — монеты и самоцветы (FA),
/// никаких «долларов»: мир — фэнтези, а не шутер.
fn currency_icon(currency: &str) -> &'static str {
    match currency {
        "gem_str" => "solid/gem",
        _ => "solid/coins",
    }
}

/// M83: предмет проходит фильтр категории и поиска.
pub(super) fn shop_item_matches(item: &NpcShopItem, category: BackpackTab, query: &str) -> bool {
    if !shop_name_matches(&item.name, query) {
        return false;
    }
    category == BackpackTab::All
        || item
            .item
            .as_ref()
            .is_some_and(|snap| tab_for_type(&snap.item_type) == category)
}

/// M83: поиск по названию без учёта регистра (пустой запрос — всё).
pub(super) fn shop_name_matches(name: &str, query: &str) -> bool {
    query.is_empty() || name.to_lowercase().contains(query)
}

/// M83: категории, реально встречающиеся среди предметов, в порядке вкладок.
pub(super) fn shop_categories<'a>(types: impl Iterator<Item = &'a str>) -> Vec<BackpackTab> {
    let mut out: Vec<BackpackTab> = Vec::new();
    for item_type in types {
        let category = tab_for_type(item_type);
        if category != BackpackTab::All && !out.contains(&category) {
            out.push(category);
        }
    }
    out.sort_by_key(|cat| category_order(*cat));
    out
}

/// M83: порядок категорий — как во вкладках рюкзака.
fn category_order(category: BackpackTab) -> u8 {
    match category {
        BackpackTab::All => 0,
        BackpackTab::Weapon => 1,
        BackpackTab::Armor => 2,
        BackpackTab::Potion => 3,
        BackpackTab::Magic => 4,
        BackpackTab::Recipe => 5,
        BackpackTab::Material => 6,
        BackpackTab::Tool => 7,
        BackpackTab::Bag => 8,
        BackpackTab::Artifact => 9,
        BackpackTab::Gem => 10,
        BackpackTab::Currencies => 11,
        BackpackTab::Other => 12,
    }
}

/// M83: подпись категории (чип «Все» — отдельный ключ).
fn category_label(lang: Lang, category: BackpackTab) -> String {
    if category == BackpackTab::All {
        return t(lang, Key::QtyAll).to_string();
    }
    BackpackTab::all()
        .iter()
        .find(|(cat, _)| *cat == category)
        .map(|(_, key)| t(lang, *key).to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_really_present_and_ordered() {
        let cats = shop_categories(["potion", "potion", "armor", "weapon"].into_iter());
        assert_eq!(
            cats,
            vec![BackpackTab::Weapon, BackpackTab::Armor, BackpackTab::Potion]
        );
        assert!(shop_categories(std::iter::empty()).is_empty());
    }

    #[test]
    fn name_filter_ignores_case_and_empty_query() {
        assert!(shop_name_matches("Зелье лечения", ""));
        assert!(shop_name_matches("Зелье лечения", "зель"));
        assert!(!shop_name_matches("Зелье лечения", "меч"));
    }
}
