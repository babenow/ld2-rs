//! M20: окно выбора количества — **переиспользуемый** компонент
//! (выброс предмета; в будущем — покупка и т.п., по указанию
//! заказчика): поле ввода цифр (`NumberInput`) + ползунок (`Slider`)
//! для донастройки, кнопки действия и отмены.

use ely::forms::{NumberInput, Slider};
use gpui::{div, prelude::*, rgb, AnyElement, Context, Div, MouseButton, Window};
use ld2_core::l10n::{t, Key};

use crate::root::{act_btn, Palette, PopupKind, Root};

/// Что делать после подтверждения (M70: покупка и продажа).
#[derive(Debug, Clone)]
pub(crate) enum QuantityAction {
    /// M70: положить партию в корзину магазина.
    CartAdd {
        currency: String,
        def_id: String,
        name: String,
        price: i64,
        max: i64,
    },
    Sell {
        entity_id: String,
        item_uid: String,
    },
}

/// Состояние открытого окна.
#[derive(Debug, Clone)]
pub struct QuantityPick {
    pub action: QuantityAction,
    pub item_name: String,
    /// Максимум (сколько есть в рюкзаке).
    pub max: i64,
    /// Выбранное количество (1..=max).
    pub qty: i64,
}

impl Root {
    /// M20: тело окна — цифры + ползунок + «Выбросить»/«Отмена».
    pub(super) fn quantity_body(&mut self, cx: &mut Context<'_, Self>, pal: &Palette) -> Div {
        let lang = self.lang;
        let pick = match self.quantity_pick.clone() {
            Some(pick) => pick,
            None => return div(),
        };
        let max = pick.max.max(1) as f64;
        let qty = pick.qty.clamp(1, pick.max) as f64;
        let (label, accent) = match pick.action {
            QuantityAction::CartAdd { .. } => (Key::CartAdd, pal.accent),
            QuantityAction::Sell { .. } => (Key::BtnSell, pal.accent),
        };

        let mut col = div()
            .flex()
            .flex_col()
            .gap_3()
            .px_3()
            .py_3()
            .size_full()
            .min_h_0();
        col = col.child(
            div()
                .text_color(rgb(pal.muted))
                .child(t(lang, Key::QtyLabel)),
        );
        // Поле ввода цифр.
        // M72: поле «резиновое» — на всю ширину окна.
        col = col.child(div().w_full().child({
            let this = cx.entity();
            NumberInput::new("ld2-quantity", qty)
                .precision(0)
                .step(1.0)
                .range(1.0, max)
                .on_change(move |v, _window, acx| {
                    this.update(acx, |root, cx| {
                        if let Some(pick) = root.quantity_pick.as_mut() {
                            let v = v.round() as i64;
                            pick.qty = v.clamp(1, pick.max);
                        }
                        cx.notify();
                    });
                })
        }));
        // Ползунок — та же величина (синхрон через состояние окна).
        col = col.child(
            Slider::new("ld2-quantity-slider", qty)
                .range(1.0, max)
                .step(1.0)
                .on_change({
                    let this = cx.entity();
                    move |v, _window, acx| {
                        this.update(acx, |root, cx| {
                            if let Some(pick) = root.quantity_pick.as_mut() {
                                let v = v.round() as i64;
                                pick.qty = v.clamp(1, pick.max);
                            }
                            cx.notify();
                        });
                    }
                }),
        );
        // Кнопки: «Все» + действие + отмена (M72).
        let mut buttons = div().flex().flex_row().gap_2().items_center();
        buttons = buttons.child(act_btn(
            cx,
            t(lang, Key::QtyAll).to_string(),
            pal.panel,
            pal.text,
            |root, cx| {
                if let Some(pick) = root.quantity_pick.as_mut() {
                    pick.qty = pick.max;
                }
                cx.notify();
            },
        ));
        buttons = buttons.child(act_btn(
            cx,
            t(lang, label).to_string(),
            accent,
            pal.accent_text,
            |root, cx| {
                let pick = root.quantity_pick.take();
                let Some(pick) = pick else { return };
                match pick.action {
                    QuantityAction::CartAdd {
                        currency,
                        def_id,
                        name,
                        price,
                        max,
                    } => {
                        root.shop_cart_add(&currency, &def_id, &name, price, pick.qty, max);
                    }
                    QuantityAction::Sell {
                        entity_id,
                        item_uid,
                    } => {
                        let cmd = ld2_protocol::cmd::ShopSell {
                            entity_id,
                            item_uid,
                            qty: Some(pick.qty),
                        };
                        root.send_cmd(&cmd, crate::root::Act::ShopSell);
                    }
                }
                root.popup_mut(PopupKind::Quantity).open = false;
                let _ = cx;
            },
        ));
        buttons = buttons.child(act_btn(
            cx,
            t(lang, Key::CancelBtn).to_string(),
            pal.panel,
            pal.text,
            |root, cx| {
                root.quantity_pick = None;
                root.popup_mut(PopupKind::Quantity).open = false;
                let _ = cx;
            },
        ));
        col = col.child(buttons);
        col
    }

    /// M72: модальная подложка — блокирует окна и витрину под окном
    /// количества (Esc/крестик/«Отмена» отменяют действие).
    pub(super) fn quantity_modal_block(&self) -> Option<AnyElement> {
        self.quantity_pick.as_ref()?;
        Some(
            div()
                .id("ld2-quantity-modal-block")
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom_0()
                .on_mouse_down(MouseButton::Left, |_, _, _| {})
                .on_mouse_up(MouseButton::Left, |_, _, _| {})
                .into_any_element(),
        )
    }

    /// M20: окно выбора количества — popup-карточка (заголовок — имя
    /// предмета; тело — [`Self::quantity_body`]).
    pub(super) fn quantity_window(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
    ) -> Option<AnyElement> {
        let pick = self.quantity_pick.clone()?;
        let title = pick.item_name.clone();
        let body = self.quantity_body(cx, pal);
        Some(self.popup_window(
            window,
            cx,
            pal,
            PopupKind::Quantity,
            title,
            None,
            body,
            None,
        ))
    }
}
