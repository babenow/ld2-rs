//! M64: нижняя панель действий — отдельный layout внизу игрового экрана.
//!
//! Слева «Атака» по центру высоты, справа два зелья друг над другом,
//! между ними два ряда по 5 ячеек: «Приёмы» (только магия) и «Действия»
//! (приём/предмет/используемый навык). Над ячейкой — горячая клавиша,
//! под ней — полоса кулдауна (свой/мировой). Назначение — ПКМ по ячейке.

use crate::ui_tokens::{FONT_SM, FONT_XS};
use ld2_core::config::ActionBinding;
use ld2_core::domain;
use ld2_core::l10n::{t, Key};
use ld2_core::store::AppStore;
use ld2_protocol::evt::StateSnapshot;
use ld2_protocol::types::{ItemSnapshot, RuneInfo};

use super::*;

/// Ряды панели: «Приёмы», «Действия», зелья.
pub(crate) const BAR_SPELLS: u8 = 0;
pub(crate) const BAR_ACTIONS: u8 = 1;
pub(crate) const BAR_POTION: u8 = 2;
/// Ячеек в ряду (верхний/нижний ряд и максимум зелий).
pub(crate) const BAR_SLOTS: usize = 5;
/// Горячие клавиши: верхний ряд — 1…5, нижний — F1…F5.
const ROW_KEYS: [&str; BAR_SLOTS] = ["1", "2", "3", "4", "5"];
const ROW_KEYS_F: [&str; BAR_SLOTS] = ["f1", "f2", "f3", "f4", "f5"];
const SLOT_W: f32 = 46.0;

impl Root {
    /// M64: панель действий внизу экрана.
    pub(crate) fn action_bar(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        snap: &StateSnapshot,
    ) -> Div {
        let now_ms = self.now_ms();
        let global_left = self.store.global_cooldown_left(now_ms);

        // Слева — «Атака» по центру высоты layout.
        let attack = match self.store.target.clone() {
            None => action_disabled(
                "ld2-action-bar-attack",
                t(self.lang, Key::Attack).to_string(),
                t(self.lang, Key::HotbarNoTarget).to_string(),
                pal,
            )
            .into_any_element(),
            Some(id) => {
                let (ok, left) = AppStore::action_ready(0, global_left);
                if ok {
                    btn(
                        cx,
                        t(self.lang, Key::Attack).to_string(),
                        pal.danger,
                        0xffffff,
                        Click::Attack(id),
                    )
                    .into_any_element()
                } else {
                    cd_disabled(
                        "ld2-action-bar-attack",
                        t(self.lang, Key::Attack).to_string(),
                        left,
                        self.lang,
                        pal,
                    )
                    .into_any_element()
                }
            }
        };

        let rows = div()
            .flex()
            .flex_col()
            .gap_1()
            .items_center()
            .child(self.action_row(cx, pal, snap, BAR_SPELLS, now_ms, global_left))
            .child(self.action_row(cx, pal, snap, BAR_ACTIONS, now_ms, global_left));

        let potions = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(self.action_potion(cx, pal, snap, 0, now_ms, global_left))
            .child(self.action_potion(cx, pal, snap, 1, now_ms, global_left));

        div()
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_3()
            .w_full()
            .px_3()
            .py_2()
            .rounded_md()
            .bg(rgb(pal.panel))
            .border_1()
            .border_color(rgb(pal.border))
            .child(div().flex().items_center().h(px(96.0)).child(attack))
            .child(rows)
            .child(potions)
            .children(self.action_pick_panel(cx, pal, snap))
    }

