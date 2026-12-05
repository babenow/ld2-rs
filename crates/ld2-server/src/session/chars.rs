//! RF1d: персонажи (ФР-02, §5/§3) — список, создание, выбор и удаление,
//! восстановление последней сессии, сводки для `char.list`/`session.start`
//! и полный лист персонажа (§3).
//!
//! Методы `impl Session` переехали как есть; поля `Session` по-прежнему
//! приватны для модуля сессии.

use ld2_protocol::names;

use std::collections::{BTreeMap, HashMap};

use ld2_protocol::cmd::{CharCreate, CharDelete, CharSelect};
use ld2_protocol::envelope::{Ack, Envelope};
use ld2_protocol::evt::StateSnapshot;
use ld2_protocol::types::{
    CharacterState, CharacterSummary, CrimeState, EquipMap, Hp, ItemBonus, Mp, SkillSnapshot,
};
use ld2_protocol::ErrorCode;
use serde_json::Value;
use tracing::warn;

use super::rules::{item_snapshot, summary_of};
use super::{out_ack, out_event, refresh_char_runes, Out, Session, PROFILES};
use crate::consts::{
    EFFECT_BLIND, EFFECT_SILENCE, EFFECT_STUN, GENDER_FEMALE, GENDER_MALE, ITEM_TYPE_GEM,
    MS_PER_SECOND_F, PROFILE_ARCHER, PROFILE_WARRIOR, SLOT_MAIN_HAND,
};
use crate::db;

const MIN_NAME_CHARS: usize = 2;
const MIN_COOLDOWN_S: f64 = 0.001;

/// M38: бонусы самоцветов из сокетов надетых предметов, сгруппированные
/// по uid предмета (attr/skill/param). Старый формат `stats.attr`+`value`
/// поддерживается наравне с `bonuses`/`stats.param`.
async fn gem_bonuses_for_sockets(
    pool: &sqlx::PgPool,
    equipped_sockets: &[(String, Value)],
) -> BTreeMap<String, Vec<ItemBonus>> {
    let mut out: BTreeMap<String, Vec<ItemBonus>> = BTreeMap::new();
    for (uid, sockets_json) in equipped_sockets {
        let sockets: Vec<Value> = serde_json::from_value(sockets_json.clone()).unwrap_or_default();
        for socket in sockets {
            let Some(gem_id) = socket.get("def_id").and_then(|v| v.as_str()) else {
                continue;
            };
            let Ok(Some(gem)) = db::items::def(pool, gem_id).await else {
                continue;
            };
            if gem.item_type != ITEM_TYPE_GEM {
                continue;
            }
            let mut bonuses = super::rules::content_bonuses(&gem);
            if let (Some(attr), Some(value)) = (
                gem.stats.get("attr").and_then(|v| v.as_str()),
                gem.stats.get("value").and_then(|v| v.as_i64()),
            ) {
                bonuses.push(ItemBonus {
                    kind: "attr".into(),
                    id: attr.to_string(),
                    value,
                    pct: false,
                });
            }
            if !bonuses.is_empty() {
                out.entry(uid.clone()).or_default().extend(bonuses);
            }
        }
    }
    out
}

impl Session {
    pub(super) async fn char_list(&mut self, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let account_id = self.account_id.expect("require_auth выше");
        match db::characters::list(&self.state.pool, account_id).await {
            Ok(rows) => {
                let mut characters = Vec::with_capacity(rows.len());
                for row in &rows {
                    characters.push(self.summary_for(row).await);
                }
                vec![Self::ack_payload(
                    seq,
                    &serde_json::json!({ "characters": characters }),
                )]
            }
            Err(e) => {
                warn!("char.list: {e}");
                vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")]
            }
        }
    }

