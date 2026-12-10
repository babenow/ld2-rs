use ld2_core::domain;

use super::*;

mod pages;
mod widgets;

/// M14/F9: вкладки экрана настроек (состояние сессии, конфиг не трогаем).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    /// Тема, язык и путь конфига.
    General,
    /// Уведомления, фильтр, журнал в чате, «Вдали», HP противников.
    Interface,
    /// Журнал: цвета и жирность строк боя, лимит истории.
    Journal,
    /// Шрифты: глобальный масштаб, шрифт чата и лога (M14/F14).
    Fonts,
    /// Адрес сервера: read-only + «подключиться к другому» (M14/F11).
    Connection,
    /// Ремаппинг 11 действий (навигация/цикл + боевые 1–6).
    Hotkeys,
}

impl Root {
    /// Окно настроек (ФР-19) — как отдельный экран с кнопкой закрытия.
    /// M14/F14: тело настроек для диалога `settings_dialog` — без
    /// заголовка и кнопки «Закрыть» (их даёт Dialog: крестик/Esc/скрим).
    fn settings_content(&mut self, cx: &mut Context<'_, Self>, pal: &Palette) -> Div {
        let active = match self.settings_tab {
            SettingsTab::General => domain::BAG_KIND_GENERAL,
            SettingsTab::Interface => "interface",
            SettingsTab::Journal => "journal",
            SettingsTab::Fonts => "fonts",
            SettingsTab::Connection => "connection",
            SettingsTab::Hotkeys => "hotkeys",
        };
        let choices = vec![
            Choice::new(domain::BAG_KIND_GENERAL, t(self.lang, Key::SettingsGeneral))
                .icon(IconName::Settings),
            Choice::new("interface", t(self.lang, Key::SettingsInterface))
                .icon(IconName::SlidersHorizontal),
            Choice::new("journal", t(self.lang, Key::SettingsJournal)).icon(IconName::BookOpen),
            Choice::new("fonts", t(self.lang, Key::SettingsFonts)).icon(IconName::Type),
            Choice::new("connection", t(self.lang, Key::SettingsConnection)).icon(IconName::Server),
            Choice::new("hotkeys", t(self.lang, Key::SettingsHotkeys)).icon(IconName::Keyboard),
        ];
        // M14/F9: тело — только содержимое активной вкладки.
        let body = match self.settings_tab {
            SettingsTab::General => self.settings_tab_general(cx, pal),
            SettingsTab::Interface => self.settings_tab_interface(cx, pal),
            SettingsTab::Journal => self.settings_tab_journal(cx, pal),
            SettingsTab::Fonts => self.settings_tab_fonts(cx, pal),
            SettingsTab::Connection => self.settings_tab_connection(cx, pal),
            SettingsTab::Hotkeys => self.settings_tab_hotkeys(cx, pal),
        };
        // M14/F9: тело активной вкладки — в скролле; заголовок, вкладки
        // и кнопка «Закрыть» остаются вне прокрутки.
        let panel = scrollable_tab("ld2-settings-scroll", &self.settings_scroll, body);
        let settings_this = cx.entity();
        let tabs = Tabs::new("ld2-settings-tabs", choices, active)
            .placement(TabPlacement::Left)
            .panel(panel)
            .on_change(move |value, _window, acx| {
                let value = value.to_string();
                settings_this.update(acx, |root, cx| {
                    root.settings_tab = match value.as_str() {
                        "interface" => SettingsTab::Interface,
                        "journal" => SettingsTab::Journal,
                        "fonts" => SettingsTab::Fonts,
                        "connection" => SettingsTab::Connection,
                        "hotkeys" => SettingsTab::Hotkeys,
                        _ => SettingsTab::General,
                    };
                    // Прокрутка новой вкладки — с начала.
                    root.settings_scroll.scroll_to_item(0);
                    cx.notify();
                });
            });
        // M107-fix: flex-**колонка**, иначе Tabs сжимается по контенту и
        // Ely-слайдеры вкладки «Шрифты» получают нулевую ширину трека.
        div().flex_grow_1().min_h_0().flex().flex_col().child(tabs)
    }