    /// Один ряд из пяти ячеек (с горячими клавишами над кнопками).
    fn action_row(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        snap: &StateSnapshot,
        bar: u8,
        now_ms: i64,
        global_left: i64,
    ) -> Div {
        let keys = if bar == BAR_SPELLS {
            ROW_KEYS
        } else {
            ROW_KEYS_F
        };
        let mut row = div().flex().flex_row().gap_2().items_end();
        for (slot, key) in keys.iter().enumerate() {
            let binding = self.action_binding(bar, slot as u8).cloned();
            let (label, own_left, total) = self.action_slot_view(snap, binding.as_ref(), now_ms);
            let (_ok, left) = AppStore::action_ready(own_left, global_left);
            let frac = if total > 0 {
                (left as f32 / total.max(1) as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut cell = div()
                .id(format!("ld2-action-{bar}-{slot}"))
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .text_size(px(FONT_XS))
                        .text_color(rgb(pal.muted))
                        .child(*key),
                );
            let button = div()
                .w(px(SLOT_W))
                .h(px(SLOT_W))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .text_size(px(FONT_XS))
                .text_color(rgb(if binding.is_some() {
                    pal.text
                } else {
                    pal.muted
                }))
                .bg(rgb(if binding.is_some() {
                    pal.panel
                } else {
                    pal.border
                }))
                .border_1()
                .border_color(rgb(pal.border))
                .hover(move |s| s.border_color(rgb(pal.accent)))
                .child(label)
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.on_click(
                            Click::ActionSlotUse {
                                bar,
                                slot: slot as u8,
                            },
                            cx,
                        );
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.on_click(
                            Click::ActionSlotPick {
                                bar,
                                slot: slot as u8,
                            },
                            cx,
                        );
                    }),
                );
            cell = cell.child(button).child(
                div()
                    .w(px(SLOT_W))
                    .h(px(3.0))
                    .rounded_md()
                    .bg(rgb(pal.border))
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(frac))
                            .rounded_md()
                            .bg(rgb(pal.accent)),
                    ),
            );
            row = row.child(cell);
        }
        row
    }

    /// Ячейка зелья (правый край, друг над другом).
    fn action_potion(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        snap: &StateSnapshot,
        slot: usize,
        now_ms: i64,
        global_left: i64,
    ) -> Div {
        let binding = self.action_binding(BAR_POTION, slot as u8).cloned();
        let (label, own_left, total) = self.action_slot_view(snap, binding.as_ref(), now_ms);
        let (ok, left) = AppStore::action_ready(own_left, global_left);
        let frac = if total > 0 {
            (left as f32 / total.max(1) as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let name = t(
            self.lang,
            if slot == 0 {
                Key::ActionPotion1
            } else {
                Key::ActionPotion2
            },
        );
        let mut cell = div()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .child(
                div()
                    .text_size(px(FONT_XS))
                    .text_color(rgb(pal.muted))
                    .child(name),
            )
            .child(
                div()
                    .w(px(SLOT_W))
                    .h(px(SLOT_W))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .text_size(px(FONT_XS))
                    .text_color(rgb(if binding.is_some() {
                        pal.text
                    } else {
                        pal.muted
                    }))
                    .bg(rgb(if binding.is_some() {
                        pal.panel
                    } else {
                        pal.border
                    }))
                    .border_1()
                    .border_color(rgb(pal.border))
                    .child(label.clone())
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.on_click(
                                Click::ActionSlotUse {
                                    bar: BAR_POTION,
                                    slot: slot as u8,
                                },
                                cx,
                            );
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.on_click(
                                Click::ActionSlotPick {
                                    bar: BAR_POTION,
                                    slot: slot as u8,
                                },
                                cx,
                            );
                        }),
                    ),
            );
        if !ok && binding.is_some() {
            cell = cell.child(
                div()
                    .text_size(px(FONT_XS))
                    .text_color(rgb(pal.muted))
                    .child(format!("{label} · {}", cooldown_reason(self.lang, left))),
            );
        }
        cell.child(
            div()
                .w(px(SLOT_W))
                .h(px(3.0))
                .rounded_md()
                .bg(rgb(pal.border))
                .child(
                    div()
                        .h_full()
                        .w(gpui::relative(frac))
                        .rounded_md()
                        .bg(rgb(pal.accent)),
                ),
        )
    }

    /// Подпись, свой остаток кулдауна и его полная длительность для
    /// привязки. Пустая ячейка — «Пусто», без кулдауна.
    fn action_slot_view(
        &self,
        snap: &StateSnapshot,
        binding: Option<&ActionBinding>,
        now_ms: i64,
    ) -> (String, i64, i64) {
        let Some(b) = binding else {
            return (t(self.lang, Key::ActionAssignEmpty).to_string(), 0, 0);
        };
        match b.kind.as_str() {
            "spell" => match rune_by_id(snap, &b.id) {
                Some((_, rune)) => {
                    let (left, total) = rune
                        .def_id
                        .as_deref()
                        .and_then(|d| self.store.item_cd_bar(d, now_ms))
                        .unwrap_or((0, 0));
                    (rune.name.clone(), left, total)
                }
                None => (b.id.clone(), 0, 0),
            },
            "item" => {
                let name = snap
                    .char
                    .inventory
                    .iter()
                    .find(|i| i.def_id.as_deref() == Some(b.id.as_str()))
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| b.id.clone());
                let (left, total) = self.store.item_cd_bar(&b.id, now_ms).unwrap_or((0, 0));
                (name, left, total)
            }
            "skill" => {
                let left = self.own_cd_left_ms(&b.id, now_ms).max(0);
                (skill_label(snap, &b.id), left, left.max(0))
            }
            _ => (b.id.clone(), 0, 0),
        }
    }

    /// Открытый список назначения (ПКМ по ячейке) — всплывает над панелью.
    fn action_pick_panel(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        snap: &StateSnapshot,
    ) -> Option<gpui::AnyElement> {
        let (bar, slot) = self.action_pick?;
        let mut list = div().flex().flex_col().gap_1().child(
            div()
                .text_size(px(FONT_SM))
                .font_weight(gpui::FontWeight::BOLD)
                .child(t(self.lang, Key::ActionAssignTitle)),
        );
        // Список доступных действий: только кнопки, которые реально
        // умеет применять клиент (иначе привязка была бы мёртвой).
        let mut any = false;
        if bar == BAR_SPELLS {
            for (id, name) in spell_options(snap) {
                any = true;
                list =
                    list.child(self.action_pick_row(cx, pal, (bar, slot), ("spell", &id, &name)));
            }
        }
        if bar != BAR_SPELLS {
            for (id, name) in item_options(snap) {
                any = true;
                list = list.child(self.action_pick_row(cx, pal, (bar, slot), ("item", &id, &name)));
            }
            for (id, name) in skill_options(snap) {
                any = true;
                list =
                    list.child(self.action_pick_row(cx, pal, (bar, slot), ("skill", &id, &name)));
            }
        }
        if !any {
            list = list.child(
                div()
                    .text_size(px(FONT_SM))
                    .text_color(rgb(pal.muted))
                    .child(t(self.lang, Key::ActionAssignEmpty)),
            );
        }
        let clear = self.action_pick_cell(cx, pal, Key::ActionAssignClear, move |this, cx| {
            this.action_slot_clear(bar, slot, cx);
        });
        let close = self.action_pick_cell(cx, pal, Key::CancelBtn, move |this, cx| {
            this.action_pick = None;
            cx.notify();
        });
        Some(
            div()
                .absolute()
                .bottom(px(112.0))
                .left(px(0.0))
                .w_full()
                .flex()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w(px(420.0))
                        .max_h(px(300.0))
                        .p_2()
                        .rounded_md()
                        .bg(rgb(pal.panel))
                        .border_1()
                        .border_color(rgb(pal.border))
                        .child(list)
                        .child(clear)
                        .child(close),
                )
                .into_any_element(),
        )
    }

    fn action_pick_row(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        cell: (u8, u8),
        pick: (&'static str, &str, &str),
    ) -> Div {
        let (kind, id, name) = pick;
        let id_owned = id.to_string();
        let label = name.to_string();
        let (bar, slot) = cell;
        act_btn(cx, label, pal.border, pal.text, move |this, cx| {
            this.action_bind(bar, slot, kind, &id_owned, cx);
        })
    }

    fn action_pick_cell(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        key: Key,
        f: impl FnOnce(&mut Root, &mut Context<'_, Root>) + 'static,
    ) -> Div {
        act_btn(cx, t(self.lang, key).to_string(), pal.border, pal.text, f)
    }

    /// Привязка ячейки из конфига.
    pub(crate) fn action_binding(&self, bar: u8, slot: u8) -> Option<&ActionBinding> {
        self.config
            .action_bar
            .iter()
            .find(|b| b.bar == bar && b.slot == slot)
    }

    /// Назначить действие в ячейку и сохранить конфиг.
    pub(crate) fn action_bind(
        &mut self,
        bar: u8,
        slot: u8,
        kind: &str,
        id: &str,
        cx: &mut Context<'_, Self>,
    ) {
        self.config
            .action_bar
            .retain(|b| !(b.bar == bar && b.slot == slot));
        self.config.action_bar.push(ActionBinding {
            bar,
            slot,
            kind: kind.to_string(),
            id: id.to_string(),
        });
        self.action_pick = None;
        self.save_config();
        cx.notify();
    }

    /// Очистить ячейку.
    pub(crate) fn action_slot_clear(&mut self, bar: u8, slot: u8, cx: &mut Context<'_, Self>) {
        self.config
            .action_bar
            .retain(|b| !(b.bar == bar && b.slot == slot));
        self.action_pick = None;
        self.save_config();
        cx.notify();
    }

    /// M64: применить привязку ячейки (клик/горячая клавиша).
    pub(crate) fn action_slot_use(&mut self, bar: u8, slot: u8, cx: &mut Context<'_, Self>) {
        let Some(b) = self.action_binding(bar, slot).cloned() else {
            return;
        };
        let now = self.now_ms();
        if self.store.global_cooldown_left(now) > 0 {
            return;
        }
        match b.kind.as_str() {
            "spell" => {
                let Some((staff_uid, socket_index)) = parse_rune_id(&b.id) else {
                    return;
                };
                // Кулдаун руны уже проверяется сервером; клиентский
                // бар показывает `item_cd_bar` по def_id.
                self.on_click(
                    Click::RuneCast {
                        staff_uid,
                        socket_index,
                    },
                    cx,
                );
            }
            "item" => {
                let uid = self.store.snapshot.as_ref().and_then(|s| {
                    s.char
                        .inventory
                        .iter()
                        .find(|i| i.def_id.as_deref() == Some(b.id.as_str()))
                        .map(|i| i.uid.clone())
                });
                if let Some(uid) = uid {
                    self.on_click(Click::UseItem(uid), cx);
                }
            }
            "skill" if b.id == domain::SKILL_POWER_STRIKE => {
                let own = self.own_cd_left_ms(domain::SKILL_POWER_STRIKE, now);
                let open = self
                    .store
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| power_strike_open(&s.char.skills));
                if AppStore::action_ready(own, 0).0 && open {
                    self.on_click(Click::PowerStrike, cx);
                }
            }
            _ => {}
        }
    }
}

