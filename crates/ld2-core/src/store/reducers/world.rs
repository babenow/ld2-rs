//! Редьюсеры событий мира (RF4d): локация, сущности, опыт/статы/баффы,
//! смерть и повышение уровня. Вынесено из `apply_event` (§7), тела веток
//! перенесены как есть.

use ld2_protocol::names;

use super::super::*;

/// M39: события, которые обслуживает [`AppStore::reduce_world`] —
/// локация, сущности, персонаж и общая строка добычи ресурса.
pub(crate) fn is_world_event(msg_type: &str) -> bool {
    msg_type == names::EVT_LOCATION_CHANGED
        || msg_type == names::EVT_RESOURCE_GATHERED
        || msg_type.starts_with(names::EVT_ENTITY_PREFIX)
        || (msg_type.starts_with(names::EVT_CHAR_PREFIX) && msg_type != names::EVT_CHAR_AFFLICT)
}

impl AppStore {
    /// M91: применить снапшот — поручения в работе (`extra.orders`) и само
    /// состояние (полный вход и дельта).
    pub(crate) fn set_snapshot(&mut self, snap: StateSnapshot) {
        self.orders = snap
            .extra
            .get("orders")
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default();
        self.snapshot = Some(snap);
    }

    /// Диспетчер мировых событий: локация, сущности, персонаж.
    pub(crate) fn reduce_world(
        &mut self,
        msg_type: &str,
        payload: serde_json::Value,
    ) -> Vec<Effect> {
        match msg_type {
            names::EVT_LOCATION_CHANGED => self.reduce_location(payload),
            names::EVT_RESOURCE_GATHERED => self.reduce_resource_gathered(payload),
            m if m.starts_with(names::EVT_ENTITY_PREFIX) => self.reduce_entity(m, payload),
            m if m.starts_with(names::EVT_CHAR_PREFIX) => self.reduce_char(m, payload),
            _ => vec![],
        }
    }

    /// M39: добыча руды — своя строка «Вы добыли руду», чужая —
    /// «{имя} добыл(а) руду» (род из события).
    fn reduce_resource_gathered(&mut self, payload: serde_json::Value) -> Vec<Effect> {
        let Ok(gathered) = serde_json::from_value::<ld2_protocol::evt::ResourceGathered>(payload)
        else {
            return vec![];
        };
        let mine = self
            .snapshot
            .as_ref()
            .is_some_and(|s| s.char.id == gathered.char_id);
        let text = if mine {
            "Вы добыли руду".to_string()
        } else {
            let verb = if gathered.gender == crate::domain::GENDER_FEMALE {
                "добыла"
            } else {
                "добыл"
            };
            format!("{} {verb} руду", gathered.by_name)
        };
        self.push_log(LogKind::Location, text);
        vec![]
    }

    fn reduce_location(&mut self, payload: serde_json::Value) -> Vec<Effect> {
        let Ok(changed) = serde_json::from_value::<LocationChanged>(payload) else {
            return vec![];
        };
        let pvp = changed.location.flags.iter().any(|f| f == "pvp");
        let active: Vec<String> = {
            let now = local_epoch() + self.time_offset;
            self.snapshot
                .as_ref()
                .map(|s| {
                    filter_active_statuses(&s.char.crime.statuses, now)
                        .iter()
                        .map(|s| s.kind.clone())
                        .collect()
                })
                .unwrap_or_default()
        };
        // Смена локации — новый контекст: старые тосты устарели.
        self.notice = None;
        if pvp && !active.is_empty() {
            // ФР-11: предупреждение при входе в PvP-зону со статусом.
            self.notice = Some(format!("⚠ PvP-зона: активны статусы {}", active.join(", ")));
        }
        self.push_visited(&changed.location);
        if let Some(snap) = self.snapshot.as_mut() {
            snap.location = changed.location;
        }
        self.entity_detail = None;
        self.pickup = None;
        self.world_error = None;
        // M29 (заказчик): строка «Вы вошли в …» не нужна — переход и так
        // виден по смене заголовка и событиям соседей.
        vec![]
    }

