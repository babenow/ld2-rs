//! Сущности локации: строки, руны, шкалы (RF3m).

use ld2_core::domain;

use super::gather::{self, HARVEST_LEVEL_GAP};
use super::*;

const MS_PER_SECOND: i64 = 1000;
const MS_PER_SECOND_F: f64 = 1000.0;
const DEFAULT_RUNE_RECHARGE_MS: i64 = 30_000;
const BUFF_BLINK_LEFT_S: i64 = 3;
const BUFF_BLINK_PERIOD_MS: i64 = 500;

/// R-dnd: снапшот предмета на земле (`extra["item"]`) — строка как в
/// рюкзаке (цвет редкости, +N, ×qty, иконки слотов).
fn ground_snapshot(entity: &Entity) -> Option<ItemSnapshot> {
    entity
        .extra
        .get("item")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// M48c: станции крафта на объекте — массив `extra.stations`
/// (несколько профессий на одном станке) или одиночная пара
/// `station`+`profession` (+`tool`). Пусто — объект не станок.
fn station_entries(entity: &Entity) -> Vec<(String, String, Option<String>)> {
    if let Some(list) = entity.extra.get("stations").and_then(|v| v.as_array()) {
        return list
            .iter()
            .filter_map(|s| {
                Some((
                    s.get("profession")?.as_str()?.to_string(),
                    s.get("station")?.as_str()?.to_string(),
                    s.get("tool").and_then(|v| v.as_str()).map(str::to_string),
                ))
            })
            .collect();
    }
    let Some(station) = entity.extra.get("station").and_then(|v| v.as_str()) else {
        return Vec::new();
    };
    let Some(profession) = entity.extra.get("profession").and_then(|v| v.as_str()) else {
        return Vec::new();
    };
    vec![(
        profession.to_string(),
        station.to_string(),
        entity
            .extra
            .get("tool")
            .and_then(|v| v.as_str())
            .map(str::to_string),
    )]
}

/// M53 (заказчик): свечение карточки в списке монстров — босс как
/// легендарный предмет, элита как эпик, но слабее (меньше радиус и
/// прозрачность). Тег элиты — `"elite"` (контент/`docs/data-model.md`).
fn mob_card_glow(entity: &Entity, pal: &Palette) -> Vec<gpui::BoxShadow> {
    if entity.boss.is_some() {
        return crate::root::sheet::rarity_glow_inset(domain::RARITY_LEGENDARY, pal);
    }
    let elite = entity
        .tags
        .iter()
        .flatten()
        .any(|t| t == "elite" || t == "элита");
    if !elite {
        return vec![];
    }
    let base = crate::root::sheet::rarity_color(domain::RARITY_EPIC, pal) & 0xff_ffff;
    vec![gpui::BoxShadow {
        color: gpui::rgba((base << 8) | 0x28).into(),
        offset: gpui::point(px(0.0), px(0.0)),
        blur_radius: px(4.0),
        spread_radius: px(0.0),
        inset: true,
    }]
}

/// M48: подпись категории монстра по `extra.category`; неизвестная
/// категория — без значка (аддитивно §11).
pub(crate) fn monster_category_label(
    entity: &Entity,
    lang: ld2_core::l10n::Lang,
) -> Option<String> {
    let category = entity.extra.get("category")?.as_str()?;
    let key = ld2_core::l10n::monster_category_key(category)?;
    Some(ld2_core::l10n::t(lang, key).to_string())
}

impl Root {
    /// Строка сущности: левый клик — цель, ПКМ — действия (ФР-03/05).
    pub(crate) fn entity_row(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        entity: Entity,
        safe: bool,
        afar: bool,
    ) -> AnyElement {
        let lang = self.lang;
        let player_corpse = entity.kind == EntityKind::Corpse && entity.was_player.unwrap_or(false);
        let selected = self.store.target.as_deref() == Some(entity.id.as_str());
        let id = entity.id.clone();

        // R-dnd (заказчик): предмет на земле — отображение как в
        // рюкзаке (extra["item"] = ItemSnapshot); старый сервер поля
        // не шлёт → прежний вид (аддитивно §11).
        let ground_snap = ground_snapshot(&entity);

        let mut row = div()
            .id(format!("ld2-ent-{}", entity.id))
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(if selected { pal.selection } else { pal.panel }))
            .border_1()
            .border_color(rgb(pal.border))
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(pal.selection)))
            .on_mouse_move(cx.listener(|_, _, _, cx| cx.notify()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener({
                    let id = id.clone();
                    move |this, _, _, cx| {
                        // M49 (заказчик): из «Вдали» цель берётся
                        // только с дальнобойным оружием в руках;
                        // диалоги/лут на расстоянии недоступны.
                        if afar {
                            if this.ranged_in_hands() {
                                this.store.select_target(id.clone());
                            } else {
                                this.store.notice =
                                    Some(t(this.lang, Key::AfarNeedRanged).to_string());
                            }
                            cx.notify();
                            return;
                        }
                        let found = this
                            .store
                            .snapshot
                            .as_ref()
                            .and_then(|s| s.location.entities.iter().find(|e| e.id == id));
                        let kind = found.map(|e| e.kind);
                        // M20/F20c: предмет на земле (extra.ground).
                        let ground = found.is_some_and(|e| {
                            e.extra.get("ground").and_then(|v| v.as_bool()) == Some(true)
                        });
                        match kind {
                            Some(EntityKind::Monster) | Some(EntityKind::Player) => {
                                this.store.select_target(id.clone());
                            }
                            // M18/F35: клик по NPC → диалог (поговорить/квесты).
                            Some(EntityKind::Npc) => {
                                this.on_click(Click::NpcTalk(id.clone()), cx);
                            }
                            // M20/F20c: левый клик по предмету на земле —
                            // подобрать (как «Подобрать» в меню).
                            Some(EntityKind::Object) if ground => {
                                this.on_click(Click::UseItem(id.clone()), cx);
                            }
                            // M23: сундук — то же окно подятия, что и
                            // труп (лут + рюкзак); ПКМ — меню.
                            Some(EntityKind::Container) => {
                                this.on_click(Click::LootOpen(id.clone()), cx);
                            }
                            // M23: ЛКМ по трупу — окно подятия предмета
                            // (лут слева, рюкзак справа); ПКМ — меню.
                            Some(EntityKind::Corpse) => {
                                this.on_click(Click::LootOpen(id.clone()), cx);
                            }
                            _ => {}
                        }
                        cx.notify();
                    }
                }),
            );
        // Тултип: у предмета на земле — карточка описания (как в
        // рюкзаке), у прочих сущностей — прежний текстовый.
        if ground_snap.is_none() {
            row = row.tooltip(Tooltip::text(entity_tooltip(&entity)));
        }

        if player_corpse {
            row = row.child(div().text_color(rgb(pal.warn)).child("⚠"));
        }
        // M47 (заказчик): у монстров — карточка: полоса HP над именем,
        // фаза и статус снизу, баффы/дебаффы с таймером правее имени.
        if entity.kind == EntityKind::Monster {
            let mut card = div()
                .id(format!("ld2-ent-card-{}", entity.id))
                .flex()
                .flex_col()
                .gap_1()
                .flex_grow_1();
            // M53 (заказчик): свечение карточки — босс как легендарка,
            // элита как эпик, но слабее.
            card = card.shadow(mob_card_glow(&entity, pal));
            // HP — над именем (заказчик).
            if let Some(hp) = &entity.hp {
                card = card.child(bar(
                    hp.cur as f32 / hp.max.max(1) as f32,
                    format!("{}/{}", hp.cur, hp.max),
                    pal.danger,
                    pal,
                ));
            }
            let mut mid = div().flex().flex_row().items_center().gap_2();
            let mut name_cell = div().flex().flex_row().items_center().gap_1().flex_grow_1();
            if entity.boss.is_some() {
                name_cell = name_cell.child(fa_icon("solid/skull", px(13.0), rgb(pal.danger)));
            }
            name_cell = name_cell.child(
                div()
                    .font_weight(if entity.boss.is_some() {
                        gpui::FontWeight::BOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(rgb(if entity.boss.is_some() {
                        pal.danger
                    } else {
                        pal.text
                    }))
                    .child(entity.name.clone()),
            );
            mid = mid.child(name_cell);
            // M48: значок категории монстра (гуманоид/животное/…).
            if let Some(label) = monster_category_label(&entity, lang) {
                mid = mid.child(
                    div()
                        .px_1()
                        .rounded_sm()
                        .border_1()
                        .border_color(rgb(pal.border))
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(pal.muted))
                        .child(label),
                );
            }
            // M45: моб соседней локации — пометка «· Лес».
            if entity.extra.get("nearby").and_then(|v| v.as_bool()) == Some(true) {
                if let Some(loc_name) = entity.extra.get("location_name").and_then(|v| v.as_str()) {
                    mid = mid.child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_XS))
                            .text_color(rgb(pal.muted))
                            .child(format!("· {loc_name}")),
                    );
                }
            }
            for tag in entity.tags.iter().flatten() {
                mid = mid.child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(pal.warn))
                        .child(tag.clone()),
                );
            }
            // M47: баффы/дебаффы с таймером — правее имени (заказчик).
            if let Some(effects) = self.entity_effects(&entity, lang, pal) {
                mid = mid.child(effects);
            }
            card = card.child(mid);
            // M53 (заказчик): фаза/каст босса и прогресс атаки — в
            // блоке цели (`hud::target_block`), в карточке их нет.
            card = self.entity_mob_status(card, &entity, lang, pal);
            row = row.child(card);
        } else {
            // M25: босс — особая строка: череп перед именем (цвет
            // опасности), глиф/имя текущей фазы и каст (подготовка).
            if entity.boss.is_some() {
                row = row.child(fa_icon("solid/skull", px(13.0), rgb(pal.danger)));
                row = row.child(
                    div()
                        .flex_grow_1()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(rgb(pal.danger))
                        .child(entity.name.clone()),
                );
            } else if let Some(snap) = &ground_snap {
                // R-dnd (заказчик): подпись как в рюкзаке — цвет редкости,
                // +N, ×qty, иконки слотов; свечение эпика/легендарки.
                row = row.shadow(crate::root::sheet::rarity_glow_inset(&snap.rarity, pal));
                row = row.child(
                    div()
                        .flex_grow_1()
                        .child(crate::root::sheet::item_label_stack(
                            snap,
                            crate::root::sheet::item_color(snap, pal),
                        )),
                );
            } else {
                let tags: Vec<String> = entity.tags.clone().unwrap_or_default();
                if entity.kind == EntityKind::Npc && !tags.is_empty() {
                    // M43e: тег под именем: «Ракс <Кузнец>».
                    row = row.child(
                        div()
                            .flex_grow_1()
                            .flex_row()
                            .flex_wrap()
                            .gap_1()
                            .items_center()
                            .child(entity.name.clone())
                            .child(
                                div()
                                    .text_size(px(crate::ui_tokens::FONT_XS))
                                    .text_color(rgb(pal.muted))
                                    .child(format!("<{}>", tags.join(", "))),
                            ),
                    );
                } else {
                    row = row.child(div().flex_grow_1().child(entity.name.clone()));
                }
            }
            // M45: моб соседней локации — пометка «[Лес]» (бить можно
            // только дистанционным оружием).
            if entity.extra.get("nearby").and_then(|v| v.as_bool()) == Some(true) {
                if let Some(loc_name) = entity.extra.get("location_name").and_then(|v| v.as_str()) {
                    row = row.child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_XS))
                            .text_color(rgb(pal.muted))
                            .child(format!("· {loc_name}")),
                    );
                }
            }
            if let Some(boss) = &entity.boss {
                row = row.child(
                    div()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(crate::rune_glyph::glyph_div_for(
                            boss.glyph.as_deref(),
                            &boss.name,
                        ))
                        .child(
                            div()
                                .text_size(px(crate::ui_tokens::FONT_XS))
                                .text_color(rgb(pal.muted))
                                .child(boss.name.clone()),
                        ),
                );
                if let Some(casting) = &boss.casting {
                    row = row.child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_XS))
                            .text_color(rgb(pal.warn))
                            .child(tf(lang, Key::MobCasting, &[("{name}", casting.as_str())])),
                    );
                }
            }
            if let Some(hp) = &entity.hp {
                row = row.child(bar(
                    hp.cur as f32 / hp.max.max(1) as f32,
                    format!("{}/{}", hp.cur, hp.max),
                    pal.danger,
                    pal,
                ));
            }
            row = self.entity_mob_status(row, &entity, lang, pal);
            for tag in entity.tags.iter().flatten() {
                // M43e: у NPC тег показан в строке имени «<Кузнец>».
                if entity.kind == EntityKind::Npc {
                    continue;
                }
                row = row.child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(pal.warn))
                        .child(tag.clone()),
                );
            }
        }
        if entity.kind == EntityKind::Resource {
            let preview = gather::xp_preview(&self.store, &entity);
            row = row.child(gather::button(cx, lang, pal, id.clone(), preview));
        }

        let menu = self.entity_menu(cx, lang, &entity, id.clone(), safe, player_corpse);
        let menu_el = ContextMenu::new(format!("ld2-ctx-{}", entity.id), menu).child(row);
        // Тултип описания предмета на земле — тот же виджет, что в
        // рюкзаке (задержка 1с, пульс наружу — заказчик).
        if let Some(snap) = ground_snap {
            let detail = serde_json::to_value(&snap).unwrap_or_default();
            let skills = self.skill_names_for(&detail);
            crate::root::sheet::item_tooltip_trigger(
                format!("ld2-ent-tip-{}", id),
                menu_el,
                detail,
                skills,
                self.config.theme.clone(),
                lang,
                snap.rarity.clone(),
                format!(
                    "{} · {} · +{}",
                    snap.name,
                    rarity_label(lang, &snap.rarity),
                    snap.upgrade
                ),
                id,
            )
            .into_any_element()
        } else {
            menu_el.into_any_element()
        }
    }

    // ── hotbar (ФР-05/09) ─────────────────────────────────────────────────

    /// M14/F4: панель действий (бывший hotbar): атака → активки →
    /// побег → руны → свитки/зелья. Каждая кнопка учитывает собственный
    /// кулдаун и глобальный (приоритет — max) и показывает причину
    /// недоступности в тултипе.
    /// M24: строки индикаторов вставленных рун — под индикатором
    /// ресурса персонажа (указание заказчика): глиф руны, правее —
    /// прогрессбар заполнения заряда, правее бара — `N/M`. Только
    /// РУНЫ из НАДЕТОЙ экипировки (боевой ресурс); самоцветы не
    /// показываются — у них нет заклинания (`spell` пустой) и бар
    /// зарядов бессмыслен. Бар — время до следующего такта тикера
    /// (`time`), при `item`-режиме — доля зарядов; максимум — бар
    /// заполнен. Тултип (указание заказчика): имя · редкость,
    /// серверные подписи (§8) и заряды.
    pub(crate) fn rune_indicator_rows(
        &self,
        snap: &StateSnapshot,
        pal: &Palette,
    ) -> Vec<Stateful<Div>> {
        let lang = self.lang;
        let equipped: std::collections::HashSet<&str> = snap
            .char
            .equip
            .values()
            .flatten()
            .map(String::as_str)
            .collect();
        let now = self.now_ms();
        let phase = self.store.rune_recharge_phase_ms.unwrap_or(now);
        let (mode, interval_ms) = self
            .store
            .session
            .as_ref()
            .map(|s| {
                (
                    s.magic.rune_recharge.clone(),
                    (s.magic.rune_recharge_s * MS_PER_SECOND_F).round() as i64,
                )
            })
            .unwrap_or_else(|| ("time".to_string(), DEFAULT_RUNE_RECHARGE_MS));
        // Доля прошедшего такта (время до следующего заряда).
        let tick_fill = ((now - phase) as f32 / (interval_ms.max(1) as f32)).clamp(0.0, 1.0);
        let mut rows = Vec::new();
        for item in &snap.char.inventory {
            if !equipped.contains(item.uid.as_str()) {
                continue;
            }
            let Some(sockets) = item.sockets.as_ref() else {
                continue;
            };
            for socket in sockets {
                let Some(rune) = socket.rune.as_ref() else {
                    continue;
                };
                // M24: только руны — у самоцветов spell пустой
                // (заклинания нет), бар зарядов для них бессмыслен.
                if rune.spell.is_empty() {
                    continue;
                }
                let fill = if rune.charges >= rune.max {
                    1.0
                } else if mode == "time" {
                    tick_fill
                } else {
                    rune.charges as f32 / rune.max.max(1) as f32
                };
                // Тултип: имя · редкость, серверные подписи (§8)
                // и заряды (указание заказчика).
                let mut tip = vec![format!(
                    "{} · {}",
                    rune.name,
                    rarity_label(
                        lang,
                        rune.rarity.as_deref().unwrap_or(domain::RARITY_COMMON)
                    )
                )];
                tip.extend(rune.detail.iter().flatten().cloned());
                tip.push(format!(
                    "{}: {}/{}",
                    t(lang, Key::StatCharges),
                    rune.charges,
                    rune.max
                ));
                let (head_c, body_c) = (pal.text, pal.muted);
                let row = div()
                    .id(format!("ld2-rune-ind-{}-{}", item.uid, socket.index))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().text_size(px(crate::ui_tokens::FONT_LG)).child(
                        crate::rune_glyph::glyph_div_for(rune.glyph.as_deref(), &rune.name),
                    ))
                    .child(
                        div()
                            .w(px(88.0))
                            .h(px(8.0))
                            .rounded_md()
                            .bg(rgb(pal.border))
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(fill.clamp(0.0, 1.0)))
                                    .rounded_md()
                                    .bg(rgb(pal.accent)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_SM))
                            .text_color(rgb(pal.muted))
                            .child(format!("{}/{}", rune.charges, rune.max)),
                    )
                    .tooltip(Tooltip::rich(move |_, _| {
                        let mut col = div().flex().flex_col().gap_1();
                        for (i, line) in tip.iter().enumerate() {
                            col = col.child(
                                div()
                                    .text_size(if i == 0 { px(12.0) } else { px(11.0) })
                                    .text_color(if i == 0 { rgb(head_c) } else { rgb(body_c) })
                                    .child(line.clone()),
                            );
                        }
                        col.into_any_element()
                    }));
                rows.push(row);
            }
        }
        rows
    }

    /// M24: строки активных бафов рун — глиф, название (стак) и
    /// остаток; когда до конца ≤3 с — строка моргает раз в секунду
    /// (указание заказчика; полупрозрачность — без прыжков строки).
    pub(crate) fn rune_buff_rows(&self, snap: &StateSnapshot, pal: &Palette) -> Vec<Stateful<Div>> {
        let lang = self.lang;
        let now_ms = self.now_ms();
        let now = now_ms / MS_PER_SECOND; // epoch-секунды (expires_at)
        let active = filter_active_buffs(&snap.char.buffs, now);
        if active.is_empty() {
            return Vec::new();
        }
        let equipped: std::collections::HashSet<&str> = snap
            .char
            .equip
            .values()
            .flatten()
            .map(String::as_str)
            .collect();
        let mut glyphs: std::collections::HashMap<&str, Option<String>> =
            std::collections::HashMap::new();
        for item in &snap.char.inventory {
            if !equipped.contains(item.uid.as_str()) {
                continue;
            }
            for socket in item.sockets.iter().flatten() {
                if let Some(rune) = &socket.rune {
                    if let Some(def_id) = rune.def_id.as_deref() {
                        glyphs.insert(def_id, rune.glyph.clone());
                    }
                }
            }
        }
        let mut rows = Vec::new();
        for buff in active {
            // Индикаторы — только рунные баффы (kind = def_id руны).
            if !buff.kind.starts_with("rune_") {
                continue;
            }
            let left = (buff.expires_at - now).max(0);
            // Моргание раз в секунду на последних3 секундах.
            let dim = left <= BUFF_BLINK_LEFT_S && (now_ms / BUFF_BLINK_PERIOD_MS) % 2 == 1;
            let glyph = glyphs.get(buff.kind.as_str()).cloned().flatten();
            let title = if buff.stacks > 1 {
                format!("{} ×{}", buff.title, buff.stacks)
            } else {
                buff.title.clone()
            };
            rows.push(
                div()
                    .id(format!("ld2-rune-buff-{}", buff.kind))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .opacity(if dim { 0.0 } else { 1.0 })
                    .child(div().text_size(px(crate::ui_tokens::FONT_LG)).child(
                        crate::rune_glyph::glyph_div_for(glyph.as_deref(), &buff.kind),
                    ))
                    .child(div().text_size(px(crate::ui_tokens::FONT_SM)).child(title))
                    .child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_XS))
                            .text_color(rgb(pal.muted))
                            .child(format_duration(lang, left)),
                    ),
            );
        }
        rows
    }

    /// M24: единый прогресс-бар левой колонки — одна сущность на
    /// снятие шкур/освежевание, инкрустацию и заточку (подпись
    /// «Действие · имя», запуск — `Root::start_progress`); гаснет в
    /// tick по исчезновению источника, плавность — быстрый тик.
    pub(crate) fn progress_bar(&self, pal: &Palette) -> Option<Div> {
        if let Some(bar) = self.craft_progress_bar(pal, self.lang) {
            return Some(bar);
        }
        let p = self.cast_progress.as_ref()?;
        let elapsed = (self.now_ms() - p.started_ms).max(0);
        let frac = elapsed as f32 / p.duration_ms as f32;
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .items_center()
                .child(
                    div()
                        .w(px(BAR_WIDTH))
                        .h(px(10.0))
                        .rounded_md()
                        .bg(rgb(pal.border))
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(frac.clamp(0.0, 1.0)))
                                .rounded_md()
                                .bg(rgb(pal.accent)),
                        ),
                )
                // Описание — под прогресс-баром (указание заказчика).
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(pal.muted))
                        .child(p.label.clone()),
                ),
        )
    }

    /// M47 (заказчик): баффы/дебаффы моба с таймером — значки правее
    /// имени (`extra["effects"]`, `until` в мс epoch). Истёкшие не
    /// показываются; на последних 3 с — моргание.
    fn entity_effects(
        &self,
        entity: &Entity,
        lang: ld2_core::l10n::Lang,
        pal: &Palette,
    ) -> Option<gpui::Div> {
        let list = entity.extra.get("effects")?.as_array()?;
        let now_ms = self.now_ms();
        let mut badges: Vec<gpui::AnyElement> = Vec::new();
        for effect in list {
            let Some(kind) = effect.get("kind").and_then(|v| v.as_str()) else {
                continue;
            };
            let Some(until) = effect.get("until").and_then(|v| v.as_i64()) else {
                continue;
            };
            let left_ms = until - now_ms;
            if left_ms <= 0 {
                continue;
            }
            let left_s = (left_ms + MS_PER_SECOND - 1) / MS_PER_SECOND;
            let (key, color) = match kind {
                "stun" => (Key::EffectStun, pal.warn),
                "root" => (Key::EffectRoot, pal.warn),
                "bleed" => (Key::EffectBleed, pal.danger),
                "burn" => (Key::EffectBurn, pal.danger),
                _ => continue,
            };
            let dim = left_s <= BUFF_BLINK_LEFT_S && (now_ms / BUFF_BLINK_PERIOD_MS) % 2 == 1;
            badges.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_1()
                    .rounded_sm()
                    .bg(rgb(pal.panel))
                    .opacity(if dim { 0.35 } else { 1.0 })
                    .child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_XS))
                            .text_color(rgb(color))
                            .child(t(lang, key)),
                    )
                    .child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_XS))
                            .text_color(rgb(pal.muted))
                            .child(format_duration(lang, left_s)),
                    )
                    .into_any_element(),
            );
        }
        if badges.is_empty() {
            return None;
        }
        let mut out = div().flex().flex_row().items_center().gap_1();
        for badge in badges {
            out = out.child(badge);
        }
        Some(out)
    }

    /// M49: в руках дальнобойное оружие (посох/жезл или лук) — из
    /// экипированного предмета правой руки (зеркало серверного
    /// `stats::weapon_is_ranged`).
    pub(crate) fn ranged_in_hands(&self) -> bool {
        let Some(snap) = self.store.snapshot.as_ref() else {
            return false;
        };
        let Some(uid) = snap
            .char
            .equip
            .get(domain::SLOT_MAIN_HAND)
            .cloned()
            .flatten()
        else {
            return false;
        };
        let Some(item) = snap.char.inventory.iter().find(|i| i.uid == uid) else {
            return false;
        };
        matches!(
            item.item_type.as_str(),
            domain::ITEM_STAFF | domain::ITEM_WAND
        ) || (item.item_type == domain::ITEM_WEAPON
            && item.extra.get("skill").and_then(|v| v.as_str()) == Some("bow"))
    }

    /// M49 (заказчик): баффы/дебаффы цели в блоке таргета — у монстров
    /// `extra.effects` (стан/рут/кровотечение/горение, M47), у игроков
    /// `extra.buffs` (BuffState); за 3 с до конца плашка моргает.
    pub(crate) fn target_status(
        &self,
        entity: &Entity,
        lang: ld2_core::l10n::Lang,
        pal: &Palette,
    ) -> Option<gpui::Div> {
        let now_ms = self.now_ms();
        let mut badges: Vec<gpui::AnyElement> = Vec::new();
        if let Some(list) = entity.extra.get("effects").and_then(|v| v.as_array()) {
            for effect in list {
                let (Some(kind), Some(until)) = (
                    effect.get("kind").and_then(|v| v.as_str()),
                    effect.get("until").and_then(|v| v.as_i64()),
                ) else {
                    continue;
                };
                let (key, color) = match kind {
                    "stun" => (Key::EffectStun, pal.warn),
                    "root" => (Key::EffectRoot, pal.warn),
                    "bleed" => (Key::EffectBleed, pal.danger),
                    "burn" => (Key::EffectBurn, pal.danger),
                    _ => continue,
                };
                if let Some(badge) =
                    self.status_badge(t(lang, key).to_string(), until - now_ms, color, pal, lang)
                {
                    badges.push(badge);
                }
            }
        }
        if let Some(list) = entity.extra.get("buffs").and_then(|v| v.as_array()) {
            for buff in list {
                let Some(title) = buff.get("title").and_then(|v| v.as_str()) else {
                    continue;
                };
                let Some(expires_at) = buff.get("expires_at").and_then(|v| v.as_i64()) else {
                    continue;
                };
                let stacks = buff.get("stacks").and_then(|v| v.as_i64()).unwrap_or(0);
                let label = if stacks > 1 {
                    format!("{title} ×{stacks}")
                } else {
                    title.to_string()
                };
                if let Some(badge) = self.status_badge(
                    label,
                    expires_at * MS_PER_SECOND - now_ms,
                    pal.accent,
                    pal,
                    lang,
                ) {
                    badges.push(badge);
                }
            }
        }
        if badges.is_empty() {
            return None;
        }
        let mut out = div().flex().flex_row().items_center().gap_1().flex_wrap();
        for badge in badges {
            out = out.child(badge);
        }
        Some(out)
    }

    /// M49: плашка статуса цели — название (цвет по виду), остаток
    /// времени; за §BUFF_BLINK_LEFT_S до конца моргает.
    fn status_badge(
        &self,
        label: String,
        left_ms: i64,
        color: u32,
        pal: &Palette,
        lang: ld2_core::l10n::Lang,
    ) -> Option<gpui::AnyElement> {
        if left_ms <= 0 {
            return None;
        }
        let now_ms = self.now_ms();
        let left_s = (left_ms + MS_PER_SECOND - 1) / MS_PER_SECOND;
        let dim = left_s <= BUFF_BLINK_LEFT_S && (now_ms / BUFF_BLINK_PERIOD_MS) % 2 == 1;
        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .px_1()
                .rounded_sm()
                .bg(rgb(pal.panel))
                .opacity(if dim { 0.35 } else { 1.0 })
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(color))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(pal.muted))
                        .child(format_duration(lang, left_s)),
                )
                .into_any_element(),
        )
    }

    fn entity_mob_status(
        &mut self,
        mut row: gpui::Stateful<gpui::Div>,
        entity: &Entity,
        lang: ld2_core::l10n::Lang,
        pal: &Palette,
    ) -> gpui::Stateful<gpui::Div> {
        // M25: кого монстр атакует — «атакует вас» / «атакует {имя}».
        if entity.kind == EntityKind::Monster {
            if let Some(target_id) = entity.attacking.clone() {
                let my_id = self.store.snapshot.as_ref().map(|s| s.char.id.clone());
                if Some(target_id.as_str()) == my_id.as_deref() {
                    row = row.child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_XS))
                            .text_color(rgb(pal.danger))
                            .child(t(lang, Key::MobAttacksYou)),
                    );
                } else {
                    let name = self.store.snapshot.as_ref().and_then(|s| {
                        s.location
                            .entities
                            .iter()
                            .find(|e| e.id == target_id && e.kind == EntityKind::Player)
                            .map(|e| e.name.clone())
                    });
                    if let Some(name) = name {
                        row = row.child(
                            div()
                                .text_size(px(crate::ui_tokens::FONT_XS))
                                .text_color(rgb(pal.warn))
                                .child(tf(lang, Key::MobAttacks, &[("{name}", name.as_str())])),
                        );
                    }
                }
            }
        }
        // M53 (заказчик): прогресс-бар атаки перенесён в блок цели
        // (`hud::target_block`).
        row
    }

    /// Контекстное меню сущности (RF3m: часть `entity_row`).
    fn entity_menu(
        &mut self,
        cx: &mut Context<'_, Self>,
        lang: ld2_core::l10n::Lang,
        entity: &Entity,
        id: String,
        safe: bool,
        player_corpse: bool,
    ) -> Menu {
        // M11.4: правый клик — контекстное меню Ely (попап по курсору;
        // паритет egui context_menu, инлайн-раскрытие M10 убрано).
        let attackable = !safe && matches!(entity.kind, EntityKind::Monster | EntityKind::Player);
        let this = cx.entity();
        let mk = |label: String, click: Click| {
            let this = this.clone();
            MenuItem::new(label).on_click(move |_window, acx| {
                this.update(acx, |root, cx| root.on_click(click.clone(), cx));
            })
        };
        // Готовый пункт меню + действие (для иконок/отключения M22).
        let mk_item = |item: MenuItem, click: Click| {
            let this = this.clone();
            item.on_click(move |_window, acx| {
                this.update(acx, |root, cx| root.on_click(click.clone(), cx));
            })
        };
        let mut menu = Menu::new();
        if entity.kind == EntityKind::Npc {
            // M18/F35: диалог NPC — поговорить/квесты.
            menu = menu.item(mk(
                t(lang, Key::BtnTalk).to_string(),
                Click::NpcTalk(id.clone()),
            ));
        }
        // M23: на трупе и сундуке «Осмотреть» открывает то же окно
        // подятия, что и ЛКМ по строке (лут + рюкзак); у прочих
        // сущностей — прежняя модалка осмотра.
        // M35: игрок — «Осмотреть» открывает карточку (экипировка,
        // уровень, профессии); позиция — курсор в момент клика.
        if entity.kind == EntityKind::Player {
            let this = cx.entity();
            let id = id.clone();
            menu = menu.item(MenuItem::new(t(lang, Key::Examine).to_string()).on_click(
                move |window, acx| {
                    let pos = window.mouse_position();
                    this.update(acx, |root, cx| {
                        root.inspect_at = Some((f32::from(pos.x), f32::from(pos.y)));
                        root.on_click(Click::InspectPlayer(id.clone()), cx);
                    });
                },
            ));
        } else {
            menu = menu.item(mk(
                t(lang, Key::Examine).to_string(),
                if matches!(entity.kind, EntityKind::Corpse | EntityKind::Container) {
                    Click::LootOpen(id.clone())
                } else {
                    Click::Examine(id.clone())
                },
            ));
        }
        // M63 (заказчик): «Описание» монстра — текст и таблица лута
        // в отдельном окне (в тултипе описание больше не показываем).
        if entity.kind == EntityKind::Monster {
            let ent = entity.clone();
            let this = cx.entity();
            menu = menu.item(MenuItem::new(t(lang, Key::MenuDesc).to_string()).on_click(
                move |_window, acx| {
                    let ent = ent.clone();
                    this.update(acx, |root, cx| {
                        root.creature_detail = Some(ent.clone());
                        root.open_popup(PopupKind::Creature);
                        cx.notify();
                    });
                },
            ));
        }
        // M20/F20b: добыча ресурса (инструмент/ранг — на сервере).
        // M39: иконка ожидаемого опыта; гейт уровня25 — пункт отключён.
        if entity.kind == EntityKind::Resource {
            let (item, blocked) = gather::menu_item(lang, gather::xp_preview(&self.store, entity));
            menu = menu.item(if blocked {
                item.disabled(true)
            } else {
                mk_item(item, Click::Gather(id.clone()))
            });
        }
        // M20/F20c: подбор предмета с земли (extra.ground).
        if entity.kind == EntityKind::Object
            && entity.extra.get("ground").and_then(|v| v.as_bool()) == Some(true)
        {
            menu = menu.item(mk(
                t(lang, Key::PickUpBtn).to_string(),
                Click::UseItem(id.clone()),
            ));
        }
        // M43: станция крафта (наковальня/стол) — «Использовать».
        // M48c: у станка может быть несколько профессий
        // (`extra.stations`), тогда пункт подписан профессией.
        if entity.kind == EntityKind::Object {
            let stations = station_entries(entity);
            let many = stations.len() > 1;
            for (profession, station, tool) in stations {
                let label = if many {
                    format!(
                        "{} ({})",
                        t(lang, Key::MenuUse),
                        crate::root::professions::prof_label(lang, &profession)
                    )
                } else {
                    t(lang, Key::MenuUse).to_string()
                };
                menu = menu.item(mk(
                    label,
                    Click::UseStation {
                        profession,
                        station,
                        tool,
                    },
                ));
            }
        }
        // Снятие шкур (M22): пункты — при изученной профессии, ноже
        // и флагах трупа; сделанные действия скрываются (флаги
        // skin_done/gut_done приходят в extra трупа). Иконка пункта
        // «Снять шкуру» — ожидаемый опыт (согласовано заказчиком):
        // недостаточный уровень (гейт25+) → Lock + отключение;
        // 0 XP → EyeOff, <15 → Star, <30 → Sparkles, ≥30 → Zap.
        if entity.kind == EntityKind::Corpse {
            if let Some(harv) = entity.extra.get("harvest") {
                let snap = self.store.snapshot.as_ref();
                let learned = snap.is_some_and(|s| {
                    s.char
                        .professions
                        .iter()
                        .any(|p| p.id == domain::PROFESSION_SKINNING)
                });
                let knife = snap.is_some_and(|s| {
                    s.char
                        .inventory
                        .iter()
                        .any(|i| i.item_type == domain::ITEM_SKINNING_KNIFE)
                });
                // M48b: нож нужен для любой разделки, профессия —
                // только для снятия шкур.
                if knife {
                    let level = snap
                        .and_then(|s| {
                            s.char
                                .professions
                                .iter()
                                .find(|p| p.id == domain::PROFESSION_SKINNING)
                        })
                        .map(|p| p.level as i64)
                        .unwrap_or(0);
                    let required = harv.get("level").and_then(|v| v.as_i64()).unwrap_or(1);
                    let blocked = required - level >= HARVEST_LEVEL_GAP;
                    if learned
                        && harv.get(domain::ACTION_SKIN).and_then(|v| v.as_bool()) == Some(true)
                        && harv.get("skin_done").and_then(|v| v.as_bool()) != Some(true)
                    {
                        // M39: ожидаемый опыт — общая шкала 10..40
                        // (обратно сложности), как у руды.
                        let xp = gather::action_xp(required, level);
                        let icon = gather::xp_icon(xp, blocked);
                        let item = MenuItem::new(t(lang, Key::SkinBtn)).icon(icon);
                        menu = menu.item(if blocked {
                            item.disabled(true)
                        } else {
                            mk_item(
                                item,
                                Click::Harvest(id.clone(), domain::ACTION_SKIN.to_string()),
                            )
                        });
                    }
                    if harv.get(domain::ACTION_GUT).and_then(|v| v.as_bool()) == Some(true)
                        && harv.get("gut_done").and_then(|v| v.as_bool()) != Some(true)
                    {
                        let item = MenuItem::new(t(lang, Key::GutBtn));
                        menu = menu.item(mk_item(
                            item,
                            Click::Harvest(id.clone(), domain::ACTION_GUT.to_string()),
                        ));
                    }
                }
            }
        }

        if attackable {
            menu = menu.item(mk(
                t(lang, Key::Attack).to_string(),
                Click::Attack(id.clone()),
            ));
        }
        if entity.kind == EntityKind::Player {
            menu = menu.item(mk(
                t(lang, Key::PartyInviteBtn).to_string(),
                Click::PartyInvite(id.clone()),
            ));
            menu = menu.item(mk(
                t(lang, Key::TradeBtn).to_string(),
                Click::TradeOpen(id.clone()),
            ));
        }
        if player_corpse {
            menu = menu.item(MenuItem::new(t(lang, Key::CorpsePlayerHint)).disabled(true));
        }
        menu
    }
}