/// Разобрать id приёма `"{staff_uid}:{socket}"`.
fn parse_rune_id(id: &str) -> Option<(String, u32)> {
    let (uid, idx) = id.rsplit_once(':')?;
    Some((uid.to_string(), idx.parse().ok()?))
}

/// Найти руну по id привязки.
fn rune_by_id<'a>(snap: &'a StateSnapshot, id: &str) -> Option<(&'a ItemSnapshot, &'a RuneInfo)> {
    let (uid, idx) = parse_rune_id(id)?;
    for item in equipped_rune_items(snap) {
        if item.uid != uid {
            continue;
        }
        for socket in item.sockets.iter().flatten() {
            if socket.index == idx {
                return socket.rune.as_ref().map(|rune| (item, rune));
            }
        }
    }
    None
}

/// Варианты для верхнего ряда: руны надетой экипировки.
fn spell_options(snap: &StateSnapshot) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for item in equipped_rune_items(snap) {
        for socket in item.sockets.iter().flatten() {
            let Some(rune) = &socket.rune else { continue };
            if rune.spell.is_empty() || rune.word_owner == Some(false) {
                continue;
            }
            out.push((
                format!("{}:{}", item.uid, socket.index),
                format!("{} (−{})", rune.name, rune.cost.unwrap_or(1)),
            ));
        }
    }
    out
}