    pub(super) fn settings_dialog(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
    ) -> Option<AnyElement> {
        if !self.settings_open {
            return None;
        }
        let title = t(self.lang, Key::SettingsTitle).to_string();
        let close = self.dismiss(cx, |root| root.close_settings());
        Some(
            Dialog::new("ld2-settings", title, close)
                .child(self.settings_content(cx, pal))
                .fullscreen()
                .into_any_element(),
        )
    }

    /// M14/F14: свотч открывает/закрывает пикер этого цвета (один разом).
    pub(super) fn toggle_color_picker(&mut self, key: &'static str) {
        self.color_picker_open = match self.color_picker_open {
            Some(open) if open == key => None,
            _ => Some(key),
        };
    }
}

/// Строка хоткея: `HotkeyInput` Ely — запись нажатия и очистка Backspace
/// (ФР-19). Приоритет над навигацией даёт сам виджет (фокус-режим),
/// ручная capture-машинка M10 упразднена; значение хранится в config.toml
/// форматом `alt+up` (round-trip через Keystroke::parse_with_os).
/// M14/F4: строка настройки хоткея — id виджета, ключ l10n и доступ к
/// спецификации в конфиге (геттер/сеттер вместо match по индексу).
pub(super) struct HotkeyRowSpec {
    pub(super) id: &'static str,
    pub(super) label: Key,
    pub(super) get: fn(&Hotkeys) -> &str,
    pub(super) set: fn(&mut Hotkeys, String),
}

/// Все ремаппингуемые действия: навигация/цикл (ФР-19) + боевые
/// панели (M14/F4, цифры 1–6 — Esc занят диалогами).
pub(super) const HOTKEY_ROWS: [HotkeyRowSpec; 17] = [
    HotkeyRowSpec {
        id: "ld2-hk-nav-up",
        label: Key::HkNavUp,
        get: |hk| hk.nav_up.as_str(),
        set: |hk, v| hk.nav_up = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-nav-down",
        label: Key::HkNavDown,
        get: |hk| hk.nav_down.as_str(),
        set: |hk, v| hk.nav_down = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-nav-left",
        label: Key::HkNavLeft,
        get: |hk| hk.nav_left.as_str(),
        set: |hk, v| hk.nav_left = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-nav-right",
        label: Key::HkNavRight,
        get: |hk| hk.nav_right.as_str(),
        set: |hk, v| hk.nav_right = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-cycle",
        label: Key::HkCycleTarget,
        get: |hk| hk.cycle_target.as_str(),
        set: |hk, v| hk.cycle_target = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-attack",
        label: Key::Attack,
        get: |hk| hk.action_attack.as_str(),
        set: |hk, v| hk.action_attack = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-power-strike",
        label: Key::PowerStrike,
        get: |hk| hk.action_power_strike.as_str(),
        set: |hk, v| hk.action_power_strike = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-cleave",
        label: Key::HkCleave,
        get: |hk| hk.action_cleave.as_str(),
        set: |hk, v| hk.action_cleave = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-flee",
        label: Key::BtnFlee,
        get: |hk| hk.action_flee.as_str(),
        set: |hk, v| hk.action_flee = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-rune",
        label: Key::HkRune,
        get: |hk| hk.action_rune.as_str(),
        set: |hk, v| hk.action_rune = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-consumable",
        label: Key::HkConsumable,
        get: |hk| hk.action_consumable.as_str(),
        set: |hk, v| hk.action_consumable = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-character",
        label: Key::HkOpenCharacter,
        get: |hk| hk.open_character.as_str(),
        set: |hk, v| hk.open_character = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-backpack",
        label: Key::HkOpenBackpack,
        get: |hk| hk.open_backpack.as_str(),
        set: |hk, v| hk.open_backpack = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-quests",
        label: Key::HkOpenQuests,
        get: |hk| hk.open_quests.as_str(),
        set: |hk, v| hk.open_quests = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-professions",
        label: Key::HkOpenProfessions,
        get: |hk| hk.open_professions.as_str(),
        set: |hk, v| hk.open_professions = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-map",
        label: Key::HkOpenMap,
        get: |hk| hk.open_map.as_str(),
        set: |hk, v| hk.open_map = v,
    },
    HotkeyRowSpec {
        id: "ld2-hk-enemy-hp",
        label: Key::SettingsEnemyHp,
        get: |hk| hk.toggle_enemy_hp.as_str(),
        set: |hk, v| hk.toggle_enemy_hp = v,
    },
];

