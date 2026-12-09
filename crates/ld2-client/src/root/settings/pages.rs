//! Вкладки окна настроек: категории в духе Zed (M107).

use super::widgets::{px_row, slider_cell, value_readout, PxRow};
use super::*;

impl Root {
    pub(super) fn settings_tab_general(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
    ) -> Div {
        let lang = self.lang;
        let theme = self.config.theme.clone();
        let mut body = div().flex().flex_col().gap_3();

        body = body.child(row(
            pal,
            t(lang, Key::SettingsTheme).to_string(),
            vec![
                btn(
                    cx,
                    t(lang, Key::ThemeDark).to_string(),
                    if theme == domain::THEME_DARK {
                        pal.accent
                    } else {
                        pal.panel
                    },
                    pal.text,
                    Click::Theme(domain::THEME_DARK),
                ),
                btn(
                    cx,
                    t(lang, Key::ThemeLight).to_string(),
                    if theme == "light" {
                        pal.accent
                    } else {
                        pal.panel
                    },
                    pal.text,
                    Click::Theme("light"),
                ),
            ],
        ));

        body = body.child(row(
            pal,
            t(lang, Key::Language).to_string(),
            vec![
                btn(
                    cx,
                    "RU",
                    if lang.code() == "ru" {
                        pal.accent
                    } else {
                        pal.panel
                    },
                    pal.text,
                    Click::Lang("ru"),
                ),
                btn(
                    cx,
                    "EN",
                    if lang.code() == "en" {
                        pal.accent
                    } else {
                        pal.panel
                    },
                    pal.text,
                    Click::Lang("en"),
                ),
            ],
        ));

        // Путь конфига (ФР-19: импорт/экспорт — правка файла вручную).
        if let Ok(dirs) = ld2_core::config::project_dirs() {
            body = body.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .text_color(rgb(pal.muted))
                    .child(dirs.config_dir().display().to_string()),
            );
        }

