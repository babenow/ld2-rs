//! M15/F26: производные характеристики персонажа — вкладка «Параметры»
//! окна персонажа (план F24–F27).
//!
//! Формулы — из GDD `docs/skills.md` §1 (роль атрибутов), §A/B (эффекты
//! боевых/защитных навыков **за ранг**) + статов экипировки
//! (`stats.dmg` вида "min..max", `stats.armor`, `stats.magic`);
//! чистые функции с юнит-тестами, базовые шансы — константы модуля
//! (баланс-решения зафиксированы в тестах).
//!
//! **Влияние на бой не входит** — боевой `crit` в тике остаётся
//! отдельным решением (урон по-прежнему из `gameplay.combat.base_damage`).
//!
//! Оружейные `%` (§A: «+2% урона мечом за ранг» и т.п.) читаются из
//! `ItemSnapshot.extra["skill"]` — вклад активируется, когда контент
//! станет передавать `skill` предмета в снапшот (сейчас extra пуст → 0).

use ld2_protocol::types::{DerivedParams, ItemSnapshot, SkillSnapshot};
use std::collections::BTreeMap;

/// Эффекты оружейных навыков §A за ранг: (точность %, крит %, уклон %).
/// M32 (заказчик): навык владения оружием даёт **точность**, а не урон;
/// на урон влияет только сила.
const WEAPON_EFFECTS: &[(&str, f64, f64, f64)] = &[
    ("sword", 2.0, 0.0, 0.0),
    ("axe", 2.0, 0.0, 0.0),
    ("polearm", 2.0, 0.0, 0.0),
    ("bow", 2.0, 0.5, 0.0),
    ("dagger", 1.5, 0.7, 0.0),
    ("twohand", 3.0, 0.0, -0.3),
    ("unarmed", 2.0, 0.0, 0.5),
];

// ─── Константы формул (GDD §1, §A/B) ────────────────────────────────────────

/// M48: бонус урона по категории монстров за ранг «Знания монстров» /
/// «Знания животных», % (professions.md §10.3).
pub const LORE_DAMAGE_PCT_PER_RANK: i64 = 2;

const STR_DAMAGE_DIV: i64 = 2;
const BASE_ACCURACY: i64 = 75;
const DEX_ACCURACY_DIV: i64 = 2;
const ACCURACY_MAX: i64 = 99;
const BASE_CRIT_CHANCE: f64 = 5.0;
const DEX_CRIT_MULT: f64 = 0.3;
const CRIT_CHANCE_MAX: i64 = 100;
const BASE_CRIT_DAMAGE: i64 = 50;
const DEX_CRIT_DAMAGE_DIV: i64 = 5;
const BASE_DODGE: f64 = 3.0;
const DEX_DODGE_MULT: f64 = 0.4;
const DODGE_MAX: i64 = 60;
const BASE_PARRY_CHANCE: i64 = 5;
const DEX_PARRY_DIV: i64 = 10;
const PARRY_CHANCE_MAX: i64 = 60;
const PARRY_DAMAGE_MIN_DIV: i64 = 4;
const PARRY_DAMAGE_MAX_DIV: i64 = 2;
const BLOCK_CHANCE_PER_RANK: i64 = 2;
const BLOCK_ATTR_DIV: i64 = 10;
const BLOCK_CHANCE_MAX: i64 = 60;
const MAGIC_DEF_PER_RANK: i64 = 2;
const MAGIC_DODGE_INT_MULT: i64 = 3;
const MAGIC_DODGE_INT_DIV: i64 = 10;
const MAGIC_CHANCE_MAX: i64 = 60;
const MAGIC_RESIST_VIT_DIV: i64 = 2;
const MAGIC_DISPEL_INT_DIV: i64 = 2;
const MAGIC_DISPEL_MAX: i64 = 99;
const MAGIC_CRIT_DAMAGE_BASE: i64 = 50;
const MAGIC_CRIT_DAMAGE_INT_DIV: i64 = 5;
const MAGIC_CRIT_CHANCE_BASE: i64 = 5;
const MAGIC_CRIT_CHANCE_INT_MULT: i64 = 3;
const MAGIC_CRIT_CHANCE_INT_DIV: i64 = 10;
const ARCANA_CRIT_DIV: i64 = 2;
const PERCENT_MAX: i64 = 100;
const PERCENT_DIVISOR: f64 = 100.0;
const MAGIC_DODGE_BONUS_MAX: i64 = 100;
const WEAPON_HANDS_TWO: i32 = 2;
/// M45: доля интеллекта в силе магической атаки (int/2).
const MAGIC_ATTACK_INT_DIV: i64 = 2;
const SKILL_BOW: &str = "bow";
const ITEM_TYPE_STAFF: &str = "staff";
const ITEM_TYPE_WAND: &str = "wand";

// Доменные id, участвующие в формулах.
const SKILL_EVASION: &str = "evasion";
const SKILL_ARMOR_LIGHT: &str = "armor_light";
const SKILL_PARRY: &str = "parring";
const SKILL_BLOCK: &str = "block";
const SKILL_M_ARMOR: &str = "m_armor";
const SKILL_M_EVASION: &str = "m_evasion";
const SKILL_M_DISPEL: &str = "m_dispel";
const SKILL_ARCANA: &str = "arcana";
const ITEM_TYPE_WEAPON: &str = "weapon";

fn attr(attrs: &BTreeMap<String, i64>, id: &str) -> i64 {
    attrs.get(id).copied().unwrap_or(0)
}

