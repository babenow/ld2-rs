//! Сид мобов, вход в локацию и респавны (D26/M20).

use super::*;

const DEFAULT_RESOURCE_RESPAWN: (i64, i64) = (60, 120);
const DEFAULT_RESOURCE_MAX: i64 = 1;
const RESOURCE_MIN_RANK: i64 = 1;
const RESOURCE_MAX_RANK: i64 = 30;
const DEFAULT_DIFFICULTY: i64 = 1;
const MIN_DIFFICULTY: i64 = 1;
const MAX_DIFFICULTY: i64 = 10;
const DEFAULT_DROP_CHANCE: f64 = 1.0;
const MIN_DROP_CHANCE: f64 = 0.0;
const DEFAULT_DAMAGE: i64 = 4;
const ARMOR_PER_DIFFICULTY: i64 = 2;
const DODGE_BASE: i64 = 3;
const STAT_CHANCE_MAX: i64 = 60;
const RESIST_PER_DIFFICULTY: i64 = 2;
const RESIST_MAX: i64 = 80;
const BASE_ACCURACY: i64 = 75;
const ACCURACY_PER_DIFFICULTY: i64 = 2;
const ACCURACY_MAX: i64 = 99;
const MAX_SUMMONED: i64 = 8;
const SUMMON_ATTACK_DELAY_MS: i64 = 500;

/// M38: разбор таблицы бонусных самоцветов жилы из `extra.gems`.
fn parse_gem_table(g: &serde_json::Map<String, serde_json::Value>) -> GemTable {
    let ids = |key: &str| {
        g.get(key)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    GemTable {
        chance: g
            .get("chance")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            .clamp(0.0, 1.0),
        chance_mult: g
            .get("chance_mult")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0)
            .max(0.0),
        mixed_share: g
            .get("mixed_share")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.1)
            .clamp(0.0, 1.0),
        mixed: ids("mixed"),
        pure: ids("pure"),
    }
}

