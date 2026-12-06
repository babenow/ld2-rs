//! M18/F36: **окно квестов** — всплывающее окно (паритет рюкзака) с
//! двумя вкладками: «Текущие» (взятые: active/turn_in) и «Выполненные»
//! (done). Слева — **только названия** квестов (указание заказчика),
//! справа — полная информация выбранного квеста: статус, цели с
//! прогрессом, награда, действия «Сдать»/«Бросить»/«Отслеживать»,
//! внизу — статус-бар: текущие
//! `N / M` (лимит из `SessionConfig.quests.max_active`, §5 — конфиг
//! сервера, не хардкод), выполненные — просто `N`.
//!
//! Вкладка «Квесты» окна персонажа убрана (правило дубликатов):
//! принятие доступных квестов — в диалогах NPC (F35).

use ely::forms::Choice;
use ely::navigation::Tabs;
use gpui::{div, prelude::*, px, rgb, AnyElement, Context, Div, Window};
use ld2_core::l10n::{t, tf, Key, Lang};
use ld2_core::store::{Act, Screen};
use ld2_protocol::types::{QuestPhase, QuestState};

use crate::palette::Palette;

use super::{act_btn, scrollable_tab, PopupKind, Root};

/// Вкладки окна квестов (открытие всегда на «Текущих» — паритет окон).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum QuestsTab {
    #[default]
    Current,
    Completed,
    /// M91: поручения в работе (общие заказы, в которых участвует игрок).
    Orders,
}

impl QuestsTab {
    pub(crate) fn all() -> [(QuestsTab, Key); 3] {
        [
            (QuestsTab::Current, Key::QuestsTabCurrent),
            (QuestsTab::Completed, Key::QuestsTabDone),
            (QuestsTab::Orders, Key::QuestsTabOrders),
        ]
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            QuestsTab::Current => "current",
            QuestsTab::Completed => "completed",
            QuestsTab::Orders => "orders",
        }
    }

    pub(crate) fn parse(s: &str) -> Self {
        match s {
            "completed" => QuestsTab::Completed,
            "orders" => QuestsTab::Orders,
            _ => QuestsTab::Current,
        }
    }
}

/// M18/F36: в какую вкладку попадает квест: взятые (active/turn_in) —
/// «Текущие», завершённые — «Выполненные»; доступные (не взятые) в
/// окне не показываются — их принимают в диалогах NPC (F35).
pub(crate) fn quest_tab_of(phase: QuestPhase) -> Option<QuestsTab> {
    match phase {
        QuestPhase::Active | QuestPhase::TurnIn => Some(QuestsTab::Current),
        QuestPhase::Done => Some(QuestsTab::Completed),
        QuestPhase::Available | QuestPhase::Unknown => None,
    }
}

/// Бейдж состояния (ключ + цвет) — палитра бывшей вкладки «Квесты».
fn state_badge(phase: QuestPhase) -> (Key, u32) {
    match phase {
        QuestPhase::Available => (Key::StateAvailable, 0x98_c3_79),
        QuestPhase::Active => (Key::StateActive, 0xab_b2_bf),
        QuestPhase::TurnIn => (Key::StateTurnIn, 0xd1_9a_66),
        QuestPhase::Done => (Key::StateDone, 0x61_af_ef),
        // R12: незнакомая фаза — нейтральный цвет, подпись «неизвестно».
        QuestPhase::Unknown => (Key::StateUnknown, 0xab_b2_bf),
    }
}