/// Варианты-предметы: расходники рюкзака (зелья/бинты/свитки).
fn item_options(snap: &StateSnapshot) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for item in &snap.char.inventory {
        let Some(def_id) = item.def_id.clone() else {
            continue;
        };
        if !matches!(
            item.item_type.as_str(),
            domain::ITEM_POTION | domain::ITEM_BANDAGE | domain::ITEM_SCROLL
        ) {
            continue;
        }
        if out.iter().any(|(id, _)| id == &def_id) {
            continue;
        }
        let label = if item.qty.unwrap_or(1) > 1 {
            format!("{} ×{}", item.name, item.qty.unwrap_or(1))
        } else {
            item.name.clone()
        };
        out.push((def_id, label));
    }
    out
}

/// Варианты-навыки: только те, что клиент умеет применять.
fn skill_options(snap: &StateSnapshot) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if power_strike_open(&snap.char.skills) {
        out.push((
            domain::SKILL_POWER_STRIKE.to_string(),
            skill_label(snap, domain::SKILL_POWER_STRIKE),
        ));
    }
    out
}

/// Отображаемое имя навыка (из снапшота, иначе id).
fn skill_label(snap: &StateSnapshot, skill: &str) -> String {
    snap.char
        .skills
        .iter()
        .find(|s| s.id == skill)
        .and_then(|s| s.name.clone())
        .unwrap_or_else(|| skill.to_string())
}

