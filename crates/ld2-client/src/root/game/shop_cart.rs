//! M70: корзина магазина и таймер склада (часть окна магазина).

use super::shop::ShopCartDrag;
use super::*;
use crate::root::quantity::{QuantityAction, QuantityPick};

/// M70c: свободный остаток витрины с учётом резерва в корзине.
pub(crate) fn available_stock(stock: i64, reserved: i64) -> i64 {
    (stock.max(0) - reserved.max(0)).max(0)
}

/// M77: корзина живёт только в открытом окне торговли — закрытие диалога
/// (крестик, Esc, скрим, серверное закрытие) возвращает резерв продавцу.
pub(crate) fn drop_without_dialog(
    lines: &mut Vec<ShopCartLine>,
    npc: &mut String,
    has_dialog: bool,
) {
    if !has_dialog && !lines.is_empty() {
        lines.clear();
        npc.clear();
    }
}

/// M70: строка корзины — партия товара (цена за партию в валюте вкладки).
#[derive(Debug, Clone)]
pub(crate) struct ShopCartLine {
    pub currency: String,
    pub def_id: String,
    pub name: String,
    pub price: i64,
    pub qty: i64,
}

/// M70h: снять резерв с корзины по факту покупки (ack `shop.buy`).
pub(crate) fn consume_bought(lines: &mut Vec<ShopCartLine>, def_id: &str, qty: i64) {
    let mut left = qty.max(0);
    lines.retain_mut(|line| {
        if left <= 0 || line.def_id != def_id {
            return true;
        }
        let take = line.qty.min(left);
        line.qty -= take;
        left -= take;
        line.qty > 0
    });
}

impl Root {
    /// M70: ЛКМ по товару — сразу в корзину, а при запасе >1 — окно количества.
    pub(crate) fn shop_pick_cart(
        &mut self,
        currency: String,
        def_id: String,
        name: String,
        price: i64,
        stock: i64,
        available: i64,
    ) {
        tracing::debug!("shop: клик по товару {def_id}, свободно {available} из {stock}");
        if available > 1 {
            self.quantity_pick = Some(QuantityPick {
                item_name: name.clone(),
                max: available,
                qty: 1,
                action: QuantityAction::CartAdd {
                    currency,
                    def_id,
                    name,
                    price,
                    max: available,
                },
            });
            self.open_popup(PopupKind::Quantity);
        } else {
            self.shop_cart_add(&currency, &def_id, &name, price, 1, stock);
        }
    }

    /// M70: добавить в корзину (склейка по товару валюты вкладки).
    pub(crate) fn shop_cart_add(
        &mut self,
        currency: &str,
        def_id: &str,
        name: &str,
        price: i64,
        qty: i64,
        max: i64,
    ) {
        cart_add(&mut self.shop_cart, currency, def_id, name, price, qty, max);
    }

    /// M74: приём перетащенного товара — то же, что клик по витрине.
    pub(crate) fn shop_drop_cart(
        &mut self,
        cx: &mut Context<'_, Self>,
        currency: &str,
        def_id: &str,
    ) {
        let Some(shop) = self.store.npc_dialog.as_ref().and_then(|d| d.shop.clone()) else {
            return;
        };
        let Some(tab) = shop.tabs.iter().find(|t| t.currency == currency) else {
            return;
        };
        let Some(item) = tab.items.iter().find(|i| i.def_id == def_id) else {
            return;
        };
        let reserved: i64 = self
            .shop_cart
            .iter()
            .filter(|line| line.def_id == def_id && line.currency == currency)
            .map(|line| line.qty)
            .sum();
        let available = available_stock(item.stock, reserved);
        if available <= 0 {
            return;
        }
        let (name, price, stock) = (item.name.clone(), item.price, item.stock);
        self.shop_pick_cart(
            currency.to_string(),
            def_id.to_string(),
            name,
            price,
            stock,
            available,
        );
        cx.notify();
    }

    /// M70: панель корзины — строки, итог и «Купить всё».
    pub(crate) fn shop_cart_panel(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        _dialog: &NpcDialogView,
        tab: &NpcShopTab,
    ) -> Div {
        let lang = self.lang;
        let lines: Vec<ShopCartLine> = self
            .shop_cart
            .iter()
            .filter(|line| line.currency == tab.currency)
            .cloned()
            .collect();
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_1()
            .w(px(210.0))
            .flex_shrink_0()
            .rounded_md()
            .bg(rgb(pal.panel))
            .px_2()
            .py_1();
        // M74: корзина — зона приёма перетаскиваемого товара.
        let drop_this = cx.entity();
        let accent = pal.accent;
        panel = panel
            .drag_over::<ShopCartDrag>(move |style, _, _, _| {
                style.border_1().border_color(rgb(accent))
            })
            .on_drop::<ShopCartDrag>(move |drag, _, acx| {
                let (currency, def_id) = (drag.currency.clone(), drag.def_id.clone());
                drop_this.update(acx, |root, cx| root.shop_drop_cart(cx, &currency, &def_id));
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
        }
        let mut total = 0_i64;
        let mut rows = div().flex().flex_col().gap_1();
        for line in &lines {
            total += line.price * line.qty;
            let line = line.clone();
            rows = rows.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(crate::ui_tokens::FONT_XS))
                                    .child(line.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(crate::ui_tokens::FONT_XS))
                                    .text_color(rgb(pal.muted))
                                    .child(format!(
                                        "{} × {} = {}",
                                        line.qty,
                                        line.price,
                                        line.price * line.qty
                                    )),
                            ),
                    )
                    .child(act_btn_hover(
                        cx,
                        "×".to_string(),
                        pal.panel,
                        pal.danger,
                        pal.text,
                        move |root, cx| {
                            root.shop_cart.retain(|l| l.def_id != line.def_id);
                            cx.notify();
                        },
                    )),
            );
        }
        panel = panel.child(rows);
        // Кнопка «Купить всё» — внизу панели на всю высоту окна.
        panel = panel.child(div().flex_grow_1().min_h_0());
        panel = panel.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_MD))
                .font_weight(gpui::FontWeight::BOLD)
                .child(format!("{total}")),
        );
        // M72: «Купить» и «К диалогу» — в статус-баре окна (shop_status_bar).
        panel
    }
}