/// Ранг навыка из снапшота (0 — не изучен).
fn rank(skills: &[SkillSnapshot], id: &str) -> i64 {
    skills
        .iter()
        .find(|s| s.id == id)
        .map(|s| i64::from(s.rank))
        .unwrap_or(0)
}

/// M17/F30a: суммарный `damage` рун в сокетах снаряжённого **оружия**
/// — руна в мече даёт +урон. У посохов руна — заклинание (каст), в
/// физический урон не идёт; самоцветы брони — отдельный бонус (F30c).
fn socketed_rune_damage(equipped: &[ItemSnapshot]) -> i64 {
    equipped
        .iter()
        .filter(|i| i.item_type == ITEM_TYPE_WEAPON)
        .flat_map(|i| i.sockets.iter().flatten())
        .filter_map(|s| s.rune.as_ref())
        // M104: слово занимает несколько сокетов — урон один раз.
        .filter(|r| r.word_owner != Some(false))
        .filter_map(|r| r.damage)
        .sum()
}

/// `stats.dmg = "min..max"` снаряжённого оружия; иначе боевая база
/// конфига (в снапшоте оружие может отсутствовать — стартовый кулак).
/// M98: при «Парном оружии» урон второго оружия добавляется вдвое меньше.
fn weapon_damage(equipped: &[ItemSnapshot], base: i64, dual: bool) -> (i64, i64) {
    let mut weapons = equipped.iter().filter_map(|item| {
        let (a, b) = item
            .stats
            .get("dmg")
            .and_then(|v| v.as_str())?
            .split_once("..")?;
        Some((a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?))
    });
    let (w_min, w_max) = weapons.next().unwrap_or((base, base));
    match (dual, weapons.next()) {
        (true, Some((off_min, off_max))) => (w_min + off_min / 2, w_max + off_max / 2),
        _ => (w_min, w_max),
    }
}

/// Заказчик 2026-11-27: парирование — параметр только двуручного
/// оружия; у одноручного его нет.
fn weapon_is_twohanded(equipped: &[ItemSnapshot]) -> bool {
    equipped
        .iter()
        .find(|i| i.item_type == ITEM_TYPE_WEAPON && i.stats.contains_key("dmg"))
        .and_then(|i| i.hands)
        == Some(WEAPON_HANDS_TWO)
}

/// Навык снаряжённого оружия из `extra["skill"]` (см. док модуля).
fn equipped_weapon_skill(equipped: &[ItemSnapshot]) -> Option<&str> {
    equipped
        .iter()
        .find_map(|i| i.extra.get("skill").and_then(|v| v.as_str()))
}