        body
    }

    /// Интерфейс: уведомления, фильтр, журнал в чате, «Вдали», HP противников.
    pub(super) fn settings_tab_interface(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
    ) -> Div {
        let lang = self.lang;
        let notify = self.config.notify;
        let mut body = div().flex().flex_col().gap_3();

        // Уведомления (D7).
        // M14/F14: флаг — слайдер-переключатель (Ely Switch).
        body = body.child(row(
            pal,
            t(lang, Key::SettingsNotify).to_string(),
            vec![div().child({
                let this = cx.entity();
                Switch::new("ld2-notify", notify).on_change(move |on, _window, acx| {
                    this.update(acx, |root, cx| {
                        root.on_click(Click::SetNotify(on), cx);
                        cx.notify();
                    });
                })
            })],
        ));

        // Мат-фильтр исходящих (заказчик 2026-11-20).
        body = body.child(row(
            pal,
            t(lang, Key::MuteFilterLabel).to_string(),
            vec![div().child({
                let this = cx.entity();
                Switch::new("ld2-mute-filter", self.config.chat_mute_filter).on_change(
                    move |on, _window, acx| {
                        this.update(acx, |root, cx| {
                            root.on_click(Click::SetMuteFilter(on), cx);
                            cx.notify();
                        });
                    },
                )
            })],
        ));

        body = body.child(row(
            pal,
            t(lang, Key::SettingsJournalInChat).to_string(),
            vec![div().child({
                let this = cx.entity();
                Switch::new("ld2-journal-in-chat", self.config.journal_in_chat).on_change(
                    move |on, _window, acx| {
                        this.update(acx, |root, cx| {
                            root.on_click(Click::SetJournalInChat(on), cx);
                            cx.notify();
                        });
                    },
                )
            })],
        ));

        body = body.child(row(
            pal,
            t(lang, Key::SettingsAfarCollapsed).to_string(),
            vec![div().child({
                let this = cx.entity();
                Switch::new("ld2-afar-collapsed", self.config.afar_groups_collapsed).on_change(
                    move |on, _window, acx| {
                        this.update(acx, |root, cx| {
                            root.on_click(Click::SetAfarCollapsed(on), cx);
                            cx.notify();
                        });
                    },
                )
            })],
        ));

        // M49: «Вдали» — только живые объекты.
        body = body.child(row(
            pal,
            t(lang, Key::SettingsAfarLiving).to_string(),
            vec![div().child({
                let this = cx.entity();
                Switch::new("ld2-afar-living", self.config.afar_only_living).on_change(
                    move |on, _window, acx| {
                        this.update(acx, |root, cx| {
                            root.on_click(Click::SetAfarLiving(on), cx);
                            cx.notify();
                        });
                    },
                )
            })],
        ));

        // M49: «Вдали» — показывать NPC.
        body = body.child(row(
            pal,
            t(lang, Key::SettingsAfarNpcs).to_string(),
            vec![div().child({
                let this = cx.entity();
                Switch::new("ld2-afar-npcs", self.config.afar_show_npcs).on_change(
                    move |on, _window, acx| {
                        this.update(acx, |root, cx| {
                            root.on_click(Click::SetAfarNpcs(on), cx);
                            cx.notify();
                        });
                    },
                )
            })],
        ));

        // M106-fix: показ HP — отдельный переключатель, вид — рядом.
        let hp = (
            self.config.enemy_hp_display.clone(),
            self.config.enemy_hp_visible,
            self.config.target_hp_visible,
            self.config.damage_float_place.clone(),
        );
        body = body.child(widgets::enemy_hp_row(cx, pal, lang, hp.0, hp.1, hp.2, hp.3));

        body
    }

    /// Журнал: цвета строк боя, жирность и лимит истории чата.
    pub(super) fn settings_tab_journal(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
    ) -> Div {
        let lang = self.lang;
        let limit = self.config.chat_limit;
        let mut body = div().flex().flex_col().gap_3();

        body = body.child(color_picker_row(
            cx,
            pal,
            lang,
            ColorRow {
                label: Key::SettingsLogDamageColor,
                id: "ld2-log-damage-color",
                value: &self.config.log_damage_color,
                open: self.color_picker_open == Some("ld2-log-damage-color"),
                set: |root, v| root.config.log_damage_color = v,
            },
        ));
        body = body.child(color_picker_row(
            cx,
            pal,
            lang,
            ColorRow {
                label: Key::SettingsLogAttackColor,
                id: "ld2-log-attack-color",
                value: &self.config.log_attack_color,
                open: self.color_picker_open == Some("ld2-log-attack-color"),
                set: |root, v| root.config.log_attack_color = v,
            },
        ));
        body = body.child(row(
            pal,
            t(lang, Key::SettingsDamageBold).to_string(),
            vec![div().child({
                let this = cx.entity();
                Switch::new("ld2-log-damage-bold", self.config.log_damage_bold).on_change(
                    move |on, _window, acx| {
                        this.update(acx, |root, cx| {
                            root.on_click(Click::LogDamageBold(on), cx);
                            cx.notify();
                        });
                    },
                )
            })],
        ));

        body = body.child(row(
            pal,
            t(lang, Key::SettingsChatLimit).to_string(),
            vec![
                btn(cx, "−500", pal.panel, pal.text, Click::ChatLimit(-500)),
                div().px_2().child(format!("{limit}")),
                btn(cx, "+500", pal.panel, pal.text, Click::ChatLimit(500)),
            ],
        ));

        body
    }

    /// Вкладка «Шрифты»: глобальный масштаб, шрифт чата и строк лога.
    pub(super) fn settings_tab_fonts(&mut self, cx: &mut Context<'_, Self>, pal: &Palette) -> Div {
        let lang = self.lang;
        let mut body = div().flex().flex_col().gap_3();
        body = body.child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(130.0))
                        .text_color(rgb(pal.muted))
                        .child(t(lang, Key::SettingsFont)),
                )
                .child(slider_cell({
                    let this = cx.entity();
                    let value = self.config.font_scale as f64;
                    Slider::new("ld2-font-scale", value)
                        .range(1.0, 1.4)
                        .step(0.05)
                        .on_change(move |v, _window, acx| {
                            this.update(acx, |root, cx| {
                                root.config.font_scale = v as f32;
                                cx.global_mut::<Theme>().font_scale = v as f32;
                                cx.refresh_windows();
                                cx.notify();
                                root.save_config();
                            });
                        })
                }))
                .child(value_readout(pal, format!("{:.2}", self.config.font_scale))),
        );

        // M14/F8: шрифт сообщений чата и строк лога — отдельные px.
        body = body.child(px_row(
            cx,
            pal,
            lang,
            PxRow {
                label: Key::SettingsChatFont,
                id: "ld2-chat-font-px",
                value: self.config.chat_font_px,
                min: 10.0,
                max: 20.0,
                step: 1.0,
                set: |root, v| root.config.chat_font_px = v,
            },
        ));
        body = body.child(px_row(
            cx,
            pal,
            lang,
            PxRow {
                label: Key::SettingsLogFont,
                id: "ld2-log-font-px",
                value: self.config.log_font_px,
                min: 10.0,
                max: 20.0,
                step: 1.0,
                set: |root, v| root.config.log_font_px = v,
            },
        ));
        // M39: высота фрейма журнала мира (60…240 px).
        body = body.child(px_row(
            cx,
            pal,
            lang,
            PxRow {
                label: Key::SettingsLogHeight,
                id: "ld2-log-height-px",
                value: self.config.log_height_px,
                min: 60.0,
                max: 240.0,
                step: 4.0,
                set: |root, v| root.config.log_height_px = v,
            },
        ));
        body
    }

    /// Вкладка «Соединение»: адрес сервера (read-only) и режим discovery,
    /// поля ввода раскрываются действием «Подключиться к другому».
    pub(super) fn settings_tab_connection(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
    ) -> Div {
        let lang = self.lang;
        let host_ok = host_allowed(&self.config.host, RELEASE);
        let mut body = div().flex().flex_col().gap_3();
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_color(rgb(pal.muted))
                        .child(t(lang, Key::SettingsHost)),
                )
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_LG))
                        .child(self.config.host.clone()),
                )
                .children((!host_ok).then(|| {
                    div()
                        .text_color(rgb(pal.danger))
                        .child(t(lang, Key::SettingsWsDenied))
                })),
        );
        // M19 (§15): режим discovery — домен (пусто = прямой URL).
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_color(rgb(pal.muted))
                        .child(t(lang, Key::SettingsDomain)),
                )
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_LG))
                        .child(self.config.domain.clone().unwrap_or_else(|| "—".into())),
                ),
        );
        if self.host_editing {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_SM))
                            .text_color(rgb(pal.muted))
                            .child(t(lang, Key::SettingsHost)),
                    )
                    .child(
                        div()
                            .w(px(320.0))
                            .child(Input::new(self.ti(&self.host_input))),
                    )
                    .child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_SM))
                            .text_color(rgb(pal.muted))
                            .child(t(lang, Key::SettingsDomain)),
                    )
                    .child(
                        div()
                            .w(px(320.0))
                            .child(Input::new(self.ti(&self.domain_input))),
                    )
                    .child(btn(
                        cx,
                        t(lang, Key::SettingsApply).to_string(),
                        pal.accent,
                        pal.accent_text,
                        Click::ApplyHost,
                    )),
            );
        } else {
            body = body.child(btn(
                cx,
                t(lang, Key::SettingsChangeHost).to_string(),
                pal.panel,
                pal.text,
                Click::EditHost,
            ));
        }
        body
    }

    /// Вкладка «Горячие клавиши»: только отображение (16 действий).
    pub(super) fn settings_tab_hotkeys(
        &mut self,
        cx: &mut Context<'_, Self>,
        _pal: &Palette,
    ) -> Div {
        let lang = self.lang;
        let mut body = div().flex().flex_col().gap_3();
        // Горячие клавиши: только отображение (редактирование/применение
        // навигации — M10.4 вместе с game-навигацией).
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(t(lang, Key::SettingsHotkeys)),
                )
                // M14/F4: все ремаппингуемые действия — из одного
                // вектора (навигация/цикл + боевые 1–6), без match
                // по индексу.
                .children(HOTKEY_ROWS.iter().map(|row| {
                    let value = (row.get)(&self.config.hotkeys).to_string();
                    hotkey_row(cx, lang, row, &value)
                })),
        );

        body
    }
}