    pub(super) async fn char_create(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<CharCreate>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let account_id = self.account_id.expect("require_auth выше");
        let pool = &self.state.pool;
        // Лимит слотов — из конфига (D25, DoD M2: конфиг, не код).
        let limit = i64::from(self.state.config.gameplay.char_slot_limit);
        match db::characters::count_alive(pool, account_id).await {
            Ok(count) if count >= limit => {
                return vec![Self::err(
                    seq,
                    ErrorCode::CharLimit,
                    "все слоты персонажей заняты",
                )];
            }
            Ok(_) => {}
            Err(e) => {
                warn!("char.create (лимит): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        }
        if cmd.name.trim().chars().count() < MIN_NAME_CHARS {
            return vec![Self::err(
                seq,
                ErrorCode::NameTaken,
                "имя занято или некорректно",
            )];
        }
        if !PROFILES.contains(&cmd.profile.as_str()) {
            return vec![Self::err(
                seq,
                ErrorCode::BadProfile,
                format!("неизвестный профиль: {}", cmd.profile),
            )];
        }
        // M18/F34: пол — `male`/`female`; старые клиенты не шлют пол →
        // `male` (обратная совместимость §11).
        let gender = match cmd.gender.as_deref() {
            None | Some(GENDER_MALE) => GENDER_MALE,
            Some(GENDER_FEMALE) => GENDER_FEMALE,
            Some(other) => {
                return vec![Self::err(
                    seq,
                    ErrorCode::BadGender,
                    format!("неизвестный пол: {other}"),
                )];
            }
        };
        match db::characters::create(pool, account_id, &cmd.name, &cmd.profile, gender).await {
            Ok(Some(row)) => {
                // M30: стартовые максимумы по формулам
                // (character-params.md §2.1/§1.1) — до ресурса профиля,
                // чтобы ярость/энергия перекрыли ману колонкой.
                let attrs: std::collections::BTreeMap<String, i64> =
                    serde_json::from_value(row.attrs.clone()).unwrap_or_default();
                let hp_max = crate::stats::max_hp(&attrs, 1, &self.state.config);
                let mp_max = crate::stats::max_mp(&attrs, &[], &self.state.config);
                if let Err(e) = db::characters::set_max(pool, &row.id, hp_max, mp_max).await {
                    warn!("char.create (максимумы): {e}");
                }
                // M17/F30e: стартовый ресурс по профилю (WoW): воин —
                // ярость с нуля, лучник — полная энергия; мана (маг) —
                // дефолт колонок.
                let res = &self.state.config.gameplay.resource;
                let resource = match cmd.profile.as_str() {
                    PROFILE_WARRIOR => Some((0, res.rage_max as i32)),
                    PROFILE_ARCHER => Some((res.energy_max as i32, res.energy_max as i32)),
                    _ => None,
                };
                if let Some((cur, max)) = resource {
                    if let Err(e) = db::characters::set_resource(pool, &row.id, cur, max).await {
                        warn!("char.create (ресурс): {e}");
                    }
                }
                // M28/B2: стартовые сумки (4 слота) — сразу при создании.
                let inv = &self.state.config.gameplay.inventory;
                if let Err(e) = db::items::grant_bags(
                    pool,
                    &row.id,
                    i32::try_from(inv.bag_slots).unwrap_or(0),
                    db::items::STARTER_BAG_DEF,
                )
                .await
                {
                    warn!("char.create (сумки): {e}");
                }
                let character = self.summary_for(&row).await;
                vec![Self::ack_payload(
                    seq,
                    &serde_json::json!({ "character": character }),
                )]
            }
            Ok(None) => {
                vec![Self::err(
                    seq,
                    ErrorCode::NameTaken,
                    "имя занято или некорректно",
                )]
            }
            Err(e) => {
                warn!("char.create: {e}");
                vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")]
            }
        }
    }

    pub(super) async fn char_select(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<CharSelect>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let account_id = self.account_id.expect("require_auth выше");
        let Some(row) =
            (match db::characters::find(&self.state.pool, account_id, &cmd.char_id).await {
                Ok(row) => row,
                Err(e) => {
                    warn!("char.select: {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            })
        else {
            // Паритет с моком: не найден/чужой → «персонаж не найден».
            return vec![Self::err(seq, ErrorCode::NameTaken, "персонаж не найден")];
        };
        // §3: state_version монотонен на сессию персонажа и переживает
        // reconnect — бамп атомарный в БД.
        let state_version =
            match db::characters::bump_state_version(&self.state.pool, &row.id).await {
                Ok(v) => v as u64,
                Err(e) => {
                    warn!("char.select (state_version): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            };
        // M12.3: позиция (пустая → спавн с персистом, D27) и выбор —
        // для восстановления сессии при resume (§4.5).
        let (location_id, location) = self.resolve_location(&row.location_id, &row.id).await;
        let char_state = match self.character_state(&row).await {
            Ok(state) => state,
            Err(e) => {
                warn!("char.select (лист персонажа): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        // R10: привязка мира — до присвоения состояния сессии; занятый
        // другой сессией персонаж → `E_BUSY` (две WS-сессии не действуют
        // одним персонажем).
        let bound = {
            let mut world = self.state.world.lock().expect("мир");
            world.bind_char(
                &row.id,
                &row.name,
                self.out_tx.clone(),
                &self.peer.to_string(),
            )
        };
        if !bound {
            return vec![Self::err(
                seq,
                ErrorCode::Busy,
                "персонаж уже в игре в другой сессии",
            )];
        }
        self.char = Some(char_state);
        self.location_id = Some(location_id.clone());
        self.selected_char_id = Some(row.id.clone());
        // Реестр мира (M12.5): рассылка тика боя + мишени агрессии.
        {
            let mut world = self.state.world.lock().expect("мир");
            world.set_char_location(&row.id, &location_id);
        }
        // Присутствие: соседи по локации видят вход в игру.
        super::presence::announce_spawn(
            &self.state,
            &location_id,
            super::presence::player_entity(&row.id, &row.name),
            None,
        );
        // M17/F30f: чем бьёт — по экипированному оружию (кэш мира).
        self.refresh_char_hits_as(&row.id).await;
        if let Some(account_id) = self.account_id {
            if let Err(e) = db::accounts::set_last_char(&self.state.pool, account_id, &row.id).await
            {
                warn!("last_char_id не обновлён: {e}");
            }
        }
        let party = self.state.social.lock().expect("соц").party_of(&row.id);
        let guild = self.guild_state_of(&row.id).await;
        let snapshot = StateSnapshot {
            state_version,
            char: self.char.clone().expect("выше"),
            location,
            party,
            guild,
            server_ts: crate::time::now_epoch(),
            extra: crate::db::quests::active_orders_map(&self.state.pool).await,
        };
        let mut outs = vec![
            out_ack(Ack::ok(seq, Some(state_version))),
            out_event(
                names::EVT_STATE_SNAPSHOT,
                Some(state_version),
                serde_json::to_value(&snapshot).unwrap_or_default(),
            ),
        ];
        // ФР-13/§5: реплей истории чата (server_history) после снапшота.
        outs.extend(self.chat_history_events().await);
        // M25: активные дебаффы контроля после перезахода — на
        // отображение (стан открывает окно с прогрессбаром).
        {
            let now = crate::time::now_ms();
            let world = self.state.world.lock().expect("мир");
            for kind in [EFFECT_STUN, EFFECT_SILENCE, EFFECT_BLIND] {
                if let Some(until) = world.char_effect_until(&row.id, kind, now) {
                    outs.push(out_event(
                        names::EVT_CHAR_AFFLICT,
                        None,
                        serde_json::to_value(ld2_protocol::evt::CharAfflict {
                            kind: kind.to_string(),
                            title: crate::world::effect_title(kind),
                            until_ms: until,
                        })
                        .unwrap_or_default(),
                    ));
                }
            }
        }
        outs
    }

    pub(super) async fn char_delete(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<CharDelete>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let account_id = self.account_id.expect("require_auth выше");
        let pool = &self.state.pool;
        let found = match db::characters::find(pool, account_id, &cmd.char_id).await {
            Ok(row) => row,
            Err(e) => {
                warn!("char.delete: {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        if found.is_none() {
            return vec![Self::err(seq, ErrorCode::NameTaken, "персонаж не найден")];
        }
        match db::characters::count_alive(pool, account_id).await {
            Ok(count) if count <= 1 => {
                return vec![Self::err(
                    seq,
                    ErrorCode::CharLimit,
                    "нельзя удалить последнего персонажа",
                )];
            }
            Ok(_) => {}
            Err(e) => {
                warn!("char.delete (лимит): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        }
        match db::characters::soft_delete(pool, account_id, &cmd.char_id).await {
            Ok(0) => vec![Self::err(seq, ErrorCode::NameTaken, "персонаж не найден")],
            Ok(_) => {
                if self.selected_char_id.as_deref() == Some(cmd.char_id.as_str()) {
                    self.selected_char_id = None;
                    self.char = None;
                }
                vec![out_ack(Ack::ok(seq, None))]
            }
            Err(e) => {
                warn!("char.delete: {e}");
                vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")]
            }
        }
    }

    /// Поднять последнего выбранного персонажа (если жив) + его локацию —
    /// resume → `state.resync` → снапшот (§3/§4.5).
    pub(super) async fn restore_last_char(&mut self, account_id: i64) {
        let last = match db::accounts::last_char(&self.state.pool, account_id).await {
            Ok(last) => last,
            Err(e) => {
                warn!("last_char_id: {e}");
                return;
            }
        };
        let Some(last) = last else {
            return;
        };
        match db::characters::find(&self.state.pool, account_id, &last).await {
            Ok(Some(row)) => {
                let (location_id, _) = self.resolve_location(&row.location_id, &row.id).await;
                match self.character_state(&row).await {
                    Ok(state) => {
                        // R10: занят другой живой сессией —
                        // авто-восстановление пропускаем (клиент останется
                        // на экране персонажей; повторный select даст
                        // понятный `E_BUSY`).
                        let bound = {
                            let mut world = self.state.world.lock().expect("мир");
                            world.bind_char(
                                &row.id,
                                &row.name,
                                self.out_tx.clone(),
                                &self.peer.to_string(),
                            )
                        };
                        if !bound {
                            warn!("восстановление: {} уже в игре — пропуск", row.id);
                        } else {
                            self.char = Some(state);
                            self.location_id = Some(location_id.clone());
                            self.selected_char_id = Some(row.id.clone());
                            {
                                let mut world = self.state.world.lock().expect("мир");
                                world.set_char_location(&row.id, &location_id);
                            }
                            // Присутствие: соседи видят авто-вход в игру.
                            super::presence::announce_spawn(
                                &self.state,
                                &location_id,
                                super::presence::player_entity(&row.id, &row.name),
                                None,
                            );
                            // M17/F30f: чем бьёт — по экипированному оружию.
                            self.refresh_char_hits_as(&row.id).await;
                        }
                    }
                    Err(e) => warn!("восстановление листа персонажа: {e}"),
                }
            }
            Ok(None) => {} // удалён — клиент начнёт с экрана персонажей
            Err(e) => warn!("восстановление персонажа {last}: {e}"),
        }
    }

    /// Сводка §5 для строки БД — с именем локации из сида.
    pub(super) async fn summary_for(&self, row: &db::characters::CharacterRow) -> CharacterSummary {
        let location = self.location_display(&row.location_id).await;
        summary_of(row, location)
    }

    /// Полный лист персонажа §3: строка БД + атрибуты (skills.md §1) +
    /// **все** навыки контента (вложенные — со своим XP, нет — нули) +
    /// инвентарь/экипировка (слоты — из конфига, D25).
    pub(super) async fn character_state(
        &self,
        row: &db::characters::CharacterRow,
    ) -> Result<CharacterState, sqlx::Error> {
        let pool = &self.state.pool; // M68: возврат материалов крафта, прерванного падением сервера.
        crate::tick::refund_on_login(&self.state, &row.id).await; // M55: предметы без позиции раскладываем до чтения инвентаря.
        crate::db::items::place_unplaced(
            pool,
            &row.id,
            i64::from(self.state.config.gameplay.inventory.slots),
        )
        .await?;
        let mut attrs: BTreeMap<String, i64> =
            serde_json::from_value(row.attrs.clone()).unwrap_or_default();

        // M15/F24: уровень и шкала опыта (окно персонажа) — до навыков: // уровень задаёт потолок ранга (M31).
        let (level, xp_in_level, xp_to_next) =
            crate::systems::level_for_total(row.total_xp, &self.state.config.gameplay.level);

        let mut learned = HashMap::new();
        for skill in db::skills::learned(pool, &row.id).await? {
            learned.insert(skill.skill_id, (skill.xp, skill.rank));
        }
        let mut skills = Vec::new();
        for skill in db::skills::content_skills(pool).await? {
            let (xp, rank) = learned.get(&skill.id).copied().unwrap_or((0, 0));
            let rank_u32 = rank.max(0) as u32; // M31: потолок ранга по уровню — только когда он ниже
                                               // rank_max (иначе ограничение неинформативно → None).
            let group = skill.skill_group;
            let cap = crate::systems::skill_rank_cap(&self.state.config.skills, &group, level);
            let rank_cap = (cap < self.state.config.skills.rank_max).then_some(cap);
            skills.push(SkillSnapshot {
                id: skill.id,
                name: Some(skill.name), // M14/F17: пустое описание старого сида → None (без поля).
                description: (!skill.description.is_empty()).then_some(skill.description), // M15/F28: группа (skills.md §3) — группировка вкладки.
                group: (!group.is_empty()).then_some(group),
                rank: rank_u32,
                xp,
                xp_to_next: crate::systems::xp_to_next(rank_u32, &self.state.config.skills),
                rank_cap,
            });
        }

        let mut equip: EquipMap = self
            .state
            .config
            .gameplay
            .inventory
            .equip_slots
            .iter()
            .map(|slot| (slot.clone(), None))
            .collect();
        let mut inventory = Vec::new(); // M17/F30c: raw-сокеты надетой экипировки — из них считаются
                                        // бонусы самоцветов (правило контента, вручную). M18/F58f
                                        // (ADR-012): самоцветы разрешены и в оружии — бонус берётся
                                        // из любой надетой экипировки, не только брони.
        let mut equipped_sockets: Vec<(String, Value)> = Vec::new();
        for item in db::items::inventory(pool, &row.id).await? {
            let Some(def) = db::items::def(pool, &item.def_id).await? else {
                warn!("нет определения {} для предмета {}", item.def_id, item.uid);
                continue;
            };
            if let Some(slot) = &item.equipped_slot {
                equip.insert(slot.clone(), Some(item.uid.clone()));
                if def.sockets > 0 {
                    equipped_sockets.push((item.uid.clone(), item.sockets.clone()));
                }
            }
            inventory.push(item_snapshot(&item, &def));
        }
        // M17/F30c + M38: самоцветы в сокетах надетой экипировки дают
        // атрибуты и параметры. Бонусы копим по uid предмета и добавляем
        // в его `bonuses` до `derive`: attr/skill применяются общим
        // циклом ниже, param — `stats::derive`.
        let mut gem_bonuses = gem_bonuses_for_sockets(pool, &equipped_sockets).await;

        // M15/F26: производные характеристики (вкладка «Параметры») —
        // из атрибутов, навыков и именно снаряжённых предметов.
        let equip_uids: std::collections::HashSet<&str> =
            equip.values().flatten().map(String::as_str).collect();
        let mut equipped: Vec<ld2_protocol::types::ItemSnapshot> = inventory
            .iter()
            .filter(|i| equip_uids.contains(i.uid.as_str()))
            .cloned()
            .collect();
        for item in &mut equipped {
            if let Some(extra) = gem_bonuses.remove(&item.uid) {
                let mut list = item.bonuses.take().unwrap_or_default();
                list.extend(extra);
                item.bonuses = Some(list);
            }
        }
        // M18/F47/ADR-010: бонусы надетых предметов — атрибуты в attrs
        // (туда же, где считаются самоцветы), навыки к рангу снапшота;
        // параметры применяет stats::derive.
        let mut skill_bonus: BTreeMap<String, i64> = BTreeMap::new();
        for item in &equipped {
            for bonus in item.bonuses.iter().flatten() {
                match bonus.kind.as_str() {
                    "attr" => *attrs.entry(bonus.id.clone()).or_insert(0) += bonus.value,
                    "skill" => *skill_bonus.entry(bonus.id.clone()).or_insert(0) += bonus.value,
                    _ => {}
                }
            }
        }
        for skill in skills.iter_mut() {
            if let Some(bonus) = skill_bonus.get(&skill.id) {
                skill.rank = (i64::from(skill.rank) + *bonus).max(0) as u32;
            }
        }
        // M30: фасад пересчёта всех параметров — максимумы HP/MP
        // (формулы character-params.md §2.1/§1.1) и производные тем
        // же `derive`. Кэш колонок hp_max/mp_max синхронизируется
        // write-through'ем (только при расхождении).
        // M92: активные баффы (эликсиры/руны) — из БД до пересчёта:
        // атрибутные прибавки входят в attrs, прочие — в derived ниже.
        let now = crate::time::now_epoch();
        let buff_rows = match db::buffs::active(pool, &row.id, now).await {
            Ok(rows) => rows,
            Err(e) => {
                warn!("баффы {}: {e}", row.id);
                Vec::new()
            }
        };
        let buffs: Vec<ld2_protocol::types::BuffState> = buff_rows
            .iter()
            .map(
                |(kind, title, stacks, expires_at, ..)| ld2_protocol::types::BuffState {
                    kind: kind.clone(),
                    title: title.clone(),
                    stacks: (*stacks).max(0) as u32,
                    expires_at: *expires_at,
                    extra: Default::default(),
                },
            )
            .collect();
        crate::stats::apply_attr_buffs(&mut attrs, &buff_rows);
        // M97: таланты — отдельная таблица, эффекты входят в пересчёт.
        let content_snapshot = self.state.content();
        let (talent_state, talent_trees, talent_mods) =
            super::talents::snapshot_parts(pool, &content_snapshot.talents, &row.id, &row.profile)
                .await;
        let recalc = crate::stats::recalculate_with_talents(
            crate::stats::RecalcInput {
                attrs: &attrs,
                skills: &skills,
                equipped: &equipped,
                level,
                profile: row.profile.as_str(),
                cfg: &self.state.config,
            },
            &talent_mods,
        );
        if recalc.hp_max != i64::from(row.hp_max) || recalc.mp_max != i64::from(row.mp_max) {
            if let Err(e) =
                db::characters::set_max(pool, &row.id, recalc.hp_max, recalc.mp_max).await
            {
                warn!("set_max {}: {e}", row.id);
            }
        }
        let mut derived = recalc.derived;
        // M62: срок премиума — в кэш мира (×2 к шансу дропа с мобов).
        let premium_until = db::accounts::premium_until_for_char(pool, &row.id)
            .await
            .ok()
            .flatten();
        self.state
            .world
            .lock()
            .expect("мир")
            .set_char_premium_until(&row.id, premium_until.map(|s| s * 1000));
        crate::stats::apply_buffs(
            &mut derived,
            &buff_rows
                .iter()
                .map(|(_, _, stacks, _, param, value, pct)| (param.clone(), *value, *pct, *stacks))
                .collect::<Vec<_>>(),
        );

        // M48: бонус урона по категориям монстров — навыки знаний
        // («Знание монстров» — все монстры, «Знание животных» —
        // животные, по 2% за ранг) и бонусы надетых предметов
        // (`kind: "damage_vs"`, id — категория или `all`).
        let mut vs: HashMap<String, i64> = HashMap::new();
        for item in &equipped {
            for bonus in item.bonuses.iter().flatten() {
                if bonus.kind == "damage_vs" {
                    *vs.entry(bonus.id.clone()).or_insert(0) += bonus.value;
                }
            }
        }
        let lore_rank = |id: &str| -> i64 {
            skills
                .iter()
                .find(|s| s.id == id)
                .map(|s| i64::from(s.rank))
                .unwrap_or(0)
        };
        let bestiary = lore_rank("bestiary") * crate::stats::LORE_DAMAGE_PCT_PER_RANK;
        let animal = lore_rank("animal_lore") * crate::stats::LORE_DAMAGE_PCT_PER_RANK;
        if bestiary > 0 {
            *vs.entry("all".to_string()).or_insert(0) += bestiary;
        }
        if animal > 0 {
            *vs.entry("animal".to_string()).or_insert(0) += animal;
        }
        self.state
            .world
            .lock()
            .expect("мир")
            .set_char_vs(&row.id, vs);

        // M45: кэш боевых параметров для синхронного тика — физический
        // урон/защита, магическая атака (посох/жезл) и дальность оружия
        // (лук/посох/жезл) для стрельбы в соседнюю локацию.
        let combat = crate::world::CharCombat {
            damage_min: derived.damage_min,
            damage_max: derived.damage_max,
            accuracy: derived.accuracy,
            dodge: derived.dodge,
            parry: derived.parry_chance,
            armor: derived.armor,
            // M45: магией бьют только посох/жезл (у лука дальний бой,
            // но урон физический) — у остальных оружия magic = 0.
            magic: if crate::stats::weapon_is_magic(&equipped) {
                recalc.magic_power
            } else {
                0
            },
            magic_defense: derived.magic_defense,
            ranged: crate::stats::weapon_is_ranged(&equipped),
        };
        self.state
            .world
            .lock()
            .expect("мир")
            .set_char_combat(&row.id, combat);

        Ok(CharacterState {
            id: row.id.clone(),
            name: row.name.clone(),
            // M18/F58d (ADR-012 §6): активные баффы рун (стак + таймер).
            buffs,
            // M17/F30b: класс для правил экипировки на клиенте (F30e —
            // ресурс боя).
            profile: Some(row.profile.clone()),
            // M18/F34: пол для диалогов NPC (F35).
            gender: row.gender.clone(),
            // M97: изученные таланты и деревья своего класса.
            talents: talent_state,
            talent_trees,
            attrs,
            skills,
            // Изученные профессии (§6, M12.6).
            professions: match db::professions::learned(pool, &row.id).await {
                Ok(rows) => rows
                    .iter()
                    .map(|(id, xp, rank, level)| {
                        self.profession_snapshot(id, *xp, *rank, *level as u32)
                    })
                    .collect(),
                Err(e) => {
                    warn!("профессии {}: {e}", row.id);
                    Vec::new()
                }
            },
            hp: Hp {
                cur: i64::from(row.hp_cur).clamp(0, recalc.hp_max),
                max: recalc.hp_max,
            },
            // M17/F30e: ресурс по профилю — ярость/энергия/мана (M30 —
            // максимум из фасада, уже учёшь духовность).
            mp: {
                let max = recalc.resource_max;
                Mp {
                    cur: i64::from(row.mp_cur).clamp(0, max),
                    max,
                }
            },
            xp_points: row.xp_points,
            talent_points: row.talent_points,
            level: Some(level),
            total_xp: Some(row.total_xp),
            xp_in_level: Some(xp_in_level),
            xp_to_next: Some(xp_to_next),
            derived: Some(derived),
            equip,
            inventory,
            crime: CrimeState {
                // Активные статусы §10 (переживают рестарт, D27).
                statuses: match db::crime::active_statuses(pool, &row.id, crate::time::now_epoch())
                    .await
                {
                    Ok(rows) => rows
                        .into_iter()
                        .map(|(kind, expires_at)| self.crime_status(&kind, expires_at))
                        .collect(),
                    Err(e) => {
                        warn!("crime (статусы {}): {e}", row.id);
                        Vec::new()
                    }
                },
            },
            // Журнал квестов: контент + прогресс (§6, ФР-12).
            quests: {
                let defs = db::quests::defs(pool).await.unwrap_or_default();
                let progress = db::quests::progress(pool, &row.id)
                    .await
                    .unwrap_or_default();
                defs.iter()
                    .map(|def| {
                        let p = progress.iter().find(|(id, _, _)| id == &def.0);
                        db::quests::build_state(def, p)
                    })
                    .collect()
            },
            extra: Default::default(),
        })
    }

    /// Перечитать лист персонажа из БД в сессию (после мутаций, для ack
    /// с `char` §7).
    pub(super) async fn reload_char(
        &mut self,
        seq: u32,
        char_id: &str,
    ) -> Result<CharacterState, Out> {
        let row = db::characters::get(&self.state.pool, char_id)
            .await
            .map_err(|e| {
                warn!("reload листа (БД): {e}");
                Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")
            })?
            .ok_or_else(|| Self::err(seq, ErrorCode::NameTaken, "персонаж не найден"))?;
        self.character_state(&row)
            .await
            .map_err(|e| {
                warn!("reload листа: {e}");
                Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")
            })
            .inspect(|state| {
                self.char = Some(state.clone());
            })
    }

    /// M17/F30f: обновить «чем бьёт» в мире — по экипированному
    /// оружию (main_hand); без него — «руками». Вызывается при входе
    /// в мир и после экипировки/снятия.
    pub(super) async fn refresh_char_hits_as(&self, char_id: &str) {
        let main = db::items::find_equipped_in_slot(&self.state.pool, char_id, SLOT_MAIN_HAND)
            .await
            .ok()
            .flatten();
        let def = match &main {
            Some(item) => db::items::def(&self.state.pool, &item.def_id)
                .await
                .ok()
                .flatten(),
            None => None,
        };
        let hits = def
            .as_ref()
            .map(|d| crate::combat_log::weapon_hits_as(d.skill.as_deref(), d.item_type.as_str()))
            .unwrap_or("руками");
        // M17/F30g: скорость атаки — cooldown_s оружия (нет оружия —
        // значение снимается, в plan берётся конфиг).
        let attack_ms = def
            .as_ref()
            .map(|d| (d.cooldown_s.max(MIN_COOLDOWN_S) * MS_PER_SECOND_F).round() as i64);
        {
            let mut world = self.state.world.lock().expect("мир");
            world.set_char_hits_as(char_id, hits);
            world.set_char_attack_ms(char_id, attack_ms);
        }
        // M32/M45: боевые параметры листа (урон/точность/уклон/парирование/
        // броня + магическая атака и дальность оружия) — кэш для
        // синхронного тика; его пишет `character_state` (фасад пересчёта).
        // M18/F58d: то же оружие — источник рун для авто-приёма.
        refresh_char_runes(&self.state, char_id).await;
    }
}