/// M15/F26: все 16 параметров окна «Параметры» по данным снапшота.
pub fn derive(
    attrs: &BTreeMap<String, i64>,
    skills: &[SkillSnapshot],
    equipped: &[ItemSnapshot],
    base_damage: i64,
) -> DerivedParams {
    // M98: с «Парным оружием» вторая одноручная вещь добавляет половину
    // своего урона (без отдельного взмаха — см. docs/skills.md).
    let dual = rank(skills, crate::consts::SKILL_DUAL_WIELD) > 0;
    let (w_min, w_max) = weapon_damage(equipped, base_damage, dual);
    // M17/F30a: +урон рун, инкрустированных в оружие.
    let rune_bonus = socketed_rune_damage(equipped);
    let (w_min, w_max) = (w_min + rune_bonus, w_max + rune_bonus);
    let (strg, dex, vit, int) = (
        attr(attrs, "str"),
        attr(attrs, "dex"),
        attr(attrs, "vit"),
        attr(attrs, "int"),
    );

    // Вклад снаряжённого оружейного навыка (§A за ранг): точность
    // (M32: не урон — на урон влияет только сила), крит, уклонение.
    let (mut acc_pct, mut crit_pct, mut dodge_pct) = (0.0f64, 0.0f64, 0.0f64);
    if let Some(skill_id) = equipped_weapon_skill(equipped) {
        if let Some(&(_, a, c, u)) = WEAPON_EFFECTS.iter().find(|(id, ..)| *id == skill_id) {
            let r = rank(skills, skill_id) as f64;
            acc_pct = a * r;
            crit_pct = c * r;
            dodge_pct = u * r;
        }
    }

    // ── физические ──
    // M32 (заказчик): урон = оружие + сила/2 (+ руны); навык оружия
    // урон не множит.
    let damage_min = w_min + strg / STR_DAMAGE_DIV;
    let damage_max = w_max + strg / STR_DAMAGE_DIV;
    // Точность: ловкость (GDD §1) + оружейный навык (M32).
    let accuracy =
        (BASE_ACCURACY + dex / DEX_ACCURACY_DIV + acc_pct.round() as i64).clamp(1, ACCURACY_MAX);
    let crit_chance = ((BASE_CRIT_CHANCE + dex as f64 * DEX_CRIT_MULT + crit_pct).round() as i64)
        .clamp(0, CRIT_CHANCE_MAX);
    let crit_damage = BASE_CRIT_DAMAGE + dex / DEX_CRIT_DAMAGE_DIV;
    // Броня — сумма статов экипировки (контент брони пока пуст → 0).
    let armor: i64 = equipped
        .iter()
        .filter_map(|i| i.stats.get("armor").and_then(|v| v.as_i64()))
        .sum();
    // Уклон: база + dex + защитные навыки §B (за ранг) + вклад оружия.
    let dodge = ((BASE_DODGE
        + dex as f64 * DEX_DODGE_MULT
        + (rank(skills, SKILL_EVASION) + rank(skills, SKILL_ARMOR_LIGHT)) as f64
        + dodge_pct)
        .round() as i64)
        .clamp(0, DODGE_MAX);
    // Парирование (заказчик 2026-11-27): только двуручное оружие —
    // у одноручного парирования нет. Урон контрудара зависит от силы,
    // а не от оружия: `str/4 .. str/2`.
    let twohanded = weapon_is_twohanded(equipped);
    let parry_chance = if twohanded {
        (BASE_PARRY_CHANCE + rank(skills, SKILL_PARRY) + dex / DEX_PARRY_DIV)
            .clamp(0, PARRY_CHANCE_MAX)
    } else {
        0
    };
    let parry_min = if twohanded {
        strg / PARRY_DAMAGE_MIN_DIV
    } else {
        0
    };
    let parry_max = if twohanded {
        strg / PARRY_DAMAGE_MAX_DIV
    } else {
        0
    };
    // Блок: §B «+2% шанса полного блока за ранг»; сила и ловкость
    // тоже дают шанс (заказчик), а базовый шанс — у щита
    // (`stats.param.block_chance`). `block_min/max` — сколько урона
    // блокирует щит.
    let block_chance = (rank(skills, SKILL_BLOCK) * BLOCK_CHANCE_PER_RANK
        + (strg + dex) / BLOCK_ATTR_DIV)
        .clamp(0, BLOCK_CHANCE_MAX);

    // ── магические ──
    let staff_magic: i64 = equipped
        .iter()
        .filter_map(|i| i.stats.get("magic").and_then(|v| v.as_i64()))
        .sum();
    let magic_defense = int + rank(skills, SKILL_M_ARMOR) * MAGIC_DEF_PER_RANK + staff_magic;
    let magic_dodge = ((int * MAGIC_DODGE_INT_MULT / MAGIC_DODGE_INT_DIV)
        + rank(skills, SKILL_M_EVASION))
    .clamp(0, MAGIC_CHANCE_MAX);
    let magic_resist =
        (vit / MAGIC_RESIST_VIT_DIV + rank(skills, SKILL_M_ARMOR)).clamp(0, MAGIC_CHANCE_MAX);
    let magic_dispel =
        (int / MAGIC_DISPEL_INT_DIV + rank(skills, SKILL_M_DISPEL)).clamp(0, MAGIC_DISPEL_MAX);
    let magic_crit_damage = MAGIC_CRIT_DAMAGE_BASE + int / MAGIC_CRIT_DAMAGE_INT_DIV;
    let magic_crit_chance = (MAGIC_CRIT_CHANCE_BASE
        + int * MAGIC_CRIT_CHANCE_INT_MULT / MAGIC_CRIT_CHANCE_INT_DIV
        + rank(skills, SKILL_ARCANA) / ARCANA_CRIT_DIV)
        .clamp(0, PERCENT_MAX);

    let mut params = DerivedParams {
        accuracy,
        damage_min,
        damage_max,
        crit_chance,
        crit_damage,
        armor,
        dodge,
        parry_min,
        parry_max,
        parry_chance,
        block_min: 0,
        block_max: 0,
        block_chance,
        magic_defense,
        magic_dodge,
        magic_resist,
        magic_dispel,
        magic_crit_damage,
        magic_crit_chance,
    };
    // M18/F47: бонусы надетых предметов (ADR-010).
    apply_param_bonuses(&mut params, equipped);
    params
}

// ─── M30: максимумы и фасад пересчёта (docs/character-params.md) ────────────

/// M30 §2.1: максимум HP — `hp_max_base + vit×hp_per_vit + level×hp_per_level`.
/// Результат — **кэш** в колонке `characters.hp_max` (см. док §2.3):
/// фасад чистый, персист делает вызывающая точка.
pub fn max_hp(attrs: &BTreeMap<String, i64>, level: u32, cfg: &crate::config::Config) -> i64 {
    let hp = &cfg.gameplay.health;
    let raw = hp.hp_max_base as f64
        + attr(attrs, "vit") as f64 * hp.hp_per_vit
        + f64::from(level) * hp.hp_per_level;
    // Валидатор не даёт отрицательных коэффициентов, но vit может
    // уйти в минус аффиксами — максимум не бывает ниже 1.
    (raw.round() as i64).max(1)
}

/// M30 §1.1: максимум маны — `mp_max_base + int×mp_per_int +
/// arcana_rank×mp_per_arcana + spir×mp_per_spir` (духовность M30).
/// Кэш в колонке `characters.mp_max`; у воина/лучника ресурс по
/// профилю всё равно перекрывает ману (`resource_max`).
pub fn max_mp(
    attrs: &BTreeMap<String, i64>,
    skills: &[SkillSnapshot],
    cfg: &crate::config::Config,
) -> i64 {
    let mana = &cfg.gameplay.magic.mana;
    let raw = mana.mp_max_base as f64
        + attr(attrs, "int") as f64 * mana.mp_per_int
        + rank(skills, SKILL_ARCANA) as f64 * mana.mp_per_arcana
        + attr(attrs, "spir") as f64 * mana.mp_per_spir;
    (raw.round() as i64).max(1)
}

/// M30: вход фасада [`recalculate`] — всё, что нужно для полного
/// пересчёта, без БД и без события.
pub struct RecalcInput<'a> {
    /// Эффективные атрибуты: колонка `attrs` + самоцветы + бонусы
    /// снаряжения (`character_state` собирает до вызова).
    pub attrs: &'a BTreeMap<String, i64>,
    pub skills: &'a [SkillSnapshot],
    /// Снаряжённые предметы (для производных и бонусов `kind=param`).
    pub equipped: &'a [ItemSnapshot],
    /// Уровень персонажа (не ранг — для формулы HP).
    pub level: u32,
    /// Профиль (`warrior`/`archer`/…) — для рабочего максимума ресурса.
    pub profile: &'a str,
    pub cfg: &'a crate::config::Config,
}

