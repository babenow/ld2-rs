//! Строки настроек: подпись — ползунок — значение (M14/F8, M39).

use ely::forms::{Choice, Select, Switch};

use super::*;

/// M14/F8 (фикс смоука): слайдер Ely сам ширины не имеет — `Track`
/// рендерится `flex_none` с одним padding, а все его дети абсолютно
/// позиционированы (внешняя ширина ≈ thumb, ≈0 полезной площади: не
/// виден и не кликается). Обёртка — flex-**колонка**: поперечная ось
/// растягивает слайдер на всю ширину ячейки, а `size_full()` у Ely
/// получает реально определённую область.
pub(super) fn slider_cell(slider: Slider) -> Div {
    div().flex().flex_col().flex_grow_1().child(slider)
}

/// Показ текущего значения настройки справа от ползунка.
pub(super) fn value_readout(pal: &Palette, text: String) -> Div {
    div()
        .w(px(56.0))
        .text_size(px(crate::ui_tokens::FONT_MD))
        .text_color(rgb(pal.text))
        .child(text)
}

/// Параметры строки «подпись — ползунок — значение, px» (пакет —
/// иначе clippy `too_many_arguments`).
pub(super) struct PxRow {
    pub label: Key,
    pub id: &'static str,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub set: fn(&mut Root, f32),
}

/// Строка «подпись — ползунок — значение, px» с диапазоном и шагом.
pub(super) fn px_row(cx: &mut Context<'_, Root>, pal: &Palette, lang: Lang, spec: PxRow) -> Div {
    let PxRow {
        label,
        id,
        value,
        min,
        max,
        step,
        set,
    } = spec;
    let this = cx.entity();
    div()
        .flex()
        .flex_row()
        .gap_2()
        .items_center()
        .child(
            div()
                .w(px(130.0))
                .text_color(rgb(pal.muted))
                .child(t(lang, label)),
        )
        .child(slider_cell(
            Slider::new(id, f64::from(value))
                .range(f64::from(min), f64::from(max))
                .step(f64::from(step))
                .on_change(move |v, _window, acx| {
                    this.update(acx, |root, cx| {
                        set(root, v as f32);
                        cx.refresh_windows();
                        cx.notify();
                        root.save_config();
                    });
                }),
        ))
        .child(value_readout(pal, format!("{} px", value.round() as i32)))
}

/// M106: строка «Отображение HP противников» — Select из пяти видов.
/// Выбор вида заодно включает показ (после скрытия горячей клавишей).
pub(super) fn enemy_hp_row(
    cx: &mut Context<'_, Root>,
    pal: &Palette,
    lang: Lang,
    mode: String,
    visible: bool,
    target_visible: bool,
    place: String,
) -> Div {
    let choices = vec![
        Choice::new(
            ld2_core::config::ENEMY_HP_NUMBERS,
            t(lang, Key::EnemyHpNumbers),
        ),
        Choice::new(ld2_core::config::ENEMY_HP_BAR, t(lang, Key::EnemyHpBar)),
        Choice::new(
            ld2_core::config::ENEMY_HP_PERCENTS,
            t(lang, Key::EnemyHpPercents),
        ),
        Choice::new(
            ld2_core::config::ENEMY_HP_NUMBERS_PERCENTS,
            t(lang, Key::EnemyHpNumbersPercents),
        ),
        Choice::new(
            ld2_core::config::ENEMY_HP_NUMBERS_BAR,
            t(lang, Key::EnemyHpNumbersBar),
        ),
    ];
    let this = cx.entity();
    let toggle = Switch::new("ld2-enemy-hp-visible", visible).on_change(move |on, _window, acx| {
        this.update(acx, |root, cx| {
            root.config.enemy_hp_visible = on;
            root.save_config();
            cx.notify();
        });
    });
    let this = cx.entity();
    let select = Select::new("ld2-enemy-hp-mode", choices)
        .selected(mode)
        .on_change(move |value, _window, acx| {
            let value = value.to_string();
            this.update(acx, |root, cx| {
                root.config.enemy_hp_display = value;
                root.save_config();
                cx.notify();
            });
        });
    let target_this = cx.entity();
    let target_toggle =
        Switch::new("ld2-target-hp-visible", target_visible).on_change(move |on, _w, acx| {
            target_this.update(acx, |root, cx| {
                root.config.target_hp_visible = on;
                root.save_config();
                cx.notify();
            });
        });
    // M108-fix: где всплывает урон — у цели или в списке существ.
    let places = vec![
        Choice::new(
            ld2_core::config::DAMAGE_FLOAT_TARGET,
            t(lang, Key::DamageFloatTarget),
        ),
        Choice::new(
            ld2_core::config::DAMAGE_FLOAT_LIST,
            t(lang, Key::DamageFloatList),
        ),
    ];
    let this = cx.entity();
    let place_select = Select::new("ld2-damage-float-place", places)
        .selected(place)
        .on_change(move |value, _window, acx| {
            let value = value.to_string();
            this.update(acx, |root, cx| {
                root.config.damage_float_place = value;
                root.save_config();
                cx.notify();
            });
        });
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(row(
            pal,
            t(lang, Key::SettingsEnemyHp).to_string(),
            vec![div().child(toggle), div().child(select)],
        ))
        .child(row(
            pal,
            t(lang, Key::SettingsTargetHp).to_string(),
            vec![div().child(target_toggle)],
        ))
        .child(row(
            pal,
            t(lang, Key::SettingsDamageFloat).to_string(),
            vec![div().child(place_select)],
        ))
}