/// Подсказка строки сущности: имя, HP и теги. M63 (заказчик):
/// подробные статы моба убраны из тултипа — они и описание вида
/// живут в окне «Описание» (пункт меню карточки).
pub(crate) fn entity_tooltip(entity: &Entity) -> String {
    let hp = entity
        .hp
        .map(|hp| format!(" · {}/{}", hp.cur, hp.max))
        .unwrap_or_default();
    let tags = entity
        .tags
        .iter()
        .flatten()
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    // M65: описание монстра из контента (`extra.description`, M63).
    let desc = entity
        .extra
        .get("description")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!(" — {s}"))
        .unwrap_or_default();
    if tags.is_empty() {
        format!("{}{hp}{desc}", entity.name)
    } else {
        format!("{}{hp} · {tags}{desc}", entity.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(value: serde_json::Value) -> Entity {
        serde_json::from_value(value).expect("сущность из JSON")
    }

    /// M48c: одиночные `station`+`profession` и массив `stations`
    /// дают одинаковую форму записи для меню «Использовать».
    #[test]
    fn station_entries_read_single_and_array_forms() {
        let single = entity(serde_json::json!({
            "id": "st_jeweler", "kind": "object", "name": "Ювелирный стол",
            "station": "jeweler_table", "profession": "jeweler", "tool": "chisel"
        }));
        assert_eq!(
            station_entries(&single),
            vec![(
                "jeweler".into(),
                "jeweler_table".into(),
                Some("chisel".into())
            )]
        );

        let dual = entity(serde_json::json!({
            "id": "st_workbench", "kind": "object", "name": "Верстак",
            "station": "workbench",
            "stations": [
                {"profession": "leatherworking", "station": "workbench",
                 "tool": "skinning_knife"},
                {"profession": "woodcarver", "station": "workbench", "tool": "chisel"}
            ]
        }));
        let entries = station_entries(&dual);
        assert_eq!(entries.len(), 2, "у верстака две профессии: {entries:?}");
        assert_eq!(entries[0].0, "leatherworking");
        assert_eq!(entries[1].0, "woodcarver");

        // Станок без профессии (старые данные) — пункта нет.
        let bare = entity(serde_json::json!({
            "id": "st_old", "kind": "object", "name": "Стол", "station": "workbench"
        }));
        assert!(station_entries(&bare).is_empty());
    }

    /// M53 (заказчик): обычный моб — без свечения, элита — как эпик
    /// (blur 4), босс — как легендарка (blur 8).
    #[test]
    fn mob_card_glow_marks_boss_and_elite() {
        let pal = crate::palette::palette("dark");
        let normal = entity(serde_json::json!({
            "id": "m_1", "kind": "monster", "name": "Волк"
        }));
        assert!(mob_card_glow(&normal, &pal).is_empty(), "без свечения");

        let elite = entity(serde_json::json!({
            "id": "m_2", "kind": "monster", "name": "Тролль-старейшина",
            "tags": ["aggro", "elite"]
        }));
        let glow = mob_card_glow(&elite, &pal);
        assert_eq!(glow.len(), 1, "элита светится");
        assert_eq!(glow[0].blur_radius, gpui::px(4.0), "свечение слабее");

        let boss = entity(serde_json::json!({
            "id": "m_3", "kind": "monster", "name": "Древний дракон",
            "tags": ["boss", "elite"],
            "boss": {"phase": 1, "name": "Пламя", "glyph": "rune_fire"}
        }));
        let glow = mob_card_glow(&boss, &pal);
        assert_eq!(glow.len(), 1, "босс светится");
        assert_eq!(glow[0].blur_radius, gpui::px(8.0), "свечение легендарки");
    }
}