/// Сводка целей квеста: «Волков убито 4/5» или текст цели
/// (переехала из вкладки «Квесты» персонажа, M18/F36; используют
/// это окно и трекер/диалог NPC).
pub(crate) fn goals_summary(q: &QuestState) -> String {
    q.goals
        .iter()
        .map(|g| match (g.cur, g.need) {
            (Some(cur), Some(need)) => format!("{} {cur}/{need}", g.text),
            _ => g.text.clone(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Текст статус-бара (чистая функция — юнит-тест): текущие — `N / M`
/// (лимит §5), выполненные — просто `N`.
pub(crate) fn quest_status_text(
    lang: Lang,
    tab: QuestsTab,
    cur: usize,
    done: usize,
    max: u32,
) -> String {
    match tab {
        QuestsTab::Current => tf(
            lang,
            Key::QuestsStatusCurrent,
            &[("cur", &cur.to_string()), ("max", &max.to_string())],
        ),
        QuestsTab::Completed => tf(lang, Key::QuestsStatusDone, &[("done", &done.to_string())]),
        // M91: счётчик активных поручений передаётся в `cur`.
        QuestsTab::Orders => tf(lang, Key::QuestsStatusOrders, &[("n", &cur.to_string())]),
    }
}

/// Детали квеста в правой колонке: цели с прогрессом, награда
/// (`reward_label` из контента либо XP), действия по фазе.
fn quest_details(
    cx: &mut Context<'_, Root>,
    pal: &Palette,
    lang: Lang,
    quest: &QuestState,
    tracked: bool,
) -> Div {
    let (badge_key, badge_color) = state_badge(quest.state);
    let mut col = div()
        .flex()
        .flex_col()
        .gap_2()
        .pr(px(crate::ui_tokens::SPACE_8));
    col = col.child(
        div()
            .flex()
            .flex_row()
            .gap_2()
            .items_center()
            .child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .text_color(rgb(badge_color))
                    .child(t(lang, badge_key)),
            )
            .child(
                div()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(quest.title.clone().unwrap_or_else(|| quest.id.clone())),
            ),
    );
    for goal in &quest.goals {
        let line = match (goal.cur, goal.need) {
            (Some(cur), Some(need)) => format!("• {} ({cur}/{need})", goal.text),
            _ => format!("• {}", goal.text),
        };
        col = col.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_MD))
                .text_color(rgb(pal.text))
                .child(line),
        );
    }
    // Награда: человекочитаемая строка контента (M18/F36), фолбэк — XP.
    if let Some(label) = &quest.reward_label {
        col = col.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_SM))
                .text_color(rgb(pal.muted))
                .child(label.clone()),
        );
    } else if let Some(xp) = quest.reward_preview.as_ref().and_then(|r| r.xp) {
        col = col.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_SM))
                .text_color(rgb(pal.muted))
                .child(format!("{}: {xp} XP", t(lang, Key::RewardLabel))),
        );
    }

    // Действия (логика перенесена из вкладки «Квесты» персонажа, F36).
    if matches!(quest.state, QuestPhase::Active | QuestPhase::TurnIn) {
        let mut actions = div()
            .flex()
            .flex_row()
            .gap_1()
            .mt(px(crate::ui_tokens::SPACE_4));
        if quest.state == QuestPhase::TurnIn {
            let qid = quest.id.clone();
            actions = actions.child(act_btn(
                cx,
                t(lang, Key::BtnTurnIn),
                pal.accent,
                pal.accent_text,
                move |this, cx| {
                    let cmd = ld2_protocol::cmd::QuestTurnIn {
                        quest_id: qid.clone(),
                    };
                    this.send_cmd(&cmd, Act::Quest);
                    let _ = cx;
                },
            ));
        }
        let qid = quest.id.clone();
        actions = actions.child(act_btn(
            cx,
            t(lang, Key::BtnAbandon),
            pal.panel,
            pal.danger,
            move |this, cx| {
                let cmd = ld2_protocol::cmd::QuestAbandon {
                    quest_id: qid.clone(),
                };
                this.send_cmd(&cmd, Act::Quest);
                let _ = cx;
            },
        ));
        let qid = quest.id.clone();
        actions = actions.child(act_btn(
            cx,
            if tracked {
                t(lang, Key::TrackedBtn)
            } else {
                t(lang, Key::TrackBtn)
            },
            if tracked { pal.accent } else { pal.panel },
            pal.text,
            move |this, cx| {
                this.store.toggle_quest_tracker(&qid);
                let _ = cx;
            },
        ));
        col = col.child(actions);
    }
    col
}