/// M30: результат [`recalculate`] — все параметры разом. Порядок
/// вычисления внутри фиксирован: `max_hp` → `max_mp` → `resource_max`
/// (зависит от `mp_max`) → `derive`.
pub struct Recalc {
    pub hp_max: i64,
    pub mp_max: i64,
    /// Рабочий максимум ресурса профиля: ярость/энергия/мана.
    pub resource_max: i64,
    pub derived: DerivedParams,
    /// M45: сила магической атаки посохом/жезлом (magic оружия + int/2).
    pub magic_power: i64,
}

/// M30: **фасад пересчёта всех параметров** (решение заказчика
/// 2026-11-26): единая точка входа для снапшота, level-up, вставки/
/// извлечения самоцвета и создания персонажа. Внутри — поочерёдные
/// узкие функции (см. порядок в [`Recalc`]).
///
/// Фасад **чистый**: ничего не пишет в БД и не шлёт событий —
/// персист (`db::characters::set_max`) и патчи `evt/char/stats` делает
/// вызывающая точка. Регенерация сюда не входит: это тик-дельты
/// (`regen_step`), а не параметры.
pub fn recalculate(input: RecalcInput<'_>) -> Recalc {
    recalculate_with_talents(input, &crate::systems::talents::TalentMods::default())
}

/// M97: фасад пересчёта с бонусами талантов (атрибуты → производные →
/// пулы; проценты пулов применяются к максимуму).
pub fn recalculate_with_talents(
    input: RecalcInput<'_>,
    talents: &crate::systems::talents::TalentMods,
) -> Recalc {
    let mut attrs = input.attrs.clone();
    for (id, value) in &talents.attrs {
        *attrs.entry(id.clone()).or_insert(0) += value;
    }
    let use_attrs = if talents.attrs.is_empty() {
        input.attrs
    } else {
        &attrs
    };
    let hp_max = crate::systems::talents::with_pool_pct(
        max_hp(use_attrs, input.level, input.cfg),
        talents.pool_pct("hp"),
    );
    let mp_max = crate::systems::talents::with_pool_pct(
        max_mp(use_attrs, input.skills, input.cfg),
        talents.pool_pct("mp"),
    );
    let resource_max = crate::systems::talents::with_pool_pct(
        crate::systems::resource_max(input.profile, &input.cfg.gameplay.resource, mp_max),
        talents.pool_pct("resource"),
    );
    let mut derived = derive(
        use_attrs,
        input.skills,
        input.equipped,
        input.cfg.gameplay.combat.base_damage,
    );
    apply_derived_maps(&mut derived, &talents.flat, &talents.pct);
    let magic_power = magic_attack(use_attrs, input.equipped);
    Recalc {
        hp_max,
        mp_max,
        resource_max,
        derived,
        magic_power,
    }
}

/// M97: применить плоские/процентные бонусы талантов к производным
/// (тот же `apply_maps`, что у предметов и баффов).
pub(crate) fn apply_derived_maps(
    params: &mut DerivedParams,
    flat: &BTreeMap<String, i64>,
    pct: &BTreeMap<String, i64>,
) {
    let flat_ref: BTreeMap<&str, i64> = flat.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    let pct_ref: BTreeMap<&str, i64> = pct.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    apply_maps(params, &flat_ref, &pct_ref);
}

/// M45 (заказчик): сила магического удара — `magic` экипированного
/// посоха/жезла + int/2. Бьёт по магическому сопротивлению цели,
/// физическая броня не учитывается.
pub fn magic_attack(attrs: &BTreeMap<String, i64>, equipped: &[ItemSnapshot]) -> i64 {
    let staff_magic: i64 = equipped
        .iter()
        .filter_map(|i| i.stats.get("magic").and_then(|v| v.as_i64()))
        .sum();
    (staff_magic + attr(attrs, "int") / MAGIC_ATTACK_INT_DIV).max(0)
}

/// M45: магическое оружие (посох/жезл) — бьёт магией; лук
/// дистанционный, но физический.
pub fn weapon_is_magic(equipped: &[ItemSnapshot]) -> bool {
    equipped
        .iter()
        .any(|i| matches!(i.item_type.as_str(), ITEM_TYPE_STAFF | ITEM_TYPE_WAND))
}

/// M45: дистанционное оружие в руках — лук (skill bow), посох, жезл:
/// им можно бить цель в соседней локации.
pub fn weapon_is_ranged(equipped: &[ItemSnapshot]) -> bool {
    equipped.iter().any(|i| {
        matches!(i.item_type.as_str(), ITEM_TYPE_STAFF | ITEM_TYPE_WAND)
            || (i.item_type == ITEM_TYPE_WEAPON
                && i.extra.get("skill").and_then(|v| v.as_str()) == Some(SKILL_BOW))
    })
}

