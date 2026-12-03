//! M71: индикаторы загрузки — спиннер, скелетон и кнопки с ожиданием.
//!
//! Анимация идёт от `now_ms()`: клиент тикает чаще, пока есть команды
//! в полёте (см. `tick`), поэтому кадры сменяются без своих таймеров.

use super::*;

/// Кадры спиннера (grapheme-спиннер, есть в системных шрифтах macOS).
const SPINNER_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Текущий кадр спиннера: 10 кадров в секунду.
pub(crate) fn spinner_phase() -> usize {
    (local_epoch_ms() / 100).rem_euclid(SPINNER_FRAMES.len() as i64) as usize
}

/// Спиннер-глиф (акцентный цвет).
pub(crate) fn spinner(pal: &Palette) -> Div {
    div()
        .text_color(rgb(pal.accent))
        .child(SPINNER_FRAMES[spinner_phase()])
}

/// Скелетон всего игрового экрана до первого снапшота мира.
pub(crate) fn world_skeleton(lang: Lang, pal: &Palette) -> Div {
    let col = |w: f32| {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .w(gpui::relative(w))
            .child(skeleton(pal, gpui::relative(1.0), 18.0))
            .child(skeleton(pal, gpui::relative(0.8), 18.0))
            .child(skeleton(pal, gpui::relative(0.9), 18.0))
            .child(skeleton(pal, gpui::relative(0.6), 18.0))
    };
    div()
        .flex()
        .flex_row()
        .gap_3()
        .p(px(crate::ui_tokens::SPACE_12))
        .size_full()
        .child(col(0.2))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .flex_grow_1()
                .min_w_0()
                .child(loading_line(lang, pal))
                .child(skeleton(pal, gpui::relative(1.0), 24.0))
                .child(skeleton_rows(pal, 4)),
        )
        .child(col(0.2))
}

/// Индикатор «команда в полёте» для статус-бара.
pub(crate) fn pending_indicator(pal: &Palette) -> Div {
    spinner(pal)
}

/// Строка «спиннер + текст загрузки».
pub(crate) fn loading_line(lang: Lang, pal: &Palette) -> Div {
    div()
        .flex()
        .flex_row()
        .gap_2()
        .items_center()
        .child(spinner(pal))
        .child(t(lang, Key::Loading))
}

/// Скелетон-плашка: мягкая пульсация прозрачности (без своих таймеров).
pub(crate) fn skeleton(pal: &Palette, w: gpui::DefiniteLength, h: f32) -> Div {
    let alpha = if spinner_phase().is_multiple_of(2) {
        0.35
    } else {
        0.6
    };
    div()
        .w(w)
        .h(px(h))
        .rounded_md()
        .bg(rgb(pal.border))
        .opacity(alpha)
}

/// Набор скелетон-строк (список, который ещё грузится).
pub(crate) fn skeleton_rows(pal: &Palette, rows: usize) -> Div {
    let mut out = div().flex().flex_col().gap_2().py_1();
    for i in 0..rows {
        let mut row = div()
            .flex()
            .flex_row()
            .gap_2()
            .items_center()
            .child(skeleton(pal, gpui::relative(0.55), 14.0));
        if i % 2 == 0 {
            row = row.child(skeleton(pal, gpui::relative(0.2), 14.0));
        }
        out = out.child(row);
    }
    out
}

/// Кнопка [`Click`] с состоянием загрузки: спиннер вместо действия.
pub(crate) fn loading_btn(
    cx: &mut Context<'_, Root>,
    label: impl Into<SharedString>,
    loading: bool,
    bg: u32,
    fg: u32,
    click: Click,
) -> Div {
    if loading {
        busy_label(label.into(), bg, fg)
    } else {
        btn(cx, label, bg, fg, click)
    }
}

/// Кнопка-замыкание с состоянием загрузки.
pub(crate) fn loading_act_btn(
    cx: &mut Context<'_, Root>,
    label: impl Into<SharedString>,
    loading: bool,
    bg: u32,
    fg: u32,
    f: impl FnOnce(&mut Root, &mut Context<'_, Root>) + 'static,
) -> Div {
    if loading {
        busy_label(label.into(), bg, fg)
    } else {
        act_btn(cx, label, bg, fg, f)
    }
}

/// Кнопка с подсветкой наведения и состоянием загрузки.
pub(crate) fn loading_act_btn_hover(
    cx: &mut Context<'_, Root>,
    label: impl Into<SharedString>,
    loading: bool,
    bg: u32,
    hover_bg: u32,
    fg: u32,
    f: impl FnOnce(&mut Root, &mut Context<'_, Root>) + 'static,
) -> Div {
    if loading {
        busy_label(label.into(), bg, fg)
    } else {
        act_btn_hover(cx, label, bg, hover_bg, fg, f)
    }
}

/// Неактивная кнопка со спиннером (команда уже в полёте).
pub(crate) fn busy_label(label: SharedString, bg: u32, fg: u32) -> Div {
    div()
        .px_2()
        .py_1()
        .rounded_md()
        .bg(rgb(bg))
        .text_color(rgb(fg))
        .opacity(0.75)
        .flex()
        .flex_row()
        .gap_2()
        .items_center()
        .child(SPINNER_FRAMES[spinner_phase()])
        .child(label)
}