impl Root {
    /// M18/F36: окно квестов — вкладки, две колонки, статус-бар.
    pub(crate) fn quests_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
    ) -> Option<AnyElement> {
        if !self.quests_popup.open || self.store.screen != Screen::Game {
            return None;
        }
        let lang = self.lang;
        let tab = self.quests_tab;

        // Вкладки: текущие/выполненные (иконок нет — Choice без иконки).
        let choices: Vec<Choice> = QuestsTab::all()
            .iter()
            .map(|(candidate, key)| Choice::new(candidate.as_str(), t(lang, *key)))
            .collect();
        let this = cx.entity();
        let tabs = Tabs::new("ld2-quests-tabs", choices, tab.as_str()).on_change(
            move |value, _window, acx| {
                let value = value.to_string();
                this.update(acx, |root, cx| {
                    root.quests_tab = QuestsTab::parse(&value);
                    cx.notify();
                });
            },
        );

        let Some(snap) = self.store.snapshot.clone() else {
            return Some(
                self.popup_window(
                    window,
                    cx,
                    pal,
                    PopupKind::Quests,
                    t(lang, Key::QuestsTab),
                    None,
                    div()
                        .text_color(rgb(pal.muted))
                        .child(t(lang, Key::Loading)),
                    None,
                ),
            );
        };

        if tab == QuestsTab::Orders {
            return Some(self.quests_orders_dialog(window, cx, pal, lang, tabs));
        }

        // Разбиение по вкладкам + счётчики статус-бара.
        let mut cur = 0usize;
        let mut done = 0usize;
        let mut items: Vec<&QuestState> = Vec::new();
        for quest in &snap.char.quests {
            // M43e: общие поручения не попадают в «Выполненные».
            if quest.shared && quest.state == QuestPhase::Done {
                continue;
            }
            match quest_tab_of(quest.state) {
                Some(QuestsTab::Current) => {
                    cur += 1;
                    if tab == QuestsTab::Current {
                        items.push(quest);
                    }
                }
                Some(QuestsTab::Completed) => {
                    done += 1;
                    if tab == QuestsTab::Completed {
                        items.push(quest);
                    }
                }
                // Доступные (не взятые) — принимаются в диалогах NPC.
                // «Поручения» — отдельная вкладка, сюда квесты не идут.
                None | Some(QuestsTab::Orders) => {}
            }
        }
        // Лимит — из конфига сервера (§5; старый сервер → serde-default).
        let max = self
            .store
            .session
            .as_ref()
            .map(|s| s.quests.max_active)
            .unwrap_or(10);

        // Левая колонка: список с выделением по клику.
        let mut list = div().flex().flex_col().gap_1().w(px(300.0));
        if items.is_empty() {
            list = list.child(
                div()
                    .px_2()
                    .py_1()
                    .text_color(rgb(pal.muted))
                    .child(t(lang, Key::NoQuests)),
            );
        }
        for quest in &items {
            let qid = quest.id.clone();
            let selected = self.selected_quest.as_deref() == Some(quest.id.as_str());
            // M20/фикс: в левой колонке — только название квеста
            // (статус/цели/награда — в правой колонке, «полная
            // информация» по указанию заказчика).
            let card = div()
                .id(format!("ld2-quest-{qid}"))
                .flex()
                .flex_col()
                .gap_1()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(rgb(if selected { pal.selection } else { pal.panel }))
                .border_1()
                .border_color(rgb(pal.border))
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(pal.selection)))
                .on_mouse_move(cx.listener(|_, _, _, cx| cx.notify()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected_quest = Some(qid.clone());
                    cx.notify();
                }))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(quest.title.clone().unwrap_or_else(|| quest.id.clone())),
                );
            list = list.child(card);
        }

        // Правая колонка: выбранный квест либо первая строка вкладки.
        let effective = self
            .selected_quest
            .as_deref()
            .and_then(|id| items.iter().find(|q| q.id == id))
            .copied()
            .or_else(|| items.first().copied());
        let tracked = &self.store.quest_tracker;
        let right = match effective {
            Some(quest) => quest_details(cx, pal, lang, quest, tracked.contains(&quest.id)),
            None => div()
                .px_2()
                .py_1()
                .text_color(rgb(pal.muted))
                .child(t(lang, Key::QuestsPick)),
        };

        let body = div()
            .flex()
            .flex_row()
            .gap_3()
            .child(list)
            .child(div().w(px(1.0)).self_stretch().bg(rgb(pal.border)))
            .child(div().flex().flex_col().flex_grow_1().min_w_0().child(right));

        // Тело в скролле (длинные списки целей/квестов) под вкладками.
        let content = div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_grow_1()
            .min_h_0()
            .child(tabs)
            .child(div().h(px(1.0)).bg(rgb(pal.border)))
            .child(scrollable_tab(
                "ld2-quests-scroll",
                &self.quests_scroll,
                body,
            ));

        // Статус-бар: текущие — N / M (лимит §5), выполненные — N.
        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .bg(rgb(pal.selection))
            .border_t_1()
            .border_color(rgb(pal.border))
            .child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_SM))
                    .text_color(rgb(pal.text))
                    .child(quest_status_text(lang, tab, cur, done, max)),
            );

        Some(self.popup_window(
            window,
            cx,
            pal,
            PopupKind::Quests,
            t(lang, Key::QuestsTab),
            None,
            content,
            Some(footer),
        ))
    }

    /// M91: вкладка «Поручения» — общие заказы в работе (полоса прогресса и
    /// остаток времени); данные приходят снапшотом (`extra.orders`).
    fn quests_orders_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        lang: Lang,
        tabs: Tabs,
    ) -> AnyElement {
        let now = self.now_ms();
        let orders: Vec<(String, i64, i64)> = self
            .store
            .orders
            .iter()
            .filter(|order| order.until_ms > now)
            .map(|order| (order.title.clone(), order.started_ms, order.until_ms))
            .collect();
        // M100: квестовые предметы «отнести» из рюкзака — без таймера.
        let carry: Vec<(String, Option<String>, i64)> = self
            .store
            .snapshot
            .as_ref()
            .map(|snap| carried_quest_items(&snap.char.inventory))
            .unwrap_or_default();
        let count = orders.len() + carry.len();
        let mut list = div().flex().flex_col().gap_2().w_full();
        if orders.is_empty() && carry.is_empty() {
            list = list.child(
                div()
                    .px_2()
                    .py_1()
                    .text_color(rgb(pal.muted))
                    .child(t(lang, Key::QuestsOrdersEmpty)),
            );
        }
        for (title, started_ms, until_ms) in &orders {
            let total = (until_ms - started_ms).max(1);
            let frac = ((now - started_ms) as f32 / total as f32).clamp(0.0, 1.0);
            let left = ((until_ms - now) / ld2_core::domain::MS_PER_SECOND).max(0);
            let time = ld2_core::l10n::format_duration(lang, left);
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(pal.panel))
                    .border_1()
                    .border_color(rgb(pal.border))
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::BOLD)
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_XS))
                            .text_color(rgb(pal.muted))
                            .child(tf(lang, Key::QuestsOrdersUntil, &[("t", &time)])),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(6.0))
                            .rounded_md()
                            .bg(rgb(pal.border))
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(frac))
                                    .rounded_md()
                                    .bg(rgb(pal.accent)),
                            ),
                    ),
            );
        }
        for (name, description, qty) in &carry {
            let mut card = div()
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .rounded_md()
                .bg(rgb(pal.panel))
                .border_1()
                .border_color(rgb(pal.border))
                .child(div().font_weight(gpui::FontWeight::BOLD).child(tf(
                    lang,
                    Key::QuestsOrdersCarry,
                    &[("name", name)],
                )));
            if *qty > 1 {
                card = card.child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(pal.muted))
                        .child(format!("×{qty}")),
                );
            }
            if let Some(description) = description.as_deref().filter(|d| !d.is_empty()) {
                card = card.child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(pal.muted))
                        .child(description.to_string()),
                );
            }
            list = list.child(card);
        }
        let body = div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_grow_1()
            .min_h_0()
            .child(tabs)
            .child(div().h(px(1.0)).bg(rgb(pal.border)))
            .child(scrollable_tab(
                "ld2-quests-scroll",
                &self.quests_scroll,
                list,
            ));
        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .bg(rgb(pal.selection))
            .border_t_1()
            .border_color(rgb(pal.border))
            .child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_SM))
                    .text_color(rgb(pal.text))
                    .child(quest_status_text(lang, QuestsTab::Orders, count, 0, 0)),
            );
        self.popup_window(
            window,
            cx,
            pal,
            PopupKind::Quests,
            t(lang, Key::QuestsTab),
            None,
            body,
            Some(footer),
        )
    }
}

