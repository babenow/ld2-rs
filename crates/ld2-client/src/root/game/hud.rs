//! HUD игрового экрана: статус-бар, левая колонка, цель/локация,
//! история, журнал (RF3m).

use ld2_core::domain;

use super::*;
use crate::root::professions::{level_caption, prof_label, rank_key};

/// M47: сущность в соседней локации (`extra["nearby"]`, M45).
fn is_nearby(entity: &Entity) -> bool {
    entity.extra.get("nearby").and_then(|v| v.as_bool()) == Some(true)
}

/// M49: что попадает в раздел «Вдали» — только «живые» (игроки,
/// монстры и животные, NPC); показ NPC можно отключить настройкой.
/// M59: ключ группы «Вдали» — (подпись выхода, id локации).
fn afar_group(entity: &Entity) -> (String, String) {
    let get = |k: &str| entity.extra.get(k).and_then(|v| v.as_str());
    let loc = get("location").unwrap_or_default().to_string();
    let label = get("via_exit")
        .or_else(|| get("location_name"))
        .unwrap_or_default()
        .to_string();
    (label, loc)
}

fn afar_visible(kind: EntityKind, only_living: bool, show_npcs: bool) -> bool {
    if !show_npcs && kind == EntityKind::Npc {
        return false;
    }
    if only_living {
        return matches!(
            kind,
            EntityKind::Player | EntityKind::Monster | EntityKind::Npc
        );
    }
    true
}

const MS_PER_SECOND: i64 = 1000;
const ROUND_UP_MS: i64 = 999;
const CHAT_DEFAULT_PCT: f32 = 0.5;