    fn reduce_entity(&mut self, msg_type: &str, payload: serde_json::Value) -> Vec<Effect> {
        match msg_type {
            names::EVT_ENTITY_SPAWN => {
                let Ok(spawn) = serde_json::from_value::<EntitySpawn>(payload) else {
                    return vec![];
                };
                let mut added = None;
                if let Some(snap) = self.snapshot.as_mut() {
                    // M45: моб соседней локации приходит с пометкой
                    // `nearby` — показываем его в общем списке.
                    let nearby = spawn
                        .entity
                        .extra
                        .get("nearby")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    if (snap.location.id == spawn.location_id || nearby)
                        && !snap
                            .location
                            .entities
                            .iter()
                            .any(|e| e.id == spawn.entity.id)
                    {
                        added = Some((spawn.entity.name.clone(), spawn.text.clone()));
                        snap.location.entities.push(spawn.entity);
                    }
                }
                if let Some((name, text)) = added {
                    // M29 (заказчик): приход соседа — готовая строка
                    // сервера («пришла Сара»); без неё — шаблон.
                    match text.as_deref().filter(|l| !l.is_empty()) {
                        Some(line) => self.push_log(LogKind::Location, line),
                        None => self.push_log(LogKind::System, format!("{name} появляется")),
                    }
                }
                vec![]
            }
            names::EVT_ENTITY_MOVE => {
                let Ok(moved) = serde_json::from_value::<EntityMove>(payload) else {
                    return vec![];
                };
                if let Some(snap) = self.snapshot.as_mut() {
                    if let Some(entity) = snap
                        .location
                        .entities
                        .iter_mut()
                        .find(|e| e.id == moved.entity_id)
                    {
                        if let Some(hp) = moved.patch.get("hp") {
                            if let Ok(hp) = serde_json::from_value::<Hp>(hp.clone()) {
                                entity.hp = Some(hp);
                            }
                        }
                    }
                }
                vec![]
            }
            names::EVT_ENTITY_HP => {
                let Ok(update) = serde_json::from_value::<EntityHp>(payload) else {
                    return vec![];
                };
                if let Some(snap) = self.snapshot.as_mut() {
                    if let Some(entity) = snap
                        .location
                        .entities
                        .iter_mut()
                        .find(|e| e.id == update.entity_id)
                    {
                        entity.hp = Some(update.hp);
                        // M47: баффы/дебаффы с таймером в карточке моба.
                        if let Some(effects) = update.effects {
                            entity.extra.insert(
                                "effects".to_string(),
                                serde_json::to_value(effects).unwrap_or_default(),
                            );
                        }
                    }
                }
                vec![]
            }
            names::EVT_ENTITY_DESPAWN => {
                let Ok(gone) = serde_json::from_value::<EntityDespawn>(payload) else {
                    return vec![];
                };
                let mut name = None;
                let mut qty = 1;
                let mut upgrade = 0;
                if let Some(snap) = self.snapshot.as_mut() {
                    if let Some(idx) = snap
                        .location
                        .entities
                        .iter()
                        .position(|e| e.id == gone.entity_id)
                    {
                        let ent = snap.location.entities.remove(idx);
                        name = Some(ent.name);
                        qty = ent
                            .extra
                            .get("qty")
                            .and_then(|v| v.as_i64())
                            .unwrap_or(1)
                            .max(1);
                        upgrade = ent
                            .extra
                            .get("upgrade")
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0);
                    }
                }
                let upg = if upgrade > 0 {
                    format!(" +{upgrade}")
                } else {
                    String::new()
                };
                // M29 (заказчик): сервер прислал готовую строку ухода
                // игрока («{имя} ушел — {выход}») — она важнее шаблонов.
                // Пишем и когда строки в снапшоте нет (запоздалое событие,
                // сосед ушёл между снапшотами) — журнал не теряет факт.
                if gone.text.as_deref().is_some_and(|l| !l.is_empty()) {
                    self.push_log(LogKind::Location, gone.text.unwrap().to_string());
                } else if let Some(name) = name {
                    // R-dnd (заказчик 2026-11-21): подбор с земли —
                    // своя строка «Вы подняли…», чужая — «{имя}
                    // подобрал(а)…»; без picked_by — TTL «исчезает».
                    match gone.picked_by.as_deref() {
                        Some(by) => {
                            let mine = self.snapshot.as_ref().is_some_and(|s| s.char.name == by);
                            if mine {
                                self.push_log(
                                    LogKind::Loot,
                                    format!("Вы подняли {qty} {name}{upg}"),
                                );
                            } else {
                                let verb = if gone.picked_gender.as_deref() == Some("female") {
                                    "подобрала"
                                } else {
                                    "подобрал"
                                };
                                self.push_log(
                                    LogKind::Loot,
                                    format!("{by} {verb} {qty} {name}{upg}"),
                                );
                            }
                        }
                        None => {
                            self.push_log(LogKind::System, format!("{name} исчезает"));
                        }
                    }
                }
                // ФР-05: авто-сброс цели при исчезновении.
                if self.target.as_deref() == Some(gone.entity_id.as_str()) {
                    self.target = None;
                }
                vec![]
            }
            _ => vec![],
        }
    }

    fn reduce_char(&mut self, msg_type: &str, payload: serde_json::Value) -> Vec<Effect> {
        match msg_type {
            names::EVT_CHAR_LEVEL_UP => {
                // M22: новый уровень — журнал: себе «Вы получили…»,
                // остальным в локации «{имя} получил(а)…».
                let Ok(up) = serde_json::from_value::<ld2_protocol::evt::CharLevelUp>(payload)
                else {
                    return vec![];
                };
                let mine = self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.char.id == up.char_id);
                if mine {
                    // M96: снапшот получает уровень и очки из события
                    // (клиент не ждёт следующего `char.state`).
                    if let Some(snap) = self.snapshot.as_mut() {
                        snap.char.level = Some(up.level);
                        if let Some(points) = up.xp_points {
                            snap.char.xp_points = points;
                        }
                        if let Some(points) = up.talent_points {
                            snap.char.talent_points = points;
                        }
                        if let Some(total) = up.total_xp {
                            snap.char.total_xp = Some(total);
                        }
                        if let Some(next) = up.xp_to_next {
                            snap.char.xp_to_next = Some(next);
                        }
                    }
                    self.push_log(
                        LogKind::Xp,
                        format!("Вы получили новый уровень! Уровень персонажа: {}", up.level),
                    );
                } else {
                    let verb = if up.gender == "female" {
                        "получила"
                    } else {
                        "получил"
                    };
                    self.push_log(LogKind::Xp, format!("{} {} новый уровень!", up.name, verb));
                }
                vec![]
            }
            names::EVT_CHAR_XP => {
                let Ok(xp) = serde_json::from_value::<CharXp>(payload) else {
                    return vec![];
                };
                // M22: опыт персонажа — отдельная строка в журнале.
                if xp.amount > 0 {
                    self.push_log(LogKind::Xp, format!("Опыт +{}", xp.amount));
                }
                // Обновляем лист: навык и остаток очков опыта (ФР-04/M96).
                if let Some(snap) = self.snapshot.as_mut() {
                    if let Some(points) = xp.xp_points_left {
                        snap.char.xp_points = points;
                    }
                    // M98: опыт персонажа за убийство/квест — сразу в шкалу.
                    if let Some(p) = xp.progress {
                        snap.char.level = Some(p.level);
                        snap.char.total_xp = Some(p.total_xp);
                        snap.char.xp_in_level = Some(p.xp_in_level);
                        snap.char.xp_to_next = Some(p.xp_to_next);
                    }
                    if let Some(skill) = snap.char.skills.iter_mut().find(|s| s.id == xp.skill_id) {
                        skill.xp = xp.skill_xp;
                        if let Some(rank) = xp.rank {
                            skill.rank = rank;
                        }
                        if let Some(next) = xp.xp_to_next {
                            skill.xp_to_next = next;
                        }
                    }
                }
                // M52 (заказчик): в журнале — название навыка из
                // контента, а не внутренний id («unarmed» → «Рукопашный бой»).
                let skill_name = self.skill_display_name(&xp.skill_id);
                let text = if xp.amount < 0 {
                    // M18/F44: повышение ранга у тренера — очки пула
                    // списаны (amount отрицательный), шкала обнулена.
                    match xp.rank {
                        Some(rank) => {
                            format!("{skill_name} — ранг {rank}! (−{} очков)", -xp.amount)
                        }
                        None => format!("{skill_name} (−{} очков)", -xp.amount),
                    }
                } else {
                    match xp.rank {
                        Some(rank) => format!("+{} XP → {skill_name} — ранг {rank}!", xp.amount),
                        None => format!("+{} XP → {skill_name}", xp.amount),
                    }
                };
                self.push_log(LogKind::Xp, text);
                vec![]
            }
            names::EVT_CHAR_STATS => {
                // Патч ресурсов/атрибутов (respawn, зелья) — ФР-06/ФР-07.
                let Ok(stats) = serde_json::from_value::<CharStats>(payload) else {
                    return vec![];
                };
                if let Some(snap) = self.snapshot.as_mut() {
                    if let Some(hp) = stats.patch.get("hp") {
                        if let Ok(hp) = serde_json::from_value::<Hp>(hp.clone()) {
                            snap.char.hp = hp;
                        }
                    }
                    if let Some(mp) = stats.patch.get("mp") {
                        if let Ok(mp) = serde_json::from_value::<Hp>(mp.clone()) {
                            snap.char.mp = mp;
                        }
                    }
                    if let Some(attrs) = stats.patch.get("attrs").and_then(|v| v.as_object()) {
                        for (key, value) in attrs {
                            if let Some(n) = value.as_i64() {
                                snap.char.attrs.insert(key.clone(), n);
                            }
                        }
                    }
                }
                vec![]
            }
            names::EVT_CHAR_DEATH => {
                // ФР-06: сводка утраченного — модалка, закрывается подтверждением.
                // M18: в журнал НЕ выводим — утраченное видно в самой
                // модалке (полный список, со скроллом).
                let Ok(death) = serde_json::from_value::<CharDeath>(payload) else {
                    return vec![];
                };
                self.death = Some(death);
                self.target = None;
                vec![Effect::Notify(NotifyKind::Death)]
            }
            names::EVT_CHAR_BUFFS => {
                // M18/F58d (ADR-012 §6): полная замена списка баффов рун.
                let Ok(update) = serde_json::from_value::<ld2_protocol::evt::CharBuffs>(payload)
                else {
                    return vec![];
                };
                if let Some(snap) = self.snapshot.as_mut() {
                    snap.char.buffs = update.buffs.clone();
                }
                if !update.buffs.is_empty() {
                    let titles: Vec<&str> = update.buffs.iter().map(|b| b.title.as_str()).collect();
                    self.push_log(
                        LogKind::System,
                        format!("Бафф: {} ×{}", titles.join(", "), {
                            update.buffs.iter().map(|b| b.stacks).max().unwrap_or(1)
                        }),
                    );
                }
                vec![]
            }
            _ => vec![],
        }
    }

    /// M52 (заказчик): отображаемое имя навыка — название из контента
    /// (в снапшоте §3 есть все навыки, включая невыученные); нет — id.
    fn skill_display_name(&self, id: &str) -> String {
        self.snapshot
            .as_ref()
            .and_then(|snap| snap.char.skills.iter().find(|skill| skill.id == id))
            .and_then(|skill| skill.name.clone())
            .unwrap_or_else(|| id.to_string())
    }
}