/// M18/F47/ADR-010: бонусы `kind=param` надетых предметов. Плоские
/// прибавляются к итогу, проценты **складываются** и применяются к
/// полученному итогу (решение 2026-11-13 — «сумма % к итогу»);
/// шансы/точность ограничиваются их диапазонами. `damage` — обе границы.
fn apply_param_bonuses(params: &mut DerivedParams, equipped: &[ItemSnapshot]) {
    let mut flat: BTreeMap<&str, i64> = BTreeMap::new();
    let mut pct: BTreeMap<&str, i64> = BTreeMap::new();
    for item in equipped {
        for bonus in item.bonuses.iter().flatten() {
            if bonus.kind != "param" {
                continue;
            }
            if bonus.pct {
                *pct.entry(bonus.id.as_str()).or_insert(0) += bonus.value;
            } else {
                *flat.entry(bonus.id.as_str()).or_insert(0) += bonus.value;
            }
        }
    }
    apply_maps(params, &flat, &pct);
}

/// M18/F58d (ADR-012 §6): активные баффы рун применяются к параметрам
/// той же механикой, что бонусы предметов: `value × стаков` (плоское)
/// или `pct × стаков` (процент к итогу).
/// M92: атрибутные баффы (эликсиры мастерства) — в `attrs` до
/// пересчёта: `param = main` даёт прибавку ко всем пяти основным,
/// иначе — к одноимённому атрибуту.
pub fn apply_attr_buffs(attrs: &mut BTreeMap<String, i64>, buffs: &[crate::db::buffs::BuffRow]) {
    const MAIN: [&str; 5] = ["str", "dex", "vit", "int", "spir"];
    for (_, _, stacks, _, param, value, _) in buffs {
        let add = value * i64::from((*stacks).max(1));
        if param == "main" {
            for attr in MAIN {
                *attrs.entry(attr.to_string()).or_insert(0) += add;
            }
        } else if MAIN.contains(&param.as_str()) {
            *attrs.entry(param.clone()).or_insert(0) += add;
        }
    }
}

pub fn apply_buffs(params: &mut DerivedParams, buffs: &[(String, i64, bool, i32)]) {
    if buffs.is_empty() {
        return;
    }
    let mut flat: BTreeMap<&str, i64> = BTreeMap::new();
    let mut pct: BTreeMap<&str, i64> = BTreeMap::new();
    for (param, value, is_pct, stacks) in buffs {
        let total = value * i64::from((*stacks).max(1));
        if *is_pct {
            *pct.entry(param.as_str()).or_insert(0) += total;
        } else {
            *flat.entry(param.as_str()).or_insert(0) += total;
        }
    }
    apply_maps(params, &flat, &pct);
}