fn hotkey_row(cx: &mut Context<'_, Root>, lang: Lang, row: &HotkeyRowSpec, spec: &str) -> Div {
    let want = gpui::Keystroke::parse_with_os(&spec.replace('+', "-"), host_os()).ok();
    let this = cx.entity();
    let set = row.set;
    div()
        .flex()
        .flex_row()
        .gap_2()
        .items_center()
        .text_size(px(crate::ui_tokens::FONT_MD))
        .child(
            div()
                .flex_grow_1()
                .text_color(rgb(0x7f848e))
                .child(t(lang, row.label)),
        )
        .child(
            HotkeyInput::new(row.id, want).on_change(move |ks, _window, acx| {
                let spec = ks
                    .as_ref()
                    .and_then(spec_from_keystroke)
                    .unwrap_or_default();
                this.update(acx, |root, cx| {
                    set(&mut root.config.hotkeys, spec);
                    root.save_config();
                    cx.notify();
                });
            }),
        )
}

/// M14/F13: hex из настроек → RGB (парсер Ely — те же формы, что
/// принимает `is_hex_color` в sanitize конфига); битый → `None`
/// (вызывающий берёт дефолт). В F14 перенесено сюда из `game.rs` —
/// нужно и для свотча в настройках.
pub(crate) fn hex_to_u32(text: &str) -> Option<u32> {
    let rgba = parse_hex(text).ok()?;
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    Some((byte(rgba.r) << 16) | (byte(rgba.g) << 8) | byte(rgba.b))
}

/// M14/F14: строка настройки цвета — подпись, **свотч-кнопка** (по
/// нажатию открывается/закрывается ColorPicker под строкой) и hex.
/// во всю ширину (он инлайн-блок: превью + плоскость + рейки + hex-поля;
/// тело настроек скроллится — F9). Значение в конфиге — hex; запись —
/// `hex(Hsla::to_rgb)`, чтение — `parse_hex` (те же формы, что
/// принимает `is_hex_color` в sanitize).
/// M14/F14: параметры строки цвета (пакет — иначе clippy
/// `too_many_arguments` при 8 аргументах).
struct ColorRow<'a> {
    label: Key,
    id: &'static str,
    value: &'a str,
    open: bool,
    set: fn(&mut Root, String),
}

fn color_picker_row(
    cx: &mut Context<'_, Root>,
    pal: &Palette,
    lang: Lang,
    spec: ColorRow<'_>,
) -> Div {
    let ColorRow {
        label,
        id,
        value,
        open,
        set,
    } = spec;
    let this = cx.entity();
    // sanitize гарантирует валидный hex; запасной — серый, без паники.
    let rgba = parse_hex(value).unwrap_or_else(|_| parse_hex("#808080").expect("запасной цвет"));
    let hsla = Hsla::from(rgba);
    let swatch = hex_to_u32(value).unwrap_or(0x80_80_80);
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_size(px(crate::ui_tokens::FONT_MD))
                .text_color(rgb(pal.muted))
                .child(t(lang, label)),
        )
        .child(
            // M14/F14: свотч-кнопка — пикер открывается по нажатию.
            div()
                .flex()
                .flex_row()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .id(format!("ld2-swatch-{id}"))
                        .cursor_pointer()
                        .w(px(44.0))
                        .h(px(24.0))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(pal.border))
                        .bg(rgb(swatch))
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener({
                                let key = id;
                                move |root, _, _, cx| {
                                    root.toggle_color_picker(key);
                                    cx.notify();
                                }
                            }),
                        ),
                )
                .child(
                    div()
                        .flex_grow_1()
                        .text_size(px(crate::ui_tokens::FONT_MD))
                        .text_color(rgb(pal.muted))
                        .child(value.to_string()),
                )
                .when(open, |row| {
                    row.child(btn(
                        cx,
                        t(lang, Key::BtnClose).to_string(),
                        pal.panel,
                        pal.text,
                        Click::TogglePicker(id),
                    ))
                }),
        )
        .when(open, |row| {
            row.child(
                ColorPicker::new(id, hsla)
                    .opaque()
                    .on_change(move |c, _window, acx| {
                        let hex = hex(c.to_rgb());
                        this.update(acx, |root, cx| {
                            set(root, hex);
                            root.save_config();
                            cx.refresh_windows();
                            cx.notify();
                        });
                    }),
            )
        })
}