/// M14/F4: недоступная кнопка панели — причина в тултипе (тултипы
/// используются и для включённых кнопок — egui-паритет M11.4).
fn action_disabled(id: &str, label: String, reason: String, pal: &Palette) -> Stateful<Div> {
    div()
        .id(id.to_string())
        .tooltip(Tooltip::text(reason))
        .px_3()
        .py_1()
        .rounded_md()
        .bg(rgb(pal.border))
        .text_color(rgb(pal.muted))
        .child(label)
}

/// M14/F4: текст причины «кулдаун» — остаток округляется вверх
/// (100 мс до конца → «1 с»), чтобы значение не мигало в 0.
fn cooldown_reason(lang: ld2_core::l10n::Lang, left_ms: i64) -> String {
    let secs = ((left_ms.max(0) + ROUND_UP_MS) / MS_PER_SECOND).max(1);
    tf(lang, Key::HotbarCooldown, &[("{s}", &secs.to_string())])
}

/// M14/F4: кнопка на кулдауне (собственный/глобальный): таймер остатка
/// прямо на кнопке (перерисовка тиком 50 мс) + причина в тултипе.
fn cd_disabled(
    id: &str,
    label: String,
    left_ms: i64,
    lang: ld2_core::l10n::Lang,
    pal: &Palette,
) -> Stateful<Div> {
    let secs = ((left_ms.max(0) + ROUND_UP_MS) / MS_PER_SECOND).max(1);
    let short = tf(lang, Key::HotbarCdShort, &[("{s}", &secs.to_string())]);
    action_disabled(
        id,
        format!("{label} · {short}"),
        cooldown_reason(lang, left_ms),
        pal,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M64: id приёма — `staff_uid:socket`; без сокета/числа — не наш.
    #[test]
    fn rune_binding_id_is_parsed() {
        assert_eq!(parse_rune_id("uid-1:3"), Some(("uid-1".to_string(), 3)));
        assert_eq!(parse_rune_id("uid-1"), None);
        assert_eq!(parse_rune_id("uid-1:x"), None);
    }
}