/// Ядро применения `flat`/`pct`-маппинга к параметрам (общее для
/// бонусов предметов и баффов рун).
fn apply_maps(params: &mut DerivedParams, flat: &BTreeMap<&str, i64>, pct: &BTreeMap<&str, i64>) {
    if flat.is_empty() && pct.is_empty() {
        return;
    }
    let add = |value: i64, id: &str| -> i64 {
        let base = value + flat.get(id).copied().unwrap_or(0);
        let p = pct.get(id).copied().unwrap_or(0);
        ((base as f64) * (1.0 + p as f64 / PERCENT_DIVISOR)).round() as i64
    };
    // `damage` — общая метка: двигает и минимум, и максимум.
    let dmg_flat = flat.get("damage").copied().unwrap_or(0);
    let dmg_pct = pct.get("damage").copied().unwrap_or(0);
    let dmg = |value: i64| -> i64 {
        let base = value + dmg_flat;
        ((base as f64) * (1.0 + dmg_pct as f64 / PERCENT_DIVISOR)).round() as i64
    };
    params.accuracy = add(params.accuracy, "accuracy").clamp(1, ACCURACY_MAX);
    params.damage_min = dmg(params.damage_min).max(0);
    params.damage_max = dmg(params.damage_max).max(0);
    params.crit_chance = add(params.crit_chance, "crit_chance").clamp(0, PERCENT_MAX);
    params.crit_damage = add(params.crit_damage, "crit_damage").max(0);
    params.armor = add(params.armor, "armor").max(0);
    params.dodge = add(params.dodge, "dodge").clamp(0, DODGE_MAX);
    params.parry_min = add(params.parry_min, "parry_min").max(0);
    params.parry_max = add(params.parry_max, "parry_max").max(0);
    params.parry_chance = add(params.parry_chance, "parry_chance").clamp(0, PARRY_CHANCE_MAX);
    params.block_min = add(params.block_min, "block_min").max(0);
    params.block_max = add(params.block_max, "block_max").max(0);
    params.block_chance = add(params.block_chance, "block_chance").clamp(0, BLOCK_CHANCE_MAX);
    params.magic_defense = add(params.magic_defense, "magic_defense").max(0);
    params.magic_dodge = add(params.magic_dodge, "magic_dodge").clamp(0, MAGIC_DODGE_BONUS_MAX);
    params.magic_resist = add(params.magic_resist, "magic_resist").max(0);
    params.magic_dispel = add(params.magic_dispel, "magic_dispel").clamp(0, MAGIC_DISPEL_MAX);
    params.magic_crit_damage = add(params.magic_crit_damage, "magic_crit_damage").max(0);
    params.magic_crit_chance =
        add(params.magic_crit_chance, "magic_crit_chance").clamp(0, PERCENT_MAX);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attrs10() -> BTreeMap<String, i64> {
        ["str", "dex", "vit", "int", "spir"]
            .iter()
            .map(|k| (k.to_string(), 10i64))
            .collect()
    }

    /// M30: фасад [`recalculate`] — стартовые значения на дефолтах
    /// `server.example.toml` (hp 100, мана 110, профиль → ресурс).
    #[test]
    fn recalculate_facade_start_values() {
        let example =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("server.example.toml");
        let cfg = crate::config::Config::load(&example).expect("example валиден");
        let attrs = attrs10();
        let skills = [skill("arcana", 0)];
        let out = recalculate(RecalcInput {
            attrs: &attrs,
            skills: &skills,
            equipped: &[],
            level: 1,
            profile: "mage",
            cfg: &cfg,
        });
        // hp: 40 + vit10×5 + уровень1×10 = 100 (без вклада ранга).
        assert_eq!(out.hp_max, 100, "стартовое здоровье GDD §2.1");
        // mp: 20 + int10×4 + arcana0×5 + spir10×5 = 110 (§1.1).
        assert_eq!(out.mp_max, 110, "стартовая мана с духовностью");
        assert_eq!(out.resource_max, 110, "маг — ресурс это мана");
        // Производные считаются тем же `derive`, что и раньше.
        assert_eq!(out.derived.accuracy, 80, "accuracy = 75 + dex/2");

        // Воин: ресурс — ярость из конфига, мане формулы не мешает.
        let warrior = recalculate(RecalcInput {
            attrs: &attrs,
            skills: &skills,
            equipped: &[],
            level: 1,
            profile: "warrior",
            cfg: &cfg,
        });
        assert_eq!(warrior.resource_max, 100, "воин — ярость");
    }

    fn snap_item(v: serde_json::Value) -> ItemSnapshot {
        serde_json::from_value(v).expect("предмет снапшота")
    }

    /// M45: сила магии — `magic` оружия + int/2 (посох/жезл).
    #[test]
    fn magic_attack_adds_weapon_magic_and_int() {
        let staff = snap_item(serde_json::json!({
            "uid": "u1", "type": "staff", "name": "Посох", "rarity": "common",
            "upgrade": 0, "stats": {"magic": 5}
        }));
        assert_eq!(magic_attack(&attrs10(), &[staff]), 10, "5 + int10/2");
        assert_eq!(magic_attack(&attrs10(), &[]), 5, "без оружия — только int");
    }

    /// M45: дистанционные — посох, жезл и лук (`extra.skill == bow`).
    #[test]
    fn ranged_weapons_are_recognized() {
        let staff = snap_item(serde_json::json!({
            "uid": "u1", "type": "staff", "name": "Посох", "rarity": "common", "upgrade": 0
        }));
        let wand = snap_item(serde_json::json!({
            "uid": "u2", "type": "wand", "name": "Жезл", "rarity": "common", "upgrade": 0
        }));
        let bow = snap_item(serde_json::json!({
            "uid": "u3", "type": "weapon", "name": "Лук", "rarity": "common",
            "upgrade": 0, "skill": "bow"
        }));
        let sword = snap_item(serde_json::json!({
            "uid": "u4", "type": "weapon", "name": "Меч", "rarity": "common", "upgrade": 0
        }));
        assert!(weapon_is_ranged(std::slice::from_ref(&staff)));
        assert!(weapon_is_ranged(std::slice::from_ref(&wand)));
        assert!(weapon_is_ranged(std::slice::from_ref(&bow)));
        assert!(!weapon_is_ranged(std::slice::from_ref(&sword)));
        // M45: магией бьют только посох/жезл, лук — физический.
        assert!(weapon_is_magic(std::slice::from_ref(&staff)));
        assert!(weapon_is_magic(std::slice::from_ref(&wand)));
        assert!(!weapon_is_magic(std::slice::from_ref(&bow)));
        assert!(!weapon_is_magic(std::slice::from_ref(&sword)));
    }

    fn skill(id: &str, rank: u32) -> SkillSnapshot {
        SkillSnapshot {
            id: id.into(),
            name: None,
            description: None,
            group: None,
            rank,
            xp: 0,
            xp_to_next: 0,
            rank_cap: None,
        }
    }

    fn item(stats: serde_json::Value, extra: serde_json::Value) -> ItemSnapshot {
        ItemSnapshot {
            slot: None,
            hands: None,
            def_id: None,
            uid: "t1".into(),
            item_type: "weapon".into(),
            name: "Т".into(),
            description: None,
            personal: false,
            owner: None,
            history: Vec::new(),
            rarity: "common".into(),
            quality: None,
            upgrade: 0,
            stats: stats.as_object().cloned().unwrap_or_default(),
            requires: None,
            sockets: None,
            qty: None,
            gold_value: None,
            bonuses: None,
            container: None,
            slot_index: None,
            bag_slots: None,
            bag_types: None,
            bag_kind: None,
            extra: extra.as_object().cloned().unwrap_or_default(),
        }
    }

    /// M15/F26: стартовый персонаж (все атрибуты 10, без навыков и
    /// экипировки, база урона 6) — точные значения по формулам GDD.
    #[test]
    fn start_params_match_gdd() {
        let d = derive(&attrs10(), &[], &[], 6);
        assert_eq!((d.damage_min, d.damage_max), (11, 11), "6 + str/2");
        assert_eq!(d.accuracy, 80, "75 + dex/2");
        assert_eq!(
            (d.crit_chance, d.crit_damage),
            (8, 52),
            "5+dex·0.3 / 50+dex/5"
        );
        assert_eq!((d.armor, d.dodge), (0, 7), "без брони / 3+dex·0.4");
        // Без оружия парирования нет (только двуручное оружие).
        assert_eq!((d.parry_min, d.parry_max, d.parry_chance), (0, 0, 0));
        // str+dex 20 → +2% шанса блока (щита нет, навыка нет).
        assert_eq!((d.block_min, d.block_max, d.block_chance), (0, 0, 2));
        assert_eq!(
            (
                d.magic_defense,
                d.magic_dodge,
                d.magic_resist,
                d.magic_dispel
            ),
            (10, 3, 5, 5)
        );
        assert_eq!((d.magic_crit_damage, d.magic_crit_chance), (52, 8));
    }

    /// M15/F26: оружие (dmg 2..4, extra skill dagger р.3), навыки §B
    /// и магнавыки меняют параметры по формулам.
    #[test]
    fn weapon_and_skills_change_params() {
        let dagger = item(
            serde_json::json!({"dmg": "2..4"}),
            serde_json::json!({"skill": "dagger"}),
        );
        let skills = vec![
            skill("dagger", 3),
            skill("evasion", 5),
            skill("block", 2),
            skill("m_dispel", 4),
            skill("arcana", 2),
        ];
        let d = derive(&attrs10(), &skills, &[dagger], 6);
        // M32: урон — только оружие + сила/2 (навык его не множит).
        assert_eq!((d.damage_min, d.damage_max), (7, 9), "2+5 / 4+5");
        // M32: кинжал р.3 даёт точность: 75 + 5 + 1.5×3 = 84.5 → 85.
        assert_eq!(d.accuracy, 85, "dagger +1.5% точности/ранг");
        // 5 + 10·0.3 + 0.7·3 = 10.1 → 10.
        assert_eq!(d.crit_chance, 10, "dagger +0.7% крита/ранг");
        // 3 + dex·0.4(4) + evasion 5 + вклад кинжала 0 = 12
        // (бонус +0.5/ранг — у `unarmed`, не у кинжала).
        assert_eq!(d.dodge, 12, "уклон с evasion");
        assert_eq!(
            (d.parry_min, d.parry_max, d.parry_chance),
            (0, 0, 0),
            "кинжал (одноручный) не парирует"
        );
        assert_eq!(d.block_chance, 6, "block +2%/ранг + str/dex");
        assert_eq!(d.magic_dispel, 9, "int/2 + m_dispel 4");
        assert_eq!(d.magic_crit_chance, 9, "5 + 3 + arcana/2");
    }

    /// Заказчик 2026-11-27: парирование — только у двуручного оружия;
    /// парируемый урон зависит от силы, а не от оружия.
    #[test]
    fn parry_only_twohanded_and_scales_with_strength() {
        let mut twohand = item(
            serde_json::json!({"dmg": "10..20"}),
            serde_json::json!({"skill": "twohand"}),
        );
        twohand.hands = Some(2);
        let d = derive(&attrs10(), &[skill("parring", 3)], &[twohand], 6);
        assert_eq!((d.parry_min, d.parry_max), (2, 5), "сила/4 .. сила/2");
        assert_eq!(d.parry_chance, 9, "5 + parring 3 + dex/10");

        let mut strong = attrs10();
        strong.insert("str".into(), 30);
        let mut twohand = item(
            serde_json::json!({"dmg": "10..20"}),
            serde_json::json!({"skill": "twohand"}),
        );
        twohand.hands = Some(2);
        let d = derive(&strong, &[], &[twohand], 6);
        assert_eq!((d.parry_min, d.parry_max), (7, 15), "сила 30");

        let mut onehand = item(
            serde_json::json!({"dmg": "10..20"}),
            serde_json::json!({"skill": "sword"}),
        );
        onehand.hands = Some(1);
        let d = derive(&attrs10(), &[skill("parring", 3)], &[onehand], 6);
        assert_eq!(
            (d.parry_min, d.parry_max, d.parry_chance),
            (0, 0, 0),
            "одноручное оружие не парирует"
        );
    }

    /// M32 (заказчик): навык владения оружием даёт **точность**, а не
    /// урон; урон определяется только оружием и силой.
    #[test]
    fn weapon_skill_adds_accuracy_not_damage() {
        let sword = item(
            serde_json::json!({"dmg": "6..9"}),
            serde_json::json!({"skill": "sword"}),
        );
        let plain = derive(&attrs10(), &[], std::slice::from_ref(&sword), 6);
        let skilled = derive(&attrs10(), &[skill("sword", 5)], &[sword], 6);
        assert_eq!(
            (skilled.damage_min, skilled.damage_max),
            (plain.damage_min, plain.damage_max),
            "навык не меняет урон"
        );
        assert_eq!((plain.damage_min, plain.damage_max), (11, 14), "6+5 / 9+5");
        assert_eq!(plain.accuracy, 80, "без навыка");
        assert_eq!(skilled.accuracy, 90, "5 рангов × 2 % точности");
    }

    /// M98: «Парное оружие» — второе оружие добавляет половину урона.
    #[test]
    fn dual_wield_adds_half_offhand_damage() {
        let mut main = item(
            serde_json::json!({"dmg": "6..9"}),
            serde_json::json!({"skill": "sword"}),
        );
        main.hands = Some(1);
        let mut off = item(
            serde_json::json!({"dmg": "10..20"}),
            serde_json::json!({"skill": "dagger"}),
        );
        off.hands = Some(1);
        let plain = derive(&attrs10(), &[], &[main.clone(), off.clone()], 6);
        let dual = derive(&attrs10(), &[skill("dual_wield", 1)], &[main, off], 6);
        assert_eq!((plain.damage_min, plain.damage_max), (11, 14), "без навыка");
        assert_eq!((dual.damage_min, dual.damage_max), (16, 24), "6+10/2+5");
    }

    /// M17/F30a: руна в сокете оружия даёт +урон в «Параметрах»;
    /// посох с руной — заклинание, физический бонус не получает.
    #[test]
    fn socketed_rune_adds_weapon_damage() {
        use ld2_protocol::types::{RuneInfo, Socket};
        let rune = |damage: i64| {
            Some(vec![Socket {
                index: 0,
                rune: Some(RuneInfo {
                    class: None,
                    name: "Руна огня".into(),
                    spell: "fire_dart".into(),
                    charges: 7,
                    cost: None,
                    max: 10,
                    damage: Some(damage),
                    def_id: None,
                    glyph: None,
                    detail: None,
                    rarity: None,
                    word_owner: None,
                }),
                accepts: Some("rune".into()),
            }])
        };
        // Меч 6..9 + руна +10: (6+10+5 str) / (9+10+5).
        let mut sword = item(serde_json::json!({"dmg": "6..9"}), serde_json::json!({}));
        sword.sockets = rune(10);
        let d = derive(&attrs10(), &[], &[sword], 6);
        assert_eq!((d.damage_min, d.damage_max), (21, 24), "+урон руны");

        // Посох (база 6, без dmg) с той же руной — без бонуса:
        // руна посоха работает через каст.
        let mut staff = item(serde_json::json!({"magic": 6}), serde_json::json!({}));
        staff.item_type = "staff".into();
        staff.sockets = rune(10);
        let d = derive(&attrs10(), &[], &[staff], 6);
        assert_eq!((d.damage_min, d.damage_max), (11, 11), "посох без бонуса");
    }

    /// M15/F26: парсер dmg, кривые строки и клампы шансов.
    #[test]
    fn dmg_parse_and_clamps() {
        // Кривой формат → боевая база.
        let broken = item(
            serde_json::json!({"dmg": "не число"}),
            serde_json::json!({}),
        );
        assert_eq!(weapon_damage(&[broken], 6, false), (6, 6));
        // Огромная ловкость не даёт > 99 % точности.
        let mut attrs = attrs10();
        attrs.insert("dex".into(), 500);
        let d = derive(&attrs, &[], &[], 6);
        assert_eq!(d.accuracy, 99, "кламп точности");
        assert_eq!(d.dodge, 60, "кламп уклона");
        // Отрицательный dex (не бывает, но защита) → не ниже 0.
        let mut attrs = attrs10();
        attrs.insert("dex".into(), -100);
        let d = derive(&attrs, &[], &[], 6);
        assert!(
            d.dodge >= 0 && d.crit_chance >= 0,
            "нет отрицательных шансов"
        );
    }

    /// M18/F58d (ADR-012 §6): баффы рун применяются к параметрам той же
    /// механикой, что бонусы предметов: value×стаков, pct×стаков.
    #[test]
    fn buffs_apply_flat_and_percent_by_stacks() {
        let attrs = attrs10();
        let base = derive(&attrs, &[], &[], 10);
        let flat = vec![("accuracy".to_string(), 5i64, false, 2i32)];
        let mut d = base.clone();
        apply_buffs(&mut d, &flat);
        assert_eq!(d.accuracy, base.accuracy + 10, "плоское × стаков");
        // Проценты — к итогу после плоских.
        let pct = vec![("armor".to_string(), 10i64, true, 3i32)];
        let mut d = base.clone();
        apply_buffs(&mut d, &pct);
        assert!(
            d.armor as f64 >= (base.armor as f64) * 1.3 - 1.0,
            "pct × стаков к итогу: {} vs {}",
            d.armor,
            base.armor
        );
        // Пустой список — без изменений.
        let mut d = base.clone();
        apply_buffs(&mut d, &[]);
        assert_eq!(d, base, "нет баффов — нет изменений");
    }

    /// M18/F47/ADR-010: бонусы надетых предметов — плоские прибавляются
    /// к итогу, проценты складываются и применяются к итогу после
    /// плоских; метка `damage` двигает обе границы урона.
    #[test]
    fn equipped_bonuses_add_flat_and_percent() {
        use ld2_protocol::types::ItemBonus;

        let attrs = attrs10();
        let plain = derive(
            &attrs,
            &[],
            &[item(serde_json::json!({"armor": 5}), serde_json::json!({}))],
            10,
        );
        assert_eq!(plain.armor, 5, "без бонусов — только стат предмета");

        let mut armor_item = item(serde_json::json!({"armor": 5}), serde_json::json!({}));
        armor_item.bonuses = Some(vec![
            ItemBonus {
                kind: "param".into(),
                id: "armor".into(),
                value: 7,
                pct: false,
            },
            ItemBonus {
                kind: "param".into(),
                id: "armor".into(),
                value: 50,
                pct: true,
            },
            ItemBonus {
                kind: "attr".into(),
                id: "str".into(),
                value: 3,
                pct: false,
            },
        ]);
        let with_bonus = derive(&attrs, &[], &[armor_item], 10);
        // 5 + 7 = 12; 12 × 1.5 = 18 — проценты к итогу после плоских.
        assert_eq!(with_bonus.armor, 18, "плоский + процент к итогу");
        // kind=attr в derive не участвует (его применяет session).
        assert_eq!(
            with_bonus.damage_min, plain.damage_min,
            "attr не в параметрах"
        );

        let mut weapon = item(serde_json::json!({"dmg": "10..20"}), serde_json::json!({}));
        weapon.bonuses = Some(vec![ItemBonus {
            kind: "param".into(),
            id: "damage".into(),
            value: 2,
            pct: false,
        }]);
        let dmg = derive(&attrs, &[], &[weapon], 10);
        assert_eq!(dmg.damage_min, 17, "min: 10 + str/2 + 2");
        assert_eq!(dmg.damage_max, 27, "max: 20 + str/2 + 2");
    }
}
