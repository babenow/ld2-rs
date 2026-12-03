//! M43: станции и окно крафта (первый срез — кузнец).
//!
//! Открытие: ПКМ по объекту с `extra.station` → «Использовать». Клиент
//! проверяет изученную профессию и инструмент, затем открывает окно
//! `P`-попапа в режиме крафта и запрашивает `craft.recipes`. Сервер
//! остаётся источником истины для `craft.start`.

use ely::forms::{Choice, NumberInput, SearchInput};
use ely::navigation::Tabs;
use ely::primitives::Tooltip;
use gpui::{div, prelude::*, px, rgb, Context, Div};
use ld2_core::l10n::{t, tf, Key, Lang};
use ld2_core::store::{Act, Screen};
use ld2_protocol::cmd::{CraftCancel, CraftQueue, CraftRecipes, StateResync};
use serde_json::Value;

use crate::palette::Palette;
use crate::root::professions::{level_caption, prof_label, rank_key};

use super::{act_btn, scrollable_tab, Click, Root, SendSlot};

mod craft_qty;

/// M61: доля опыта профессии от начала уровня до следующего.
fn xp_frac(xp: i64, xp_to_next: i64) -> f32 {
    let total = xp + xp_to_next;
    if total > 0 {
        (xp as f32 / total as f32).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// M54 (заказчик): сколько изделий можно создать по материалам —
/// минимум по `have / need`, потолок сервера 99. Чистая функция, чтобы
/// её можно было проверить без `Root`.
fn craftable_by_materials(recipe: &Value, have: impl Fn(Option<&str>, &str) -> i64) -> i64 {
    let mut max = 99i64;
    if let Some(inputs) = recipe["inputs"].as_array() {
        for input in inputs {
            let need = input["qty"].as_i64().unwrap_or(1);
            if need <= 0 {
                continue;
            }
            let have = have(
                input["id"].as_str(),
                input["type"].as_str().unwrap_or_default(),
            );
            max = max.min(have / need);
        }
    }
    max.clamp(0, 99)
}

/// M54c (заказчик): поиск/фильтры окна крафта не отключаются на время
/// создания — иначе список «распахивается» и колонка прыгает. Единственное
/// исключение — рецепт, который создаётся сейчас (к нему относится полоса
/// прогресса), он виден всегда.
#[allow(clippy::too_many_arguments)]
fn craft_recipe_matches(
    recipe: &Value,
    query: &str,
    rank_filter: i64,
    only_favorites: bool,
    only_available: bool,
    favorite: bool,
    materials_ok: bool,
    crafting: bool,
) -> bool {
    if crafting {
        return true;
    }
    if rank_filter > 0 && recipe["rank"].as_i64().unwrap_or(1) != rank_filter {
        return false;
    }
    let name = recipe["name"].as_str().unwrap_or_default().to_lowercase();
    let output = recipe["output"]["name"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase();
    (query.is_empty() || name.contains(query) || output.contains(query))
        && (!only_favorites || favorite)
        && (!only_available || materials_ok)
}

/// M54e (заказчик): результат крафта в правой колонке — с тултипом
/// описания предмета (тот же виджет, что в рюкзаке), если сервер
/// прислал полную карточку в `output.detail`.
fn craft_output_row(
    root: &mut Root,
    pal: &Palette,
    lang: Lang,
    recipe: &Value,
    fallback_name: &str,
) -> gpui::AnyElement {
    let output_name = recipe["output"]["name"]
        .as_str()
        .unwrap_or(fallback_name)
        .to_string();
    let label = div()
        .text_size(px(crate::ui_tokens::FONT_SM))
        .text_color(rgb(pal.accent))
        .child(output_name.clone());
    let Some(detail_obj) = recipe["output"]["detail"].as_object() else {
        return label.into_any_element();
    };
    let detail = Value::Object(detail_obj.clone());
    let rarity = detail["rarity"]
        .as_str()
        .unwrap_or(ld2_core::domain::RARITY_COMMON)
        .to_string();
    let skills = root.skill_names_for(&detail);
    let tip_name = format!(
        "{} · {} · +{}",
        detail["name"].as_str().unwrap_or(&output_name),
        crate::root::sheet::rarity_label(lang, &rarity),
        detail["upgrade"].as_i64().unwrap_or(0)
    );
    let key = recipe["id"].as_str().unwrap_or_default().to_string();
    crate::root::sheet::item_tooltip_trigger(
        format!("ld2-craft-out-tip-{key}"),
        label,
        detail,
        skills,
        root.config.theme.clone(),
        lang,
        rarity,
        tip_name,
        key,
    )
    .into_any_element()
}

/// M54b (заказчик): кнопка действия крафта — при нехватке материалов
/// остаётся на месте, но неактивна (серый текст, без обработчика),
/// вместо скрытия кнопок и строки с причиной.
fn craft_action_btn(
    cx: &mut Context<'_, Root>,
    enabled: bool,
    loading: bool,
    label: impl Into<gpui::SharedString>,
    bg: u32,
    fg: u32,
    f: impl FnOnce(&mut Root, &mut Context<'_, Root>) + 'static,
) -> Div {
    if loading {
        // M71: команда в полёте — кнопка с подписью неактивна.
        super::busy_label(label.into(), bg, fg)
    } else if enabled {
        act_btn(cx, label, bg, fg, f)
    } else {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(bg))
            .text_color(rgb(fg))
            .child(label.into())
    }
}

impl Root {
    /// Открыть/закрыть станционный режим окна `P`.
    pub(super) fn open_station(
        &mut self,
        profession: String,
        station: String,
        tool: Option<String>,
        cx: &mut Context<'_, Self>,
    ) {
        let lang = self.lang;
        let (learned, has_tool) = {
            let Some(snap) = self.store.snapshot.as_ref() else {
                return;
            };
            let learned = snap.char.professions.iter().any(|p| p.id == profession);
            let has_tool = tool.as_deref().is_none_or(|tool| {
                snap.char
                    .inventory
                    .iter()
                    .any(|item| item.item_type == tool || item.def_id.as_deref() == Some(tool))
            });
            (learned, has_tool)
        };
        if !learned {
            self.store.journal_system(t(lang, Key::StationNoProfession));
            cx.notify();
            return;
        }
        if !has_tool {
            self.store.journal_system(t(lang, Key::StationNoTool));
            cx.notify();
            return;
        }
        self.craft_profession = Some(profession.clone());
        self.craft_station = Some(station.clone());
        self.craft_selected = None;
        self.craft_qty = 1;
        self.craft_only_available = false;
        self.craft_only_favorites = false;
        self.craft_collapsed_ranks.clear();
        self.craft_rank_filter = 0;
        if let Some(input) = self.craft_search.as_ref() {
            input.update(cx, |input, cx| input.set_text(String::new(), cx));
        }
        self.store.recipes.clear();
        self.store.recipes_loaded = false;
        self.professions_popup.open = true;
        self.professions_popup.size = (980.0, 660.0);
        self.professions_popup.delta = (0.0, -30.0);
        let cmd = CraftRecipes {
            profession: Some(profession),
            station: Some(station),
        };
        if self.send_or_notice(&cmd, SendSlot::Notice) {
            self.store.on_sheet_sent(Act::Craft);
            self.craft_refresh = true;
        }
        cx.notify();
    }

    /// M43e: после изучения рецепта (свиток/тренер) перезапросить
    /// список рецептов, если окно станции открыто.
    pub(super) fn tick_craft_recipes(&mut self) {
        if self.craft_profession.is_none()
            || self.store.recipes_loaded
            || self.store.pending.is_some()
        {
            return;
        }
        let profession = self.craft_profession.clone();
        let station = self.craft_station.clone();
        let cmd = CraftRecipes {
            profession,
            station,
        };
        self.store.recipes_loaded = true;
        if self.send_or_notice(&cmd, SendSlot::Notice) {
            self.store.on_sheet_sent(Act::Craft);
        }
    }

    /// M43: обновить инвентарь после списания материалов, когда ack свободен.
    pub(super) fn tick_craft_refresh(&mut self) {
        if !self.craft_refresh || self.store.pending.is_some() {
            return;
        }
        self.craft_refresh = false;
        let version = self
            .store
            .snapshot
            .as_ref()
            .map(|snap| snap.state_version)
            .unwrap_or(0);
        let _ = self.try_send(&StateResync {
            last_state_version: version,
        });
    }

    /// M57: нужно ли подтверждение при закрытии окна профессий —
    /// только пока активна очередь крафта в режиме станции.
    pub(super) fn close_station_requires_confirm(queue_active: bool, in_station: bool) -> bool {
        queue_active && in_station
    }

    /// M57: закрытие окна профессий (Esc/скрим/кнопка-переключатель).
    /// Если идёт крафт — сначала предупреждение, очередь отменяется
    /// только после подтверждения (заказчик).
    pub(super) fn close_professions_window(&mut self, cx: &mut Context<'_, Self>) {
        if Self::close_station_requires_confirm(
            self.store.craft_progress.is_some(),
            self.craft_profession.is_some(),
        ) {
            self.station_close_confirm = true;
            cx.notify();
            return;
        }
        self.professions_popup.open = false;
        self.prof_reset_armed = None;
        self.close_craft();
        cx.notify();
    }

    /// Выход из режима станции в карточки профессий.
    pub(super) fn close_craft(&mut self) {
        self.craft_profession = None;
        self.craft_station = None;
        self.craft_selected = None;
        self.craft_qty = 1;
    }

    /// Клики окна крафта.
    pub(super) fn click_craft(&mut self, click: Click, cx: &mut Context<'_, Self>) -> bool {
        match click {
            Click::UseStation {
                profession,
                station,
                tool,
            } => self.open_station(profession, station, tool, cx),
            Click::CraftSelect(id) => {
                if self.store.craft_progress.is_some() {
                    return true;
                }
                self.craft_selected = Some(id);
                self.craft_qty = 1;
                cx.notify();
            }
            Click::CraftQty(delta) => {
                if self.store.craft_progress.is_some() {
                    return true;
                }
                let max = self.craft_max();
                self.craft_qty = craft_qty::clamped(self.craft_qty + delta, max);
                cx.notify();
            }
            Click::CraftStart => {
                if self.store.craft_progress.is_none() {
                    self.send_craft(cx);
                }
            }
            Click::CraftFilter => {
                self.craft_only_available = !self.craft_only_available;
                cx.notify();
            }
            Click::CraftFavFilter => {
                self.craft_only_favorites = !self.craft_only_favorites;
                cx.notify();
            }
            Click::CraftFav(id) => {
                if let Some(pos) = self
                    .config
                    .craft_favorites
                    .iter()
                    .position(|fav| fav == &id)
                {
                    self.config.craft_favorites.remove(pos);
                } else {
                    self.config.craft_favorites.push(id);
                }
                self.save_config();
                cx.notify();
            }
            Click::CraftToggleRank(rank) => {
                if !self.craft_collapsed_ranks.remove(&rank) {
                    self.craft_collapsed_ranks.insert(rank);
                }
                cx.notify();
            }
            Click::CraftAll => {
                if self.store.craft_progress.is_some() {
                    return true;
                }
                let max = self.craft_max();
                if max > 0 {
                    self.craft_qty = max;
                    self.send_craft(cx);
                }
            }
            Click::CraftCancel => {
                let cmd = CraftCancel {};
                if self.send_or_notice(&cmd, SendSlot::Notice) {
                    self.store.on_sheet_sent(Act::Craft);
                }
                cx.notify();
            }
            _ => return false,
        }
        true
    }

    fn selected_recipe(&self) -> Option<Value> {
        let id = self.craft_selected.as_deref()?;
        self.store
            .recipes
            .iter()
            .find(|recipe| recipe["id"].as_str() == Some(id))
            .cloned()
    }

    fn inv_have(&self, def_id: Option<&str>, item_type: &str) -> i64 {
        let Some(snap) = self.store.snapshot.as_ref() else {
            return 0;
        };
        snap.char
            .inventory
            .iter()
            .filter(|item| match def_id {
                Some(id) => item.def_id.as_deref() == Some(id),
                None => item.item_type == item_type,
            })
            .map(|item| item.qty.unwrap_or(1))
            .sum()
    }

    /// M54 (заказчик): сколько изделий по рецепту можно сделать из
    /// текущих материалов (0 — материалов не хватает).
    fn recipe_materials_count(&self, recipe: &Value) -> i64 {
        craftable_by_materials(recipe, |def_id, item_type| self.inv_have(def_id, item_type))
    }

    /// M54: фильтр «Только доступные» — у заказчика это «хватает
    /// материалов», без учёта ранга/уровня/станка/инструмента.
    fn recipe_materials_suffice(&self, recipe: &Value) -> bool {
        self.recipe_materials_count(recipe) > 0
    }

    /// M54: рецепт в избранном (список хранится в `config.toml`).
    fn is_craft_favorite(&self, id: &str) -> bool {
        self.config.craft_favorites.iter().any(|fav| fav == id)
    }

    /// Сколько изделий можно создать по текущим материалам (0 — нельзя).
    fn craft_max(&self) -> i64 {
        let Some(recipe) = self.selected_recipe() else {
            return 0;
        };
        let Some(snap) = self.store.snapshot.as_ref() else {
            return 0;
        };
        let prof_rank = snap
            .char
            .professions
            .iter()
            .find(|p| Some(&p.id) == self.craft_profession.as_ref())
            .map(|p| i64::from(p.rank))
            .unwrap_or(0);
        if recipe["rank"].as_i64().unwrap_or(1) > prof_rank {
            return 0;
        }
        if let Some(station) = recipe["station"].as_str() {
            if self.craft_station.as_deref() != Some(station) {
                return 0;
            }
        }
        if let Some(tool) = recipe["tool"]["type"].as_str() {
            if self.inv_have(None, tool) == 0 {
                return 0;
            }
        }
        self.recipe_materials_count(&recipe)
    }

    fn send_craft(&mut self, cx: &mut Context<'_, Self>) {
        if self.store.craft_progress.is_some() {
            return;
        }
        let Some(recipe_id) = self.craft_selected.clone() else {
            return;
        };
        // TODO: не отправляем больше craft_max (сервер гейтит только 1..=99).
        let max = self.craft_max();
        if max <= 0 {
            return;
        }
        let qty = craft_qty::clamped(self.craft_qty, max);
        let cmd = CraftQueue { recipe_id, qty };
        if self.send_or_notice(&cmd, SendSlot::Notice) {
            self.store.on_sheet_sent(Act::Craft);
        }
        cx.notify();
    }

    /// Тело окна крафта: две колонки + нижний блок количества.
    pub(super) fn craft_body(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        lang: Lang,
    ) -> Div {
        if self.store.screen != Screen::Game {
            return div();
        }
        let Some(profession) = self.craft_profession.clone() else {
            return div();
        };
        let query = self.ti(&self.craft_search).read(cx).text().to_lowercase();
        let rank_filter = self.craft_rank_filter;
        let ranks: Vec<i64> = {
            let set: std::collections::BTreeSet<i64> = self
                .store
                .recipes
                .iter()
                .filter(|recipe| recipe["profession"].as_str() == Some(profession.as_str()))
                .map(|recipe| recipe["rank"].as_i64().unwrap_or(1))
                .collect();
            set.into_iter().collect()
        };
        let mut recipes: Vec<Value> = self
            .store
            .recipes
            .iter()
            .filter(|recipe| recipe["profession"].as_str() == Some(profession.as_str()))
            .filter(|recipe| {
                // M54c (заказчик): во время крафта поиск и фильтры
                // продолжают работать — список не «распахивается»;
                // при этом создаваемый рецепт остаётся видимым.
                let crafting = self
                    .store
                    .craft_progress
                    .as_ref()
                    .is_some_and(|p| recipe["id"].as_str() == Some(p.recipe_id.as_str()));
                let favorite = self.is_craft_favorite(recipe["id"].as_str().unwrap_or_default());
                let materials_ok = self.recipe_materials_suffice(recipe);
                craft_recipe_matches(
                    recipe,
                    &query,
                    rank_filter,
                    self.craft_only_favorites,
                    self.craft_only_available,
                    favorite,
                    materials_ok,
                    crafting,
                )
            })
            .cloned()
            .collect();
        // M43e: внутри ранга — от большего опыта (оранжево-коричневый)
        // к 100 % (зелёный) и меньшему (серый).
        recipes.sort_by(|a, b| {
            a["rank"]
                .as_i64()
                .unwrap_or(1)
                .cmp(&b["rank"].as_i64().unwrap_or(1))
                .then_with(|| {
                    let ma = a["xp"]["multiplier"].as_f64().unwrap_or(1.0);
                    let mb = b["xp"]["multiplier"].as_f64().unwrap_or(1.0);
                    mb.partial_cmp(&ma).unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| {
                    a["name"]
                        .as_str()
                        .unwrap_or_default()
                        .cmp(b["name"].as_str().unwrap_or_default())
                })
        });
        if self.store.craft_progress.is_none()
            && self
                .craft_selected
                .as_deref()
                .is_none_or(|id| !recipes.iter().any(|r| r["id"].as_str() == Some(id)))
        {
            self.craft_selected = recipes
                .first()
                .and_then(|recipe| recipe["id"].as_str().map(str::to_string));
        }

        let mut rank_choices = vec![Choice::new("0", t(lang, Key::QtyAll))];
        rank_choices.extend(
            ranks
                .iter()
                .map(|rank| Choice::new(rank.to_string(), rank.to_string())),
        );
        let this = cx.entity();
        let rank_tabs = Tabs::new(
            "ld2-craft-rank-filter",
            rank_choices,
            self.craft_rank_filter.to_string(),
        )
        .on_change(move |value, _window, acx| {
            let rank = value.parse::<i64>().unwrap_or(0);
            this.update(acx, |root, cx| {
                root.craft_rank_filter = rank;
                cx.notify();
            });
        });

        // M54c (заказчик): левая колонка фиксированной ширины — при
        // старте крафта и смене фильтров она не «прыгает».
        let left = div()
            .flex()
            .flex_col()
            .gap_1()
            .w(px(400.0))
            .flex_shrink_0()
            .min_h_0()
            .child(SearchInput::new(
                "ld2-craft-search",
                self.ti(&self.craft_search),
            ))
            .child(rank_tabs)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(act_btn(
                        cx,
                        t(lang, Key::CraftOnlyAvailable),
                        if self.craft_only_available {
                            pal.accent
                        } else {
                            pal.panel
                        },
                        if self.craft_only_available {
                            pal.accent_text
                        } else {
                            pal.text
                        },
                        |this, cx| {
                            this.on_click(Click::CraftFilter, cx);
                        },
                    ))
                    .child(act_btn(
                        cx,
                        t(lang, Key::CraftFavoritesOnly),
                        if self.craft_only_favorites {
                            pal.accent
                        } else {
                            pal.panel
                        },
                        if self.craft_only_favorites {
                            pal.accent_text
                        } else {
                            pal.text
                        },
                        |this, cx| {
                            this.on_click(Click::CraftFavFilter, cx);
                        },
                    )),
            )
            .child(self.craft_recipe_list(cx, pal, lang, &recipes));
        let right = match self.selected_recipe() {
            Some(recipe) => self.craft_details(cx, pal, lang, &recipe),
            None => div()
                .flex()
                .flex_col()
                .flex_grow_1()
                .p_2()
                .text_color(rgb(pal.muted))
                .child(t(lang, Key::CraftSelectHint)),
        };

        div()
            .flex()
            .flex_row()
            .gap_2()
            .h_full()
            .min_h_0()
            .child(left)
            .child(right)
    }

    /// Левая колонка: группы по рангу + список рецептов.
    fn craft_recipe_list(
        &self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        lang: Lang,
        recipes: &[Value],
    ) -> Div {
        let mut list = div().flex().flex_col().gap_1();
        let mut last_rank = None;
        // M54c: ранг создаваемого рецепта не сворачиваем — строка с
        // полосой прогресса должна оставаться на виду.
        let crafting_rank = self.store.craft_progress.as_ref().and_then(|progress| {
            self.store
                .recipes
                .iter()
                .find(|r| r["id"].as_str() == Some(progress.recipe_id.as_str()))
                .map(|r| r["rank"].as_i64().unwrap_or(1))
        });
        for recipe in recipes {
            let rank = recipe["rank"].as_i64().unwrap_or(1);
            if last_rank != Some(rank) {
                last_rank = Some(rank);
                let collapsed =
                    self.craft_collapsed_ranks.contains(&rank) && crafting_rank != Some(rank);
                let count = recipes
                    .iter()
                    .filter(|r| r["rank"].as_i64().unwrap_or(1) == rank)
                    .count();
                let arrow = if collapsed { "▸" } else { "▾" };
                list = list.child(
                    div()
                        .id(format!("ld2-craft-rank-{rank}"))
                        .flex()
                        .flex_row()
                        .gap_2()
                        .pt_1()
                        .cursor_pointer()
                        .text_size(px(crate::ui_tokens::FONT_SM))
                        .text_color(rgb(pal.muted))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.on_click(Click::CraftToggleRank(rank), cx);
                        }))
                        .child(format!(
                            "{arrow} {}",
                            tf(lang, Key::CraftRank, &[("{n}", &rank.to_string())])
                        ))
                        .child(format!("({count})")),
                );
                if collapsed {
                    continue;
                }
            }
            let id = recipe["id"].as_str().unwrap_or_default().to_string();
            let fav_id = id.clone();
            let favorite = self.is_craft_favorite(&id);
            let can_make = self.recipe_materials_count(recipe);
            let can_make_label = tf(lang, Key::CraftCanMake, &[("{n}", &can_make.to_string())]);
            let selected = self.craft_selected.as_deref() == Some(id.as_str());
            let name = recipe["name"].as_str().unwrap_or(&id).to_string();
            let short_name = Self::ellipsize(&name, 32);
            let output_name = recipe["output"]["name"]
                .as_str()
                .unwrap_or(&name)
                .to_string();
            let level = recipe["required_level"].as_i64().unwrap_or(1);
            let rank = recipe["rank"].as_i64().unwrap_or(1);
            let time = recipe["time_s"].as_i64().unwrap_or(1);
            let xp = recipe["xp"]["effective"]
                .as_i64()
                .or_else(|| recipe["xp"]["profession"].as_i64())
                .unwrap_or(0);
            let xp_mult = recipe["xp"]["multiplier"].as_f64().unwrap_or(1.0);
            let name_color = if xp_mult > 1.0 {
                pal.warn
            } else if xp_mult < 1.0 {
                pal.muted
            } else {
                pal.success
            };
            let xp_label = tf(lang, Key::CraftXp, &[("{n}", &xp.to_string())]);
            let level_label = tf(lang, Key::CraftLevelShort, &[("{n}", &level.to_string())]);
            let time_label = tf(lang, Key::CraftTime, &[("{n}", &time.to_string())]);
            let rank_label = tf(lang, Key::CraftRank, &[("{n}", &rank.to_string())]);
            let level_full = tf(lang, Key::CraftLevel, &[("{n}", &level.to_string())]);
            let success_label = recipe["success_chance"].as_f64().map(|chance| {
                tf(
                    lang,
                    Key::CraftSuccessChance,
                    &[("{pct}", &format!("{:.0}", chance * 100.0))],
                )
            });
            let quality_label = recipe["quality_chance"].as_f64().map(|chance| {
                tf(
                    lang,
                    Key::CraftChance,
                    &[("{pct}", &format!("{:.0}", chance * 100.0))],
                )
            });
            let station = recipe["station_label"].as_str().unwrap_or("—").to_string();
            let station_label = format!("{}: {station}", t(lang, Key::CraftStation));
            let tool_name = recipe["tool"]["name"].as_str().unwrap_or_default();
            let tool_ok = tool_name.is_empty()
                || recipe["tool"]["type"]
                    .as_str()
                    .is_none_or(|tool| self.inv_have(None, tool) > 0);
            let tool_label = (!tool_name.is_empty()).then(|| {
                format!(
                    "{}: {}",
                    t(lang, Key::CraftTool),
                    if tool_ok {
                        tool_name
                    } else {
                        t(lang, Key::CraftNoTool)
                    }
                )
            });
            let materials_label = t(lang, Key::CraftMaterials).to_string();
            let destroy_label = (recipe["destroy_on_fail"].as_bool() == Some(true))
                .then(|| t(lang, Key::CraftDestroy).to_string());
            let materials: Vec<(String, i64, i64)> = recipe["inputs"]
                .as_array()
                .map(|inputs| {
                    inputs
                        .iter()
                        .map(|input| {
                            let need = input["qty"].as_i64().unwrap_or(1);
                            let def_id = input["id"].as_str();
                            let item_type = input["type"].as_str().unwrap_or_default();
                            let have = self.inv_have(def_id, item_type);
                            let name = input["name"].as_str().unwrap_or(item_type).to_string();
                            (name, have, need)
                        })
                        .collect()
                })
                .unwrap_or_default();
            let tip_pal = *pal;
            let tip_name_color = name_color;
            let tip_name = name.clone();
            let tip_output = output_name.clone();
            let tip_meta = format!("{rank_label} · {level_full} · {time_label} · {xp_label}");
            let tip_success_color = if recipe["success_chance"]
                .as_f64()
                .is_some_and(|chance| chance < 0.95)
            {
                tip_pal.danger
            } else {
                tip_pal.muted
            };
            let tip_station = station_label.clone();
            let tip_tool = tool_label.clone();
            let tip_destroy = destroy_label.clone();
            let tip_success = success_label.clone();
            let tip_quality = quality_label.clone();
            let tip_materials_label = materials_label.clone();
            let row = div()
                .id(format!("ld2-craft-recipe-{id}"))
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .bg(rgb(if selected { pal.selection } else { pal.panel }))
                .hover(move |s| s.bg(rgb(pal.selection)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.on_click(Click::CraftSelect(id.clone()), cx);
                }))
                .tooltip(Tooltip::rich(move |_, _| {
                    // M54e (заказчик): тултип рецепта — в цветах темы,
                    // со своей подложкой и рамкой (а не дефолтный).
                    let mut tip = div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w(px(320.0))
                        .p_2()
                        .rounded_md()
                        .bg(rgb(tip_pal.panel))
                        .border_1()
                        .border_color(rgb(tip_pal.border))
                        .text_color(rgb(tip_pal.text))
                        .text_size(px(crate::ui_tokens::FONT_SM));
                    tip = tip.child(
                        div()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(tip_name_color))
                            .child(tip_name.clone()),
                    );
                    tip = tip.child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_SM))
                            .text_color(rgb(tip_pal.accent))
                            .child(tip_output.clone()),
                    );
                    tip = tip.child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_SM))
                            .text_color(rgb(tip_pal.text))
                            .child(tip_meta.clone()),
                    );
                    if let Some(label) = &tip_success {
                        tip = tip.child(
                            div()
                                .text_size(px(crate::ui_tokens::FONT_SM))
                                .text_color(rgb(tip_success_color))
                                .child(label.clone()),
                        );
                    }
                    if let Some(label) = &tip_quality {
                        tip = tip.child(
                            div()
                                .text_size(px(crate::ui_tokens::FONT_SM))
                                .text_color(rgb(tip_pal.success))
                                .child(label.clone()),
                        );
                    }
                    tip = tip.child(
                        div()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(tip_pal.text))
                            .child(tip_materials_label.clone()),
                    );
                    for (name, have, need) in &materials {
                        tip = tip.child(
                            div()
                                .text_size(px(crate::ui_tokens::FONT_SM))
                                .text_color(rgb(if have >= need {
                                    tip_pal.text
                                } else {
                                    tip_pal.danger
                                }))
                                .child(format!("{name}  {have}/{need}")),
                        );
                    }
                    tip = tip.child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_SM))
                            .text_color(rgb(tip_pal.muted))
                            .child(tip_station.clone()),
                    );
                    if let Some(tool) = &tip_tool {
                        tip = tip.child(
                            div()
                                .text_size(px(crate::ui_tokens::FONT_SM))
                                .text_color(rgb(tip_pal.muted))
                                .child(tool.clone()),
                        );
                    }
                    if let Some(label) = &tip_destroy {
                        tip = tip.child(
                            div()
                                .text_size(px(crate::ui_tokens::FONT_SM))
                                .text_color(rgb(tip_pal.danger))
                                .child(label.clone()),
                        );
                    }
                    tip.into_any_element()
                }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .flex_grow_1()
                        .min_w_0()
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .text_color(rgb(name_color))
                                .child(short_name),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_2()
                                .text_size(px(crate::ui_tokens::FONT_XS))
                                .text_color(rgb(pal.muted))
                                .child(xp_label)
                                .child(level_label)
                                .child(time_label)
                                .child(
                                    div()
                                        .text_color(rgb(if can_make > 0 {
                                            pal.success
                                        } else {
                                            pal.muted
                                        }))
                                        .child(can_make_label),
                                ),
                        ),
                )
                // M54d (заказчик): звёздочка избранного — справа, по
                // вертикальному центру строки и крупнее.
                .child(
                    div()
                        .id(format!("ld2-craft-fav-{fav_id}"))
                        .flex()
                        .items_center()
                        .justify_center()
                        .px_1()
                        .text_size(px(22.0))
                        .cursor_pointer()
                        .text_color(rgb(if favorite { pal.warn } else { pal.muted }))
                        .child(if favorite { "★" } else { "☆" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.on_click(Click::CraftFav(fav_id.clone()), cx);
                        })),
                );
            list = list.child(row);
        }
        if recipes.is_empty() {
            list = list.child(
                div()
                    .text_color(rgb(pal.muted))
                    .child(t(lang, Key::NoRecipes)),
            );
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .min_h_0()
            .child(
                div()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(t(lang, Key::RecipesLabel)),
            )
            .child(scrollable_tab(
                "ld2-craft-recipes",
                &self.craft_scroll,
                list,
            ))
    }

    /// Короткая подпись с многоточием: длинные названия не ломают строку.
    fn ellipsize(value: &str, max: usize) -> String {
        if value.chars().count() <= max {
            return value.to_string();
        }
        let mut out: String = value.chars().take(max.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }

    /// Правая колонка: карточка выбранного рецепта; кнопки количества —
    /// в самом низу карточки.
    fn craft_details(
        &mut self,
        cx: &mut Context<'_, Self>,
        pal: &Palette,
        lang: Lang,
        recipe: &Value,
    ) -> Div {
        let mut right = div()
            .flex()
            .flex_col()
            .gap_2()
            .flex_grow_1()
            .min_w(px(0.0))
            .min_h_0()
            .p_2()
            .rounded_md()
            .bg(rgb(pal.panel))
            .border_1()
            .border_color(rgb(pal.border));
        let name = recipe["name"].as_str().unwrap_or_default().to_string();
        let rank = recipe["rank"].as_i64().unwrap_or(1);
        let level = recipe["required_level"].as_i64().unwrap_or(1);
        let time = recipe["time_s"].as_i64().unwrap_or(1);
        let xp = recipe["xp"]["effective"]
            .as_i64()
            .or_else(|| recipe["xp"]["profession"].as_i64())
            .unwrap_or(0);
        let rank_label = tf(lang, Key::CraftRank, &[("{n}", &rank.to_string())]);
        let level_label = tf(lang, Key::CraftLevelShort, &[("{n}", &level.to_string())]);
        let time_label = tf(lang, Key::CraftTime, &[("{n}", &time.to_string())]);
        right = right
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::BOLD)
                            .child(name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(crate::ui_tokens::FONT_SM))
                            .text_color(rgb(pal.muted))
                            .child(format!(
                                "{rank_label} · {level_label} · {time_label} · {xp} XP"
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .items_center()
                    .text_size(px(crate::ui_tokens::FONT_SM))
                    .child(div().text_color(rgb(pal.muted)).child(tf(
                        lang,
                        Key::CraftCanMake,
                        &[("{n}", &self.recipe_materials_count(recipe).to_string())],
                    )))
                    .child(act_btn(
                        cx,
                        t(
                            lang,
                            if self.is_craft_favorite(recipe["id"].as_str().unwrap_or_default()) {
                                Key::CraftFavRemove
                            } else {
                                Key::CraftFavAdd
                            },
                        ),
                        pal.panel,
                        pal.text,
                        {
                            let id = recipe["id"].as_str().unwrap_or_default().to_string();
                            move |this, cx| {
                                this.on_click(Click::CraftFav(id.clone()), cx);
                            }
                        },
                    )),
            )
            .child(craft_output_row(self, pal, lang, recipe, &name));
        if let Some(chance) = recipe["success_chance"].as_f64() {
            right = right.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_SM))
                    .text_color(rgb(if chance >= 0.95 {
                        pal.muted
                    } else {
                        pal.danger
                    }))
                    .child(tf(
                        lang,
                        Key::CraftSuccessChance,
                        &[("{pct}", &format!("{:.0}", chance * 100.0))],
                    )),
            );
        }
        if let Some(chance) = recipe["quality_chance"].as_f64() {
            right = right.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_SM))
                    .text_color(rgb(pal.success))
                    .child(tf(
                        lang,
                        Key::CraftChance,
                        &[("{pct}", &format!("{:.0}", chance * 100.0))],
                    )),
            );
        }
        right = right.child(
            div()
                .font_weight(gpui::FontWeight::BOLD)
                .child(t(lang, Key::CraftMaterials)),
        );
        if let Some(inputs) = recipe["inputs"].as_array() {
            for input in inputs {
                let need = input["qty"].as_i64().unwrap_or(1);
                let def_id = input["id"].as_str();
                let item_type = input["type"].as_str().unwrap_or_default();
                let have = self.inv_have(def_id, item_type);
                let name = input["name"].as_str().unwrap_or(item_type).to_string();
                right = right.child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .text_size(px(crate::ui_tokens::FONT_SM))
                        .text_color(rgb(if have >= need { pal.text } else { pal.danger }))
                        .child(name)
                        .child(format!("{have}/{need}")),
                );
            }
        }
        let station_ok = recipe["station"]
            .as_str()
            .is_none_or(|station| self.craft_station.as_deref() == Some(station));
        let tool = recipe["tool"]["type"].as_str().unwrap_or_default();
        let tool_ok = tool.is_empty() || self.inv_have(None, tool) > 0;
        // M43e: показываем имя инструмента из контента, а не `item_type`
        // (`hammer` → «Кузнечный молот»).
        let tool_label = recipe["tool"]["name"].as_str().unwrap_or(tool);
        right = right
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .text_size(px(crate::ui_tokens::FONT_SM))
                    .text_color(rgb(pal.muted))
                    .child(format!(
                        "{}: {}",
                        t(lang, Key::CraftStation),
                        if station_ok {
                            recipe["station_label"].as_str().unwrap_or("—")
                        } else {
                            "—"
                        }
                    ))
                    .child(format!(
                        "{}: {}",
                        t(lang, Key::CraftTool),
                        if tool_ok {
                            tool_label
                        } else {
                            t(lang, Key::CraftNoTool)
                        }
                    )),
            )
            .child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_SM))
                    .text_color(rgb(pal.muted))
                    .child(tf(lang, Key::CraftTime, &[("{n}", &time.to_string())])),
            );
        if recipe["destroy_on_fail"].as_bool() == Some(true) {
            right = right.child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_SM))
                    .text_color(rgb(pal.danger))
                    .child(t(lang, Key::CraftDestroy)),
            );
        }
        // «Создать все» / количество / «Создать» — внизу карточки.
        right = right.child(div().flex_grow_1().min_h_0());
        right = right.child(self.craft_bottom(cx, pal, lang));
        right
    }

    /// M43: полоса текущего крафта (окно и HUD).
    pub(super) fn craft_progress_bar(&self, pal: &Palette, lang: Lang) -> Option<Div> {
        let progress = self.store.craft_progress.as_ref()?;
        let now = self.now_ms();
        let frac = (now - progress.started_ms) as f32
            / (progress.finishes_ms - progress.started_ms).max(1) as f32;
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .items_center()
                .child(
                    div()
                        .w(px(280.0))
                        .h(px(10.0))
                        .rounded_md()
                        .bg(rgb(pal.border))
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(frac.clamp(0.0, 1.0)))
                                .rounded_md()
                                .bg(rgb(if progress.gold { pal.gold } else { pal.accent })),
                        ),
                )
                .child(
                    div()
                        .text_size(px(crate::ui_tokens::FONT_XS))
                        .text_color(rgb(if progress.gold { pal.gold } else { pal.muted }))
                        .child(tf(
                            lang,
                            Key::CraftProgressLabel,
                            &[
                                ("{index}", &progress.index.to_string()),
                                ("{total}", &progress.total.to_string()),
                            ],
                        )),
                ),
        )
    }

    /// Нижний блок на всю ширину окна: «Создать все» слева, поле
    /// количества по центру, «Создать» справа.
    fn craft_bottom(&mut self, cx: &mut Context<'_, Self>, pal: &Palette, lang: Lang) -> Div {
        if let Some(bar) = self.craft_progress_bar(pal, lang) {
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .pt_2()
                .border_t_1()
                .border_color(rgb(pal.border))
                .child(bar)
                .child(div().flex().justify_center().child(act_btn(
                    cx,
                    t(lang, Key::CraftClearQueue),
                    pal.panel,
                    pal.danger,
                    |this, cx| {
                        this.on_click(Click::CraftCancel, cx);
                    },
                )));
        }
        let max = self.craft_max();
        self.craft_qty = craft_qty::clamped(self.craft_qty, max);
        let can = max > 0;
        let mut bottom = div()
            .flex()
            .flex_row()
            .gap_3()
            .items_center()
            .pt_2()
            .border_t_1()
            .border_color(rgb(pal.border));

        // Левая сторона: «Создать все» — при нехватке материалов
        // остаётся на месте, но неактивна (M54b, заказчик).
        let mut left = div().flex_grow_1().flex().justify_start();
        let craft_busy = self.store.is_pending(Act::Craft);
        left = left.child(craft_action_btn(
            cx,
            can,
            craft_busy,
            t(lang, Key::CraftCreateAll),
            if can { pal.accent } else { pal.panel },
            if can { pal.accent_text } else { pal.muted },
            |this, cx| {
                this.on_click(Click::CraftAll, cx);
            },
        ));
        bottom = bottom.child(left);

        // Центр: − [поле количества] +.
        let this = cx.entity();
        let qty = self.craft_qty;
        let qty_box = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(act_btn(cx, "−", pal.panel, pal.text, |this, cx| {
                this.on_click(Click::CraftQty(-1), cx);
            }))
            .child(
                div().w(px(140.0)).child(
                    NumberInput::new("ld2-craft-qty", qty as f64)
                        .precision(0)
                        .step(1.0)
                        // Ely: ввод оседает в 1..=max — поле переписывается
                        // осевшим значением при выходе из поля (blur/Enter).
                        .range(1.0, if can { max as f64 } else { 1.0 })
                        .on_change(move |value, _window, acx| {
                            this.update(acx, |root, cx| {
                                let max = root.craft_max();
                                root.craft_qty = craft_qty::clamped(value.round() as i64, max);
                                cx.notify();
                            });
                        }),
                ),
            )
            .child(act_btn(cx, "+", pal.panel, pal.text, |this, cx| {
                this.on_click(Click::CraftQty(1), cx);
            }))
            .child(
                div()
                    .text_size(px(crate::ui_tokens::FONT_XS))
                    .text_color(rgb(pal.muted))
                    .child(if can {
                        format!("{} {max}", t(lang, Key::MaxLabel))
                    } else {
                        String::new()
                    }),
            );
        bottom = bottom.child(qty_box);

        // Правая сторона: «Создать» — при нехватке материалов неактивна,
        // строку с причиной не показываем (M54b, заказчик).
        let mut right = div().flex_grow_1().flex().justify_end();
        right = right.child(craft_action_btn(
            cx,
            can,
            craft_busy,
            t(lang, Key::CraftCreate),
            if can { pal.success } else { pal.panel },
            if can { pal.accent_text } else { pal.muted },
            |this, cx| {
                this.on_click(Click::CraftStart, cx);
            },
        ));
        bottom.child(right)
    }

    /// Заголовок окна станции (профессия) или карточек.
    /// M54f (заказчик): в заголовке — ранг и текущий уровень
    /// профессии («Ювелир · Новичок · Уровень 12/50»).
    /// M61 (заказчик): опыт профессии — в статус-баре окна профессии:
    /// ранг и уровень, опыт с начала уровня, полоса, остаток до конца.
    pub(super) fn craft_status_bar(&mut self, pal: &Palette) -> Option<Div> {
        let lang = self.lang;
        let profs = &self.store.snapshot.as_ref()?.char.professions;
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
                .justify_center()
                .gap_2()
                .w_full()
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
                        .w(px(180.0))
                        .h(px(8.0))
                        .rounded_md()
                        .bg(rgb(pal.border))
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(xp_frac(active.xp, active.xp_to_next)))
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

    pub(super) fn craft_title(&self, lang: Lang) -> Option<String> {
        let id = self.craft_profession.as_deref()?;
        let label = super::professions::prof_label(lang, id);
        let Some(prof) = self
            .store
            .snapshot
            .as_ref()
            .and_then(|snap| snap.char.professions.iter().find(|p| p.id == id))
        else {
            return Some(label);
        };
        let span = prof
            .extra
            .get("rank_span")
            .and_then(|v| v.as_u64())
            .unwrap_or(50) as u32;
        Some(super::professions::prof_window_title(
            lang, &label, prof.rank, prof.level, span,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{craft_recipe_matches, craftable_by_materials, xp_frac};
    use serde_json::json;
    use std::collections::HashMap;

    /// M61 (заказчик): полоса опыта профессии — от начала уровня до
    /// следующего; пустой опыт (0/0) показывается заполненной.
    #[test]
    fn xp_frac_covers_level_progress_and_empty_case() {
        assert!((xp_frac(30, 70) - 0.3).abs() < f32::EPSILON);
        assert!((xp_frac(0, 100) - 0.0).abs() < f32::EPSILON);
        assert!((xp_frac(100, 0) - 1.0).abs() < f32::EPSILON);
        assert!((xp_frac(0, 0) - 1.0).abs() < f32::EPSILON);
    }

    /// M54 (заказчик): число изделий по рецепту — минимум `have / need`
    /// по всем материалам, потолок 99 (лимит сервера).
    #[test]
    fn craft_count_by_materials_takes_minimum_and_caps() {
        let recipe = json!({"inputs": [
            {"id": "ore_copper", "qty": 2},
            {"type": "herb", "qty": 3},
        ]});
        let mut have: HashMap<&str, i64> = HashMap::new();
        have.insert("ore_copper", 9);
        have.insert("herb", 9);
        let count = craftable_by_materials(&recipe, |def_id, item_type| {
            *have.get(def_id.unwrap_or(item_type)).unwrap_or(&0)
        });
        assert_eq!(count, 3, "ore 9/2=4, herb 9/3=3 → минимум 3");

        let scarce = json!({"inputs": [{"id": "ore_copper", "qty": 10}]});
        let zero = craftable_by_materials(&scarce, |def_id, _| {
            *have.get(def_id.unwrap_or_default()).unwrap_or(&0)
        });
        assert_eq!(zero, 0, "9 из 10 не хватает на изделие");

        let free = json!({"inputs": []});
        assert_eq!(craftable_by_materials(&free, |_, _| 0), 99);
    }

    /// M54c (заказчик): фильтры не гаснут на время крафта — список
    /// остаётся прежним; видимым принудительно остаётся только
    /// создаваемый рецепт (у него полоса прогресса).
    #[test]
    fn craft_filters_keep_crafting_recipe_visible() {
        let recipe = json!({
            "id": "rec_x",
            "name": "Гранёный циркон",
            "rank": 2,
            "output": {"name": "Гранёный циркон"},
        });
        // Во время крафта рецепт виден даже при несовпадении поиска,
        // ранга и фильтров.
        assert!(craft_recipe_matches(
            &recipe,
            "нет такого",
            1,
            true,
            true,
            false,
            false,
            true
        ));
        // Без крафта — обычные правила: поиск и ранг.
        assert!(!craft_recipe_matches(
            &recipe,
            "нет такого",
            0,
            false,
            false,
            false,
            false,
            false
        ));
        assert!(!craft_recipe_matches(
            &recipe, "", 1, false, false, false, false, false
        ));
        assert!(craft_recipe_matches(
            &recipe,
            "циркон",
            2,
            false,
            false,
            false,
            false,
            false
        ));
        // «Избранное» и «только доступные» учитываются.
        assert!(!craft_recipe_matches(
            &recipe, "", 0, true, false, false, true, false
        ));
        assert!(craft_recipe_matches(
            &recipe, "", 0, true, false, true, false, false
        ));
        assert!(!craft_recipe_matches(
            &recipe, "", 0, false, true, false, false, false
        ));
        assert!(craft_recipe_matches(
            &recipe, "", 0, false, true, false, true, false
        ));
    }
    /// M57: подтверждение требуется только при активной очереди
    /// и только в режиме станции.
    #[test]
    fn close_station_requires_confirm_only_with_active_queue() {
        use crate::root::Root;
        assert!(Root::close_station_requires_confirm(true, true));
        assert!(!Root::close_station_requires_confirm(false, true));
        assert!(!Root::close_station_requires_confirm(true, false));
    }
}