impl Root {
    /// Статус-бар игрового экрана: слева — кнопка «Чат» (когда чат
    /// свёрнут), справа — бейдж статуса сервера (+ RTT).
    /// M36: предупреждение AFK — на последних 5 % времени: текст с
    /// обратным отсчётом и красный прогрессбар.
    fn afk_warning(&self, pal: &Palette) -> Option<Div> {
        let until = self.store.afk_until_ms?;
        let now = local_epoch_ms() + self.store.time_offset * MS_PER_SECOND;
        let left = until - now;
        if left <= 0 {
            return None;
        }
        let lang = self.lang;
        let secs = ((left + ROUND_UP_MS) / MS_PER_SECOND).max(1);
        let window = (self.store.afk_window_s.max(1) * MS_PER_SECOND) as f32;
        let frac = (left as f32 / window).clamp(0.0, 1.0);
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .mt_1()
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(pal.danger))
                        .child(tf(lang, Key::AfkWarning, &[("{s}", &secs.to_string())])),
                )
                .child(bar(frac, format!("{secs} с"), pal.danger, pal)),
        )
    }

    /// M57: профессия в статус-баре — открытая станция, иначе самая
    /// прокачанная изученная. Показываем ранг, уровень, опыт с начала
    /// уровня, полосу и остаток до конца уровня.
    fn status_profession(&mut self, pal: &Palette) -> Option<Div> {
        let lang = self.lang;
        let snap = self.store.snapshot.as_ref()?;
        let profs = &snap.char.professions;
        let active = self
            .craft_profession
            .as_ref()
            .and_then(|id| profs.iter().find(|p| &p.id == id))
            .or_else(|| profs.iter().max_by_key(|p| p.level))?;
        let span = active
            .extra
            .get("rank_span")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32)
            .unwrap_or(50);
        let total = active.xp + active.xp_to_next;
        let frac = if total > 0 {
            active.xp as f32 / total as f32
        } else {
            1.0
        };
        let caption = format!(
            "{} · {} · {}",
            prof_label(lang, &active.id),
            t(lang, rank_key(active.rank)),
            level_caption(lang, active.level, active.rank, span),
        );
        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(pal.muted))
                        .child(caption),
                )
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_SM))
                        .text_color(rgb(pal.text))
                        .child(active.xp.to_string()),
                )
                .child(
                    div()
                        .w(px(140.0))
                        .h(px(8.0))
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
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_SM))
                        .text_color(rgb(pal.muted))
                        .child(active.xp_to_next.to_string()),
                ),
        )
    }

    pub(crate) fn status_bar(&mut self, cx: &mut Context<'_, Self>, pal: &Palette) -> Div {
        let lang = self.lang;
        let mut bar = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .h(px(crate::root::STATUS_BAR_H))
            .border_t_1()
            .border_color(rgb(pal.border))
            .flex_shrink_0();
        if self.config.chat_collapsed {
            bar = bar.child(
                div()
                    .id("ld2-statusbar-chat")
                    .px_1()
                    .cursor_pointer()
                    .tooltip(Tooltip::text(t(lang, Key::ChLabel)))
                    .child(fa_icon("regular/comment-dots", px(14.0), rgb(pal.text)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        // Разворачивание из статус-бара — высота 50 %.
                        this.config.chat_collapsed = false;
                        this.config.chat_height_pct = CHAT_DEFAULT_PCT;
                        this.save_config();
                        cx.notify();
                    })),
            );
        }
        bar = bar.child(div().flex_grow_1());
        // M57: профессия и её опыт — в центре бара (заказчик):
        // ранг/уровень, опыт с начала уровня, полоса, опыт до конца.
        if let Some(prof) = self.status_profession(pal) {
            bar = bar.child(prof);
        }
        bar = bar.child(div().flex_grow_1());
        // Автор и версия клиента — справа от центра (место в центре
        // занято опытом профессии, M57).
        bar = bar.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_XS))
                .text_color(rgb(pal.muted))
                .child(tf(
                    lang,
                    Key::StatusBarAuthor,
                    &[
                        ("{author}", crate::root::AUTHOR),
                        ("{v}", env!("CARGO_PKG_VERSION")),
                    ],
                )),
        );
        // M28/B8: сумки и ёмкость — справа, левее значка связи
        // (заказчик: иконки слотов под сумки, наведение — название и
        // занятость; клик открывает окно рюкзака).
        bar = bar.child(self.status_bags(cx, pal));
        if let Some((used, total)) = self.inventory_usage() {
            let full = used as u32 >= total;
            bar = bar.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_SM))
                    .text_color(rgb(if full { pal.danger } else { pal.muted }))
                    .child(tf(
                        lang,
                        Key::BackpackUsage,
                        &[
                            ("{used}", &used.to_string()),
                            ("{total}", &total.to_string()),
                        ],
                    )),
            );
        }
        let status = self.store.transport.clone();
        bar = bar.child(status_badge(pal, lang, &status, self.store.rtt_ms));
        bar
    }

    // ── левая колонка: цель, ресурсы, история ─────────────────────────────

    pub(crate) fn left_column(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        snap: &StateSnapshot,
    ) -> Div {
        let lang = self.lang;
        // M24: ширина задаётся контейнером в game_screen (30 %,
        // резиновая); колонка тянется на всю его ширину.
        let mut col = div().flex().flex_col().gap_2().w_full();

        // Имя + бейджи статусов (ФР-11): серверные сроки, now = лок + offset.
        let mut name_row = div().flex().flex_row().items_center().gap_2().child(
            div()
                .font_weight(gpui::FontWeight::BOLD)
                .text_size(px(crate::ui_tokens::FONT_TITLE))
                .child(snap.char.name.clone()),
        );
        let now = local_epoch() + self.store.time_offset;
        for status in filter_active_statuses(&snap.char.crime.statuses, now) {
            let title = crime_kind_title(&self.store, &status.kind);
            let left = status.expires_at - now;
            name_row = name_row.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .text_color(rgb(severity_rgb(status.severity)))
                    .child(format!("{title} · {}", format_duration(lang, left))),
            );
        }
        col = col.child(name_row);

        // Ресурсы (ФР-04/09).
        // M25: шкала ХП — виджет stat_bar (выше/шире — параметры,
        // цифры поверх бара, зелёная заливка).
        col = col.child(stat_bar(
            pal.success,
            snap.char.hp.max,
            snap.char.hp.cur,
            t(lang, Key::HpLabel),
            BAR_WIDTH,
            16.0,
            pal,
        ));
        // M36: предупреждение о бездействии — под шкалой HP.
        col = col.when_some(self.afk_warning(pal), |d, warn| d.child(warn));
        // M18: ресурс по профилю — адреналин (красный), энергия
        // (тёмно-жёлтый), мана (акцентный); длина бара — общая
        // константа со шкалой здоровья.
        let (resource_label, resource_color) = match snap.char.profile.as_deref() {
            Some(domain::PROFILE_WARRIOR) => (t(lang, Key::RageLabel), 0xd1_3b_3b),
            Some(domain::PROFILE_ARCHER) => (t(lang, Key::EnergyLabel), 0xb8_96_1e),
            _ => (t(lang, Key::MpLabel), pal.accent),
        };
        // M25: шкала ресурса — тот же виджет (цвет по профилю).
        col = col.child(stat_bar(
            resource_color,
            snap.char.mp.max,
            snap.char.mp.cur,
            resource_label,
            BAR_WIDTH,
            16.0,
            pal,
        ));
        // M24: индикаторы вставленных рун (указание заказчика) —
        // под индикатором ресурса: глиф · прогрессбар заполнения ·
        // N/M (правее глифа бар, правее бара — заряды).
        for row in self.rune_indicator_rows(snap, pal) {
            col = col.child(row);
        }
        // M24: индикаторы бафов рун (указание заказчика): активные
        // баффы рун; за3 с до конца — моргание раз в секунду.
        for row in self.rune_buff_rows(snap, pal) {
            col = col.child(row);
        }
        col = col.child(
            div()
                .text_size(px(crate::ui_tokens::FONT_SM))
                .text_color(rgb(pal.muted))
                .child(format!(
                    "{}: {}",
                    t(lang, Key::XpPoolLabel),
                    snap.char.xp_pool
                )),
        );
        // M24: единый прогресс-бар (разделка/инкрустация/заточка) —
        // под панелью персонажа (ХП/ресурс; плавность — быстрый тик).
        col = col.when_some(self.progress_bar(pal), |d, b| d.child(b));

        // M14/F1: «Сменить персонажа»/«Выйти» переехали в меню шапки.

        // M14/F2: окно группы — только при участниках ≥2 (инвайт сам
        // создаёт группу — F5, но до принятия она пустая).
        if self
            .store
            .party
            .as_ref()
            .is_some_and(|p| show_party(&p.members))
        {
            col = col.child(self.party_widget(cx, pal));
        }

        // M14/F7: чат переехал в блок журнала (вкладка «Чат»);
        // история посещений — M25 в правой колонке.
        col
    }

    /// Блок таргета (M14/F2: под описанием локации). M49 (заказчик):
    /// кнопки убраны — показываются баффы/дебаффы цели, моргающие за
    /// 3 с до окончания.
    pub(crate) fn target_block(
        &mut self,
        _cx: &mut Context<'_, Self>,
        pal: &Palette,
        snap: &StateSnapshot,
    ) -> Div {
        let lang = self.lang;
        let Some(target_id) = self.store.target.clone() else {
            return div();
        };
        let Some(entity) = snap
            .location
            .entities
            .iter()
            .find(|e| e.id == target_id)
            .cloned()
        else {
            return div();
        };
        let mut block = div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(pal.panel))
            .border_1()
            .border_color(rgb(pal.border))
            .child(div().font_weight(gpui::FontWeight::BOLD).child(format!(
                "{}: {}",
                t(lang, Key::TargetLabel),
                entity.name
            )));
        if let Some(hp) = entity.hp {
            block = block.child(bar(
                hp.cur as f32 / hp.max.max(1) as f32,
                format!("{}/{}", hp.cur, hp.max),
                pal.danger,
                pal,
            ));
        }
        // M53 (заказчик): прогресс-бар атаки цели перенесён из карточки
        // монстра в блок цели.
        if entity.kind == EntityKind::Monster {
            if let (Some(next), Some(interval)) = (entity.next_attack_at, entity.attack_interval) {
                if interval > 0 {
                    let now = self.now_ms();
                    let frac = if next <= now {
                        1.0
                    } else {
                        1.0 - (next - now) as f32 / interval as f32
                    };
                    block = block.child(bar(frac.clamp(0.0, 1.0), String::new(), pal.accent, pal));
                }
            }
        }
        // M53 (заказчик): фаза босса и подготовка навыка — в блоке цели
        // (в карточке монстра их больше нет).
        if let Some(boss) = &entity.boss {
            block = block.child(
                div()
                    .flex()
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
                block = block.child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(pal.warn))
                        .child(tf(lang, Key::MobCasting, &[("{name}", casting.as_str())])),
                );
                // M53: каст-бар — как бар атаки, на всё время подготовки
                // навыка (`evt/mob/cast.ends_at`).
                if let Some((started, ends)) = self.store.mob_casts.get(&target_id) {
                    let span = (*ends - *started).max(1) as f32;
                    let frac = ((self.now_ms() - *started) as f32 / span).clamp(0.0, 1.0);
                    block = block.child(bar(frac, String::new(), pal.warn, pal));
                }
            }
        }
        if let Some(status) = self.target_status(&entity, lang, pal) {
            block = block.child(status);
        }
        block
    }

    // ── центр: локация, выходы, сущности ──────────────────────────────────

    pub(crate) fn location_block(&mut self, pal: &Palette, loc: &LocationSnapshot) -> Div {
        // M25: без названия и флагов (заказчик): описание, дивидер
        // Ely и сразу лог — приклеен к низу описания.
        let mut col = div().flex().flex_col();
        col = col.child(
            div()
                .id("location_text")
                // M25 (заказчик): журнал ровно под текстом описания —
                // бокс по содержимому (без пустоты фиксированных 110px);
                // сверх max_h — прокрутка.
                .max_h(px(200.0))
                .overflow_y_scroll()
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_MD))
                        .text_color(rgb(pal.text))
                        .child(loc.text.clone()),
                ),
        );
        // M50 (заказчик): в режиме «Журнал в чате» мир-лог живёт
        // первой вкладкой блока чата — в центре его нет, пока блок
        // чата развёрнут (свёрнутый чат лог не показал бы вовсе).
        if self.config.journal_in_chat && !self.config.chat_collapsed {
            return col;
        }
        col = col.child(Divider::horizontal());
        col.child(self.location_log(pal))
    }

    /// Тосты мира (world_error/notice) — как в egui-панели локации.
    pub(crate) fn notice_line(&self, pal: &Palette) -> Option<Div> {
        if let Some(err) = &self.store.world_error {
            return Some(div().text_color(rgb(pal.danger)).child(err.clone()));
        }
        if let Some(notice) = &self.store.notice {
            return Some(div().text_color(rgb(pal.warn)).child(notice.clone()));
        }
        None
    }

    pub(crate) fn exits_row(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        loc: &LocationSnapshot,
    ) -> Div {
        let lang = self.lang;
        // M25: вид по образцу заказчика — заголовок, разделитель
        // «---» и вертикальный список; стрелка — направление выхода
        // ИЗ локации (`dir`).
        let mut col = div().flex().flex_col().gap_1().child(
            div()
                .font_weight(gpui::FontWeight::BOLD)
                .child(format!("{}:", t(lang, Key::ExitsLabel))),
        );
        col = col.child(Divider::horizontal());
        if loc.exits.is_empty() {
            col = col.child(
                div()
                    .text_color(rgb(pal.muted))
                    .child(t(lang, Key::NoExits)),
            );
        }
        for exit in &loc.exits {
            let id = exit.id.clone();
            let arrow = match exit.dir.as_deref() {
                Some(domain::DIR_NORTH) => "↑",
                Some(domain::DIR_SOUTH) => "↓",
                Some(domain::DIR_EAST) => "→",
                Some(domain::DIR_WEST) => "←",
                _ => "",
            };
            let label = if arrow.is_empty() {
                exit.label.clone()
            } else {
                format!("{} {arrow}", exit.label)
            };
            col = col.child(btn(cx, label, pal.panel, pal.accent, Click::MoveExit(id)));
        }
        col
    }

    pub(crate) fn entities_block(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        loc: &LocationSnapshot,
    ) -> Div {
        let safe = loc.flags.iter().any(|f| f == "safe");
        let mut block = div().flex().flex_col().gap_1();
        for (title, kind) in [
            (Key::PlayersLabel, EntityKind::Player),
            (Key::MonstersLabel, EntityKind::Monster),
            (Key::NpcsLabel, EntityKind::Npc),
            (Key::CorpsesLabel, EntityKind::Corpse),
            // M20/F20b: объекты-ресурсы и предметы на земле.
            (Key::ResourcesLabel, EntityKind::Resource),
            (Key::ObjectsLabel, EntityKind::Object),
            // M20/F20c: контейнеры (сундуки) — лут осмотром.
            (Key::ContainersLabel, EntityKind::Container),
        ] {
            let group: Vec<Entity> = loc
                .entities
                .iter()
                // M47: соседние локации — отдельным разделом «Вдали».
                .filter(|e| e.kind == kind && !is_nearby(e))
                .cloned()
                .collect();
            if group.is_empty() {
                continue;
            }
            block = block.child(
                div()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_size(px(crate::ui_tokens::FONT_MD))
                    .child(t(self.lang, title)),
            );
            for entity in group {
                block = block.child(self.entity_row(cx, pal, entity, safe, false));
            }
        }
        block
    }

    /// M47 (заказчик): раздел «Вдали» — сущности соседних локаций,
    /// сгруппированные по локации; группы сворачиваются. M49: раздел
    /// вынесен в центральную колонку вверх (между блоком цели и
    /// группами «Игроки/Монстры/НПС»), фильтры «только живые»/«скрыть
    /// NPC» — настройки, группы свёрнуты по умолчанию; цель берётся
    /// только с дальнобойным оружием.
    pub(crate) fn afar_block(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        loc: &LocationSnapshot,
        safe: bool,
    ) -> Option<AnyElement> {
        let mut groups: std::collections::BTreeMap<(String, String), Vec<Entity>> =
            std::collections::BTreeMap::new();
        let only_living = self.config.afar_only_living;
        let show_npcs = self.config.afar_show_npcs;
        for entity in loc.entities.iter().filter(|e| is_nearby(e)) {
            if !afar_visible(entity.kind, only_living, show_npcs) {
                continue;
            }
            groups
                .entry(afar_group(entity))
                .or_default()
                .push(entity.clone());
        }
        if groups.is_empty() {
            return None;
        }
        let mut block = div().flex().flex_col().gap_1();
        block = block.child(
            div()
                .font_weight(gpui::FontWeight::BOLD)
                .text_size(px(crate::ui_tokens::FONT_MD))
                .child(t(self.lang, Key::AfarLabel)),
        );
        for ((label, loc_id), mut entities) in groups {
            entities.sort_by(|a, b| a.name.cmp(&b.name));
            // M49: умолчание — свёрнуто (настройка); применяется к
            // каждой новой локации один раз, дальше — клики игрока.
            if self.afar_seen.insert(loc_id.clone()) && self.config.afar_groups_collapsed {
                self.afar_collapsed.insert(loc_id.clone());
            }
            let collapsed = self.afar_collapsed.contains(&loc_id);
            let marker = if collapsed { "▸" } else { "▾" };
            let key = loc_id.clone();
            let header = div()
                .id(format!("ld2-afar-{}", loc_id))
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .px_2()
                .rounded_sm()
                .cursor_pointer()
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_SM))
                        .text_color(rgb(pal.muted))
                        .child(marker),
                )
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_SM))
                        .text_color(rgb(pal.accent))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(pal.muted))
                        .child(format!("· {}", entities.len())),
                )
                .on_click(cx.listener(move |root, _, _, cx| {
                    if !root.afar_collapsed.remove(&key) {
                        root.afar_collapsed.insert(key.clone());
                    }
                    cx.notify();
                }));
            block = block.child(header);
            if collapsed {
                continue;
            }
            for entity in entities {
                block = block.child(self.entity_row(cx, pal, entity, safe, true));
            }
        }
        // M49: длинный список не выдавливает колонку — прокрутка.
        Some(
            div()
                .id("ld2-afar-scroll")
                .max_h(px(260.0))
                .overflow_y_scroll()
                .child(block)
                .into_any_element(),
        )
    }

    // ── журнал мира (ФР-17) ───────────────────────────────────────────────

    /// M25: лог локации — внутри карточки описания (указание
    /// заказчика); автопрокрутка вниз (M14/F13). M50: при настройке
    /// «Журнал в чате» лог живёт вкладкой блока чата, а не здесь.
    pub(crate) fn location_log(&mut self, pal: &Palette) -> Div {
        let height = self.config.log_height_px.clamp(60.0, 240.0);
        self.log_scroll(pal, Some(height))
    }

    /// M50 (заказчик): прокручиваемый мир-лог без рамки; `height =
    /// None` — на остаток родителя (вкладка «Журнал» блока чата).
    pub(crate) fn log_scroll(&mut self, pal: &Palette, height: Option<f32>) -> Div {
        let len = self.store.log.len();
        // M14/F13: лог всегда промотан вниз — новая строка возвращает
        // вниз; вручную поднять можно до прихода следующей строки.
        if len != self.journal_seen && len > 0 {
            self.journal_scroll.scroll_to_bottom();
        }
        self.journal_seen = len;
        let dark = pal.bg == crate::palette::palette(domain::THEME_DARK).bg;
        // M14/F8: размер шрифта лога из настроек (10…20 px).
        let log_font = self.config.log_font_px;
        // M14/F13: цвета/жирность строк боя — из настроек.
        let damage_color = self.config.log_damage_color.clone();
        let attack_color = self.config.log_attack_color.clone();
        let damage_bold = self.config.log_damage_bold;
        let area = ScrollArea::new("ld2-log-scroll")
            .vertical()
            .track_scroll(&self.journal_scroll)
            .flex_grow_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(self.store.log.iter().map(|entry| {
                        let (color, bold) = match entry.kind {
                            LogKind::CombatIn => {
                                (hex_to_u32(&damage_color).unwrap_or(0xe0_6c_75), damage_bold)
                            }
                            LogKind::CombatOut => {
                                (hex_to_u32(&attack_color).unwrap_or(0x61_af_ef), false)
                            }
                            kind => (log_color(kind, dark), false),
                        };
                        // M17/F30f: **...** — жирные сегменты
                        // (слова заклинания и урон), §8.
                        let text = entry.text.clone();
                        let line = div()
                            .text_size(px(log_font))
                            .text_color(rgb(color))
                            .when(bold, |line| line.font_weight(gpui::FontWeight::BOLD));
                        if text.contains("**") {
                            line.flex()
                                .flex_row()
                                .children(split_bold(&text).into_iter().map(|(seg, is_bold)| {
                                    div()
                                        .when(is_bold, |d| d.font_weight(gpui::FontWeight::BOLD))
                                        .child(seg.to_string())
                                }))
                        } else {
                            line.child(text)
                        }
                    })),
            );

        match height {
            Some(h) => div().flex().flex_col().min_h_0().h(px(h)).child(area),
            // Вкладка чата: лог забирает остаток высоты блока.
            None => div().flex().flex_col().flex_grow_1().min_h_0().child(area),
        }
    }

    /// M25: чат — внизу центра (лог переехал в карточку локации);
    /// высота фиксированная —20 % игрового поля (заказчик).
    pub(crate) fn journal_block(&mut self, cx: &mut Context<'_, Self>, pal: &Palette) -> Div {
        let lang = self.lang;
        // Шапка: заголовок + «свернуть» (заказчик 2026-11-20): чат
        // уходит целиком, открыть — кнопкой в статус-баре (высота 50 %).
        let head = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                div()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(t(lang, Key::ChLabel)),
            )
            .child(
                div()
                    .id("ld2-chat-collapse")
                    .px_1()
                    .cursor_pointer()
                    .tooltip(Tooltip::text(t(lang, Key::ChCollapse)))
                    .child(fa_icon("solid/chevron-down", px(12.0), rgb(pal.muted)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.config.chat_collapsed = true;
                        this.save_config();
                        cx.notify();
                    })),
            );
        // Прозрачный чат (заказчик): без панели и рамки; высота — доля
        // колонки из конфига (30 % исходно, 50 % после разворачивания).
        div()
            .flex()
            .flex_col()
            .gap_1()
            .h(gpui::relative(self.config.chat_height_pct.clamp(0.15, 0.9)))
            .min_h(px(120.0))
            .flex_shrink_0()
            .child(head)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_grow_1()
                    .min_h_0()
                    .child(self.chat_body(cx, pal)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(value: serde_json::Value) -> Entity {
        serde_json::from_value(value).expect("сущность из JSON")
    }

    /// M49 (заказчик): «Вдали» показывает только живых — игроков,
    /// монстров и животных, NPC; предметы, объекты, трупы и ресурсы
    /// скрыты, пока не включён фильтр «все объекты». NPC отключаются
    /// отдельной настройкой.
    #[test]
    fn afar_shows_living_only_and_hides_npcs() {
        use ld2_protocol::types::EntityKind;
        for kind in [EntityKind::Player, EntityKind::Monster, EntityKind::Npc] {
            assert!(afar_visible(kind, true, true), "живое видно: {kind:?}");
        }
        for kind in [
            EntityKind::Object,
            EntityKind::Container,
            EntityKind::Corpse,
            EntityKind::Resource,
        ] {
            assert!(!afar_visible(kind, true, true), "неживое скрыто: {kind:?}");
            assert!(afar_visible(kind, false, true), "все объекты: {kind:?}");
        }
        assert!(!afar_visible(EntityKind::Npc, true, false), "NPC скрыт");
        assert!(
            afar_visible(EntityKind::Monster, true, false),
            "NPC-фильтр не трогает монстров"
        );
    }

    /// M47: сущности соседних локаций (extra.nearby) идут в раздел
    /// «Вдали», а не в обычные группы по типу.
    #[test]
    fn nearby_flag_splits_entities() {
        let own = entity(serde_json::json!({
            "id": "m_1", "kind": "monster", "name": "Волк"
        }));
        let far = entity(serde_json::json!({
            "id": "m_2", "kind": "monster", "name": "Крыса",
            "nearby": true, "location": "l_forest",
            "location_name": "Черный лес"
        }));
        assert!(!is_nearby(&own), "своя локация — обычная группа");
        assert!(is_nearby(&far), "соседняя локация — «Вдали»");
        assert_eq!(
            far.extra.get("location_name").and_then(|v| v.as_str()),
            Some("Черный лес"),
            "группировка по имени локации"
        );
    }

    /// M59 (заказчик): заголовок группы — название выхода, которым
    /// достигается локация; имя локации — запасной вариант.
    #[test]
    fn afar_group_uses_exit_label() {
        let far = entity(serde_json::json!({
            "id": "m_2", "kind": "monster", "name": "Крыса",
            "nearby": true, "location": "l_forest",
            "location_name": "Черный лес", "via_exit": "тропа на юг"
        }));
        assert_eq!(
            afar_group(&far),
            ("тропа на юг".to_string(), "l_forest".to_string())
        );
        let no_exit = entity(serde_json::json!({
            "id": "m_3", "kind": "monster", "name": "Волк",
            "nearby": true, "location": "l_forest",
            "location_name": "Черный лес"
        }));
        assert_eq!(
            afar_group(&no_exit),
            ("Черный лес".to_string(), "l_forest".to_string())
        );
    }
}