/// M100: квестовые предметы в рюкзаке — строки вкладки «Поручения».
fn carried_quest_items(
    inventory: &[ld2_protocol::types::ItemSnapshot],
) -> Vec<(String, Option<String>, i64)> {
    inventory
        .iter()
        .filter(|it| it.item_type == ld2_core::domain::ITEM_QUEST)
        .map(|it| {
            (
                it.name.clone(),
                it.description.clone(),
                it.qty.unwrap_or(1).max(1),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M100: во вкладке «Поручения» — только квестовые предметы.
    #[test]
    fn carried_quest_items_filter_quest_type() {
        let json = |id: &str, ty: &str| {
            serde_json::json!({
                "uid": id,
                "type": ty,
                "name": id,
                "description": "описание",
                "rarity": "common",
                "upgrade": 0,
            })
        };
        let items: Vec<ld2_protocol::types::ItemSnapshot> =
            [json("broken_lock", "quest"), json("ore_copper", "material")]
                .into_iter()
                .map(|v| serde_json::from_value(v).expect("item"))
                .collect();
        let carry = carried_quest_items(&items);
        assert_eq!(carry.len(), 1, "{carry:?}");
        assert_eq!(carry[0].0, "broken_lock");
        assert_eq!(carry[0].1.as_deref(), Some("описание"));
        assert_eq!(carry[0].2, 1);
    }

    /// M18/F36: классификация по вкладкам — взятые/сданные/доступные.
    #[test]
    fn quest_tabs_split_by_phase() {
        assert_eq!(quest_tab_of(QuestPhase::Active), Some(QuestsTab::Current));
        assert_eq!(quest_tab_of(QuestPhase::TurnIn), Some(QuestsTab::Current));
        assert_eq!(quest_tab_of(QuestPhase::Done), Some(QuestsTab::Completed));
        assert_eq!(
            quest_tab_of(QuestPhase::Available),
            None,
            "недоступные не показываются — приём в диалогах NPC (F35)"
        );
        assert_eq!(QuestsTab::parse("completed"), QuestsTab::Completed);
        assert_eq!(QuestsTab::parse("current"), QuestsTab::Current);
        assert_eq!(QuestsTab::parse(""), QuestsTab::Current);
    }

    /// M18/F36: статус-бар — текущие N / M (лимит §5), выполненные N.
    #[test]
    fn status_bar_counts_per_tab() {
        let cur = quest_status_text(Lang::Ru, QuestsTab::Current, 2, 5, 10);
        assert!(cur.contains('2') && cur.contains("10"), "ru: {cur}");
        let done = quest_status_text(Lang::Ru, QuestsTab::Completed, 2, 5, 10);
        assert!(done.contains('5'), "счётчик выполненных: {done}");
        assert!(!done.contains("10"), "выполненным лимит не нужен: {done}");
        let en = quest_status_text(Lang::En, QuestsTab::Current, 3, 0, 10);
        assert!(en.contains('3') && en.contains("10"), "en: {en}");
        // M91: у вкладки поручений — счётчик активных.
        let orders = quest_status_text(Lang::Ru, QuestsTab::Orders, 2, 0, 0);
        assert!(orders.contains('2'), "поручения: {orders}");
    }
}