impl World {
    /// Загрузить живых мобов из сида (вызывается после content-сида).
    /// `default_respawn` — дефолтный диапазон `[world]` для мобов
    /// без `respawn` в контенте (M20, решение 5).
    pub fn seed_mobs(
        &mut self,
        rows: &[(String, serde_json::Value)],
        default_respawn: Option<(i64, i64)>,
    ) {
        for (location_id, entities) in rows {
            let entities: Vec<Entity> =
                serde_json::from_value(entities.clone()).unwrap_or_default();
            for e in entities {
                let extra = &e.extra;
                // M20: `respawn {min_s,max_s}` у любой сущности
                // (мобам — дефолт [world]); отрицательные → 0,
                // min/max приводятся к порядку.
                let mut respawn = extra
                    .get("respawn")
                    .and_then(|v| v.as_object())
                    .and_then(|o| {
                        let min = o.get("min_s")?.as_i64()?.max(0);
                        let max = o.get("max_s")?.as_i64()?.max(0);
                        Some(if min <= max { (min, max) } else { (max, min) })
                    });
                if respawn.is_none() && e.kind == EntityKind::Monster {
                    respawn = default_respawn;
                }
                if let Some(range) = respawn {
                    self.entity_respawn.insert(e.id.clone(), range);
                }
                // M20/F20b: объект-ресурс — параметры из extra.
                if e.kind == EntityKind::Resource {
                    if let Some(def_id) = extra.get("resource").and_then(|v| v.as_str()) {
                        let max = extra
                            .get("max")
                            .and_then(|v| v.as_i64())
                            .unwrap_or(DEFAULT_RESOURCE_MAX)
                            .max(DEFAULT_RESOURCE_MAX);
                        self.resources.insert(
                            e.id.clone(),
                            ResourceNode {
                                id: e.id.clone(),
                                location_id: location_id.clone(),
                                name: e.name.clone(),
                                def_id: def_id.to_string(),
                                max,
                                current: max,
                                respawn: respawn.unwrap_or(DEFAULT_RESOURCE_RESPAWN),
                                despawn_when_empty: extra
                                    .get("despawn_when_empty")
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or(false),
                                hidden: false,
                                profession: extra
                                    .get("profession")
                                    .and_then(|v| v.as_str())
                                    .map(String::from),
                                min_rank: extra
                                    .get("min_rank")
                                    .and_then(|v| v.as_i64())
                                    .unwrap_or(RESOURCE_MIN_RANK)
                                    .clamp(RESOURCE_MIN_RANK, RESOURCE_MAX_RANK)
                                    as i32,
                                tool: extra.get("tool").and_then(|v| v.as_str()).map(String::from),
                                required_level: extra
                                    .get("required_level")
                                    .and_then(|v| v.as_i64())
                                    .unwrap_or(1)
                                    .clamp(1, 100)
                                    as u32,
                                gems: extra
                                    .get("gems")
                                    .and_then(|v| v.as_object())
                                    .map(parse_gem_table),
                            },
                        );
                    }
                    continue;
                }
                if e.kind != EntityKind::Monster {
                    continue;
                }
                let difficulty = extra
                    .get("difficulty")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(DEFAULT_DIFFICULTY)
                    .clamp(MIN_DIFFICULTY, MAX_DIFFICULTY);
                // M20: drops — строки (шанс1.0) или объекты
                // {def_id|id, chance 0..1} (таблица лута).
                let drops: Vec<DropEntry> = extra
                    .get("drops")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| {
                                if let Some(def_id) = v.as_str() {
                                    return Some(DropEntry {
                                        def_id: def_id.to_string(),
                                        chance: 1.0,
                                    });
                                }
                                let obj = v.as_object()?;
                                let def_id = obj
                                    .get("def_id")
                                    .or_else(|| obj.get("id"))
                                    .and_then(|x| x.as_str())?;
                                let chance = obj
                                    .get("chance")
                                    .and_then(|x| x.as_f64())
                                    .unwrap_or(DEFAULT_DROP_CHANCE)
                                    .clamp(MIN_DROP_CHANCE, DEFAULT_DROP_CHANCE);
                                Some(DropEntry {
                                    def_id: def_id.to_string(),
                                    chance,
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let damage = extra
                    .get("damage")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(DEFAULT_DAMAGE);
                // M32: боевые статы — объект `combat` или плоские поля;
                // дефолты от сложности: старый контент играет без правок.
                let combat = extra.get("combat").and_then(|v| v.as_object());
                let stat = |key: &str, default: i64| {
                    combat
                        .and_then(|c| c.get(key))
                        .or_else(|| extra.get(key))
                        .and_then(|v| v.as_i64())
                        .unwrap_or(default)
                };
                let armor = stat("armor", difficulty * ARMOR_PER_DIFFICULTY).max(0);
                let dodge = stat("dodge", DODGE_BASE + difficulty).clamp(0, STAT_CHANCE_MAX);
                let parry = stat("parry", difficulty).clamp(0, STAT_CHANCE_MAX);
                let resist =
                    stat("resist", difficulty * RESIST_PER_DIFFICULTY).clamp(0, RESIST_MAX);
                let accuracy = stat(
                    "accuracy",
                    BASE_ACCURACY + difficulty * ACCURACY_PER_DIFFICULTY,
                )
                .clamp(1, ACCURACY_MAX);
                // M45: дальняя (магическая) атака моба — `combat.ranged`.
                let ranged = combat
                    .and_then(|c| c.get("ranged"))
                    .or_else(|| extra.get("ranged"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let hp_start = e.hp.map(|hp| hp.cur).unwrap_or(1);
                // M48: категория монстра (`category`: humanoid/animal/…),
                // пусто — старый контент без категории.
                let category = extra
                    .get("category")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                // M63: текстовое описание — окно «Описание».
                let description = extra
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let mob = LiveMob {
                    id: e.id.clone(),
                    location_id: location_id.clone(),
                    name: e.name.clone(),
                    hp: hp_start,
                    hp_max: e.hp.map(|hp| hp.max).unwrap_or(1),
                    difficulty,
                    category,
                    description,
                    drops,
                    tags: e.tags.clone().unwrap_or_default(),
                    aggro: e.aggro.unwrap_or(false),
                    damage,
                    armor,
                    dodge,
                    parry,
                    resist,
                    accuracy,
                    next_attack_at: 0,
                    stun_until: 0,
                    root_until: 0,
                    bleed_dps: 0,
                    bleed_until: 0,
                    bleed_next_at: 0,
                    bleed_src: None,
                    burn_dps: 0,
                    burn_until: 0,
                    burn_next_at: 0,
                    burn_period: 0,
                    burn_src: None,
                    respawn,
                    hp_start,
                    harvest: extra.get("harvest").and_then(|v| v.as_object()).cloned(),
                    bonus_loot: Vec::new(),
                    // M25: босс — конфиг фаз/навыков из контента
                    // (`boss_ai`: ключ `boss` занят display-полем Entity).
                    boss: extra
                        .get("boss_ai")
                        .and_then(|v| serde_json::from_value::<BossConfig>(v.clone()).ok())
                        .map(BossRuntime::new),
                    attack_interval: 0,
                    attack_speed: extra
                        .get("attack_speed")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0),
                    target: None,
                    ranged,
                };
                // M20: шаблон сида — источник данных при респавне.
                self.mob_seed.insert(e.id.clone(), mob.clone());
                self.mobs.insert(e.id.clone(), mob);
            }
        }
    }
    /// M63: таблица лута и материалы разделки — в снапшот моба
    /// (`extra.loot` / `extra.skin`) для окна «Описание». Шансы
    /// группируются по предмету: для повторов — «хотя бы один»,
    /// `1 − ∏(1 − p)`; клиент рисует проценты.
    fn fill_mob_info(&self, entity: &mut Entity, mob: &LiveMob) {
        if !mob.drops.is_empty() {
            let mut order: Vec<(String, f64)> = Vec::new();
            for drop in &mob.drops {
                let p = drop.chance.clamp(0.0, 1.0);
                match order.iter_mut().find(|(id, _)| *id == drop.def_id) {
                    Some((_, q)) => *q = 1.0 - (1.0 - *q) * (1.0 - p),
                    None => order.push((drop.def_id.clone(), p)),
                }
            }
            let rows: Vec<serde_json::Value> = order
                .iter()
                .map(|(def_id, chance)| {
                    serde_json::json!({"name": self.item_name(def_id), "chance": chance})
                })
                .collect();
            entity
                .extra
                .insert("loot".into(), serde_json::Value::Array(rows));
        }
        let Some(harvest) = &mob.harvest else {
            return;
        };
        if harvest.get("skin").and_then(|v| v.as_bool()) != Some(true) {
            return;
        }
        let level = harvest.get("level").and_then(|v| v.as_i64()).unwrap_or(1);
        // Базовая добыча — шкура либо обрезки (зависит от ранга
        // профессии), поэтому конкретного предмета/шанса нет.
        let mut materials = vec![serde_json::json!({
            "name": "Шкура или обрезки",
            "chance": serde_json::Value::Null,
        })];
        let mut extras: Vec<(String, f64)> = Vec::new();
        for row in harvest
            .get("skin_extra")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            let Some(def_id) = row.get("def_id").and_then(|v| v.as_str()) else {
                continue;
            };
            let p = row.get("chance").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let p = p.clamp(0.0, 1.0);
            match extras.iter_mut().find(|(id, _)| id == def_id) {
                Some((_, q)) => *q = 1.0 - (1.0 - *q) * (1.0 - p),
                None => extras.push((def_id.to_string(), p)),
            }
        }
        for (def_id, chance) in extras {
            materials.push(serde_json::json!({
                "name": self.item_name(&def_id),
                "chance": chance,
            }));
        }
        entity.extra.insert(
            "skin".into(),
            serde_json::json!({"level": level, "materials": materials}),
        );
    }

    /// M37: призыв мобов приёмом босса: клоны шаблона сида с
    /// уникальными id, без респавна и без наследования босса.
    pub fn summon_mobs(
        &mut self,
        template_id: &str,
        count: i64,
        location_id: &str,
        now_ms: i64,
    ) -> Vec<LiveMob> {
        let Some(template) = self.mob_seed.get(template_id).cloned() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for _ in 0..count.clamp(1, MAX_SUMMONED) {
            self.summon_seq += 1;
            let mut mob = template.clone();
            mob.id = format!("{template_id}_summon_{}", self.summon_seq);
            mob.location_id = location_id.to_string();
            mob.hp = mob.hp_start;
            mob.hp_max = template.hp_max;
            mob.next_attack_at = now_ms + SUMMON_ATTACK_DELAY_MS;
            mob.boss = None;
            mob.respawn = None;
            mob.target = None;
            self.mobs.insert(mob.id.clone(), mob.clone());
            out.push(mob);
        }
        out
    }

    /// Мёртвые мобы текущей локации уже не отдаются; снапшот §6 = статика
    /// (кроме мобов — они живут здесь) + живые мобы + динамические трупы.
    pub fn build_location(
        &self,
        mut snapshot: ld2_protocol::types::LocationSnapshot,
    ) -> ld2_protocol::types::LocationSnapshot {
        use ld2_protocol::types::EntityKind::*;
        // Мобы и ресурсы живут в мире (content-строка — только сид):
        // снимок не должен дублировать их и показывать убитых/скрытых.
        snapshot
            .entities
            .retain(|e| !matches!(e.kind, Monster | Resource));
        let loc_id = snapshot.id.clone();
        let now = crate::time::now_ms();
        // M47: активные эффекты моба — значки с таймером в строке.
        let mark_effects =
            |entity: &mut ld2_protocol::types::Entity,
             effects: Vec<ld2_protocol::evt::EntityEffect>| {
                if !effects.is_empty() {
                    entity.extra.insert(
                        "effects".into(),
                        serde_json::to_value(effects).unwrap_or_default(),
                    );
                }
            };
        let mut mobs: Vec<&LiveMob> = self
            .mobs
            .values()
            .filter(|m| m.location_id == loc_id)
            .collect();
        mobs.sort_by(|a, b| a.id.cmp(&b.id));
        for mob in mobs {
            let mut entity = mob.entity();
            mark_effects(&mut entity, self.mob_effects(&mob.id, now));
            self.fill_mob_info(&mut entity, mob);
            snapshot.entities.push(entity);
        }
        // M45/M47: соседние сущности — раздел «Вдали» (пометка локации).
        let nearby: Vec<String> = self.neighbors(&loc_id).to_vec();
        let mark = |mut entity: Entity, loc: &str, loc_name: &str| {
            // M59: via_exit — подпись выхода (None сериализуется в null,
            // клиент тогда берёт location_name).
            for (k, v) in [
                ("nearby", serde_json::json!(true)),
                ("location", serde_json::json!(loc)),
                ("location_name", serde_json::json!(loc_name)),
                ("via_exit", serde_json::json!(self.exit_label(&loc_id, loc))),
            ] {
                entity.extra.insert(k.into(), v);
            }
            entity
        };
        for loc in &nearby {
            let loc_name = self.location_name(loc);
            // NPC/объекты/контейнеры контента (статические строки локации).
            for entity in self.static_entities(loc) {
                snapshot.entities.push(mark(entity.clone(), loc, &loc_name));
            }
            for mob in self.mobs_in(loc) {
                let mut entity = mob.entity();
                mark_effects(&mut entity, self.mob_effects(&mob.id, now));
                self.fill_mob_info(&mut entity, mob);
                snapshot.entities.push(mark(entity, loc, &loc_name));
            }
            let mut nodes: Vec<&crate::world::ResourceNode> = self
                .resources
                .values()
                .filter(|r| r.location_id == *loc && !r.hidden)
                .collect();
            nodes.sort_by(|a, b| a.id.cmp(&b.id));
            for node in nodes {
                snapshot.entities.push(mark(node.entity(), loc, &loc_name));
            }
            let mut ground: Vec<&GroundItem> = self
                .ground_items
                .values()
                .filter(|g| g.location_id == *loc)
                .collect();
            ground.sort_by(|a, b| a.id.cmp(&b.id));
            for item in ground {
                snapshot.entities.push(mark(item.entity(), loc, &loc_name));
            }
        }
        let mut corpses: Vec<&LiveCorpse> = self
            .corpses
            .values()
            .filter(|c| c.location_id == loc_id)
            .collect();
        corpses.sort_by(|a, b| a.id.cmp(&b.id));
        for corpse in corpses {
            snapshot.entities.push(corpse.entity());
        }
        // Присутствие игроков: онлайн-персонажи локации — строки
        // `kind: player` (§6). Клиент рисует их в блоке «Игроки»;
        // свой персонаж отфильтровывается в `Session::location_with_world`.
        let mut players: Vec<(&String, &String)> = self
            .char_loc
            .iter()
            .filter(|(id, loc)| loc.as_str() == loc_id && self.conns.contains_key(*id))
            .filter_map(|(id, _)| self.char_names.get(id).map(|name| (id, name)))
            .collect();
        players.sort_by(|a, b| a.1.cmp(b.1).then(a.0.cmp(b.0)));
        for (id, name) in players {
            if snapshot.entities.iter().any(|e| e.id == **id) {
                continue;
            }
            // M49: активные баффы — для карточки цели (баффы/дебаффы).
            let mut extra = ld2_protocol::types::JsonMap::default();
            let buffs = self.char_buffs(id);
            if !buffs.is_empty() {
                if let Ok(value) = serde_json::to_value(&buffs) {
                    extra.insert("buffs".to_string(), value);
                }
            }
            snapshot.entities.push(Entity {
                id: id.clone(),
                kind: EntityKind::Player,
                name: name.clone(),
                hp: None,
                tags: None,
                was_player: None,
                aggro: None,
                boss: None,
                attacking: None,
                next_attack_at: None,
                attack_interval: None,
                extra,
            });
        }
        // M20: предметы, лежащие в локации (выбросы) — как объекты с
        // маркером ground (подбор через `cmd/item.use` по id).
        let mut ground: Vec<&GroundItem> = self
            .ground_items
            .values()
            .filter(|g| g.location_id == loc_id)
            .collect();
        ground.sort_by(|a, b| a.id.cmp(&b.id));
        for item in ground {
            // R-dnd: единый вид снапшота/спавна (extra.item — снапшот
            // предмета для отображения «как в рюкзаке»).
            snapshot.entities.push(item.entity());
        }
        // M20/F20b: ресурсы (скрытые — до респавна не показываются).
        let mut nodes: Vec<&ResourceNode> = self
            .resources
            .values()
            .filter(|r| r.location_id == loc_id && !r.hidden)
            .collect();
        nodes.sort_by(|a, b| a.id.cmp(&b.id));
        for node in nodes {
            snapshot.entities.push(node.entity());
        }
        snapshot
    }
    /// Взять слот лута трупа (`loot:` — общий список, `inner:` —
    /// «Внутри»); `None` — уже взят/нет слота.
    pub fn take_dynamic_slot(
        &mut self,
        corpse_id: &str,
        index: usize,
        inner: bool,
    ) -> Option<String> {
        let corpse = self.corpses.get_mut(corpse_id)?;
        let slot = if inner {
            corpse.inner_loot.get_mut(index)?
        } else {
            corpse.loot.get_mut(index)?
        };
        slot.take()
    }
    /// M20: статический лут сущности взят → возродить через её
    /// `respawn {min_s,max_s}` (нет поля — однократно); повторные
    /// взятия не плодят дубли записи в очереди.
    pub fn schedule_loot_respawn(&mut self, entity_id: &str) {
        let Some((min_s, max_s)) = self.entity_respawn.get(entity_id).copied() else {
            return;
        };
        let pending = self
            .respawn_queue
            .iter()
            .any(|e| e.entity_id == entity_id && matches!(e.kind, RespawnKind::Loot));
        if pending {
            return;
        }
        let at = crate::time::now_epoch() + rand_range(min_s, max_s);
        let location_id = String::new(); // лут-сбросу локация не нужна
        self.respawn_queue.push(RespawnEntry {
            entity_id: entity_id.to_string(),
            location_id,
            kind: RespawnKind::Loot,
            at,
        });
    }
    /// M20: возрождения, срок которых наступил (по возрастанию `at`);
    /// записи извлекаются — применение (возврат моба/сброс лута) за
    /// вызывающим (тик-шаг `respawn_step`).
    pub fn due_respawns(&mut self, now: i64) -> Vec<RespawnEntry> {
        let (mut due, keep): (Vec<_>, Vec<_>) =
            self.respawn_queue.drain(..).partition(|e| now >= e.at);
        self.respawn_queue = keep;
        due.sort_by_key(|e| e.at);
        due
    }
    /// M20: вернуть моба из шаблона сида (стартовый HP) — проводной
    /// вид для `evt/entity/spawn`; `None` — нет шаблона (не должен
    /// случиться: шаблон живёт с сида).
    pub fn respawn_mob(&mut self, entity_id: &str) -> Option<Entity> {
        let mut mob = self.mob_seed.get(entity_id)?.clone();
        mob.hp = mob.hp_start;
        let entity = mob.entity();
        self.mobs.insert(entity_id.to_string(), mob);
        Some(entity)
    }
}