impl Root {
    /// M72: «Купить» из статус-бара — отправить `shop.buy` по строкам
    /// корзины (резерв снимается ack-ами; корзина не чистится сразу).
    pub(crate) fn shop_buy_all(&mut self, cx: &mut Context<'_, Self>) {
        let Some(entity_id) = self
            .store
            .npc_dialog
            .as_ref()
            .map(|dialog| dialog.id.clone())
        else {
            return;
        };
        for line in self.shop_cart.clone() {
            let cmd = ld2_protocol::cmd::ShopBuy {
                entity_id: entity_id.clone(),
                currency: line.currency,
                def_id: line.def_id,
                qty: Some(line.qty),
            };
            self.send_cmd(&cmd, Act::ShopBuy);
        }
        cx.notify();
    }
}

/// M70: чистая логика корзины — в корзине товары одной валюты (вкладки).
pub(crate) fn cart_add(
    lines: &mut Vec<ShopCartLine>,
    currency: &str,
    def_id: &str,
    name: &str,
    price: i64,
    qty: i64,
    max: i64,
) {
    lines.retain(|line| line.currency == currency);
    if let Some(line) = lines.iter_mut().find(|line| line.def_id == def_id) {
        line.qty = (line.qty + qty).clamp(1, max);
        return;
    }
    lines.push(ShopCartLine {
        currency: currency.to_string(),
        def_id: def_id.to_string(),
        name: name.to_string(),
        price,
        qty: qty.clamp(1, max),
    });
}

/// M70: подпись таймера склада мм:сс.
pub(crate) fn restock_clock(left_s: i64) -> String {
    let left = left_s.max(0);
    format!("{:02}:{:02}", left / 60, left % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M70: корзина склеивает одинаковые товары и не превышает остаток.
    #[test]
    fn cart_merges_clamps_and_keeps_one_currency() {
        let mut lines = Vec::new();
        cart_add(&mut lines, "gold_coin", "potion_heal", "Зелье", 25, 2, 5);
        cart_add(&mut lines, "gold_coin", "potion_heal", "Зелье", 25, 9, 5);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].qty, 5, "не больше остатка склада");
        cart_add(&mut lines, "gem_str", "rune_fire", "Руна", 4, 1, 2);
        assert_eq!(lines.len(), 1, "другая валюта вытесняет прежние строки");
        assert_eq!(lines[0].def_id, "rune_fire");
    }

    /// M77: закрытие торговли очищает корзину и забывает торговца.
    #[test]
    fn drop_without_dialog_clears_cart() {
        let mut lines = Vec::new();
        let mut npc = String::new();
        cart_add(&mut lines, "gold_coin", "potion_heal", "Зелье", 25, 1, 5);
        npc.push_str("npc_elder");
        drop_without_dialog(&mut lines, &mut npc, true);
        assert_eq!(lines.len(), 1, "окно открыто — корзина на месте");
        drop_without_dialog(&mut lines, &mut npc, false);
        assert!(lines.is_empty(), "окно закрыто — корзина очищена");
        assert!(npc.is_empty(), "торговец забыт");
    }

    /// M70: таймер — минуты и секунды с ведущими нулями.
    #[test]
    fn restock_clock_formats_minutes_and_seconds() {
        assert_eq!(restock_clock(0), "00:00");
        assert_eq!(restock_clock(65), "01:05");
        assert_eq!(restock_clock(3600), "60:00");
    }

    /// M70c: корзина резервирует остаток — свободно = склад минус корзина.
    #[test]
    fn available_stock_reserves_cart_quantity() {
        assert_eq!(available_stock(4, 0), 4);
        assert_eq!(available_stock(4, 3), 1);
        assert_eq!(available_stock(4, 5), 0);
        assert_eq!(available_stock(0, 0), 0);
        assert_eq!(available_stock(-2, 1), 0);
    }

    /// M70h: покупка снимает резерв ровно на купленное количество.
    #[test]
    fn consume_bought_reduces_and_removes_lines() {
        let mut lines = vec![
            ShopCartLine {
                currency: "gold_coin".into(),
                def_id: "potion_heal".into(),
                name: "Зелье".into(),
                price: 25,
                qty: 3,
            },
            ShopCartLine {
                currency: "gold_coin".into(),
                def_id: "herb".into(),
                name: "Трава".into(),
                price: 10,
                qty: 1,
            },
        ];
        consume_bought(&mut lines, "potion_heal", 2);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].qty, 1);
        consume_bought(&mut lines, "potion_heal", 5);
        assert_eq!(lines.len(), 1, "проданная строка исчезла");
        assert_eq!(lines[0].def_id, "herb");
        consume_bought(&mut lines, "unknown", 1);
        assert_eq!(lines.len(), 1);
    }
}
