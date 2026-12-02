//! Тик-луп мира (D31, M12.5): атаки персонажей и агрессивных мобов,
//! смерти, XP убийств (skills.md §2.3) и мана-реген (§2.4, конфиг
//! `[gameplay.magic.mana]`). Адресация событий — через реестр соединений
//! мира (§2.4: порядок внутри канала сохраняется).
//!
//! Разложено по фазам: `run` (цикл и применение плана), `combat` (план
//! боя, смерти, награды), `jobs` (работы, DoT, баффы), `expire`
//! (истечение сущностей), `plan` (структуры плана и события).

use ld2_protocol::names;

use ld2_protocol::evt::{
    CharStats, CombatEnd, CombatHit, CombatKind, CorpseCreated, EntityDespawn, EntityHp,
};
use ld2_protocol::types::Hp;
use serde_json::json;
use tracing::warn;

use crate::config::{CombatSection, SkillsSection};
use crate::state::SharedState;
use crate::world::World;

use super::plan::{event_text, push_event, push_text, KillXp, MobHit, Plan, RuneWork};

/// Базовые константы боевого тика.
const DEFAULT_ACCURACY: i64 = 80;
const MS_PER_SECOND: i64 = 1000;
const MS_PER_SECOND_F: f64 = 1000.0;
const RANDOM_BUF_LEN: usize = 8;
const PROFILE_WARRIOR: &str = "warrior";
const GENDER_MALE: &str = "male";
const SKILL_UNARMED: &str = "unarmed";
const EFFECT_BLEED: &str = "bleed";

/// M32: исход одного физического удара (без событий — их шлёт вызывающая
/// точка).
enum MeleeOutcome {
    Miss,
    Hit { damage: i64, parried: bool },
}

/// M32: бросок атаки персонажа по мобу: точность против уклонения,
/// затем урон листа, парирование моба (½) и плоская броня.
fn char_melee_outcome(
    world: &mut World,
    char_id: &str,
    target: &str,
    cfg: &CombatSection,
) -> MeleeOutcome {
    let combat = world
        .char_combat(char_id)
        .unwrap_or(crate::world::CharCombat {
            damage_min: cfg.base_damage,
            damage_max: cfg.base_damage,
            accuracy: DEFAULT_ACCURACY,
            dodge: 0,
            parry: 0,
            armor: 0,
            magic: 0,
            magic_defense: 0,
            ranged: false,
        });
    let (mob_armor, mob_dodge, mob_parry, _, _) = world.mob_defense(target);
    if !crate::systems::hit_rolls(combat.accuracy, mob_dodge, world.roll_pct()) {
        return MeleeOutcome::Miss;
    }
    let mut damage =
        crate::systems::roll_damage(combat.damage_min, combat.damage_max, world.roll01());
    let parried = world.roll_pct() < mob_parry as f64;
    if parried {
        damage = crate::systems::after_parry(damage);
    }
    // M48: бонус урона по категории монстра (знания/предметы).
    let damage = world.apply_char_vs(
        char_id,
        target,
        crate::systems::after_armor(damage, mob_armor),
    );
    MeleeOutcome::Hit { damage, parried }
}

/// M45: бросок магической атаки персонажа (посох/жезл): точность против
/// уклонения моба, урон `magic` (magic оружия + int/2) снижается только
/// магическим сопротивлением — броня и парирование не участвуют
/// (решение заказчика).
fn char_magic_outcome(world: &mut World, char_id: &str, target: &str) -> MeleeOutcome {
    let combat = world
        .char_combat(char_id)
        .unwrap_or(crate::world::CharCombat {
            damage_min: 0,
            damage_max: 0,
            accuracy: DEFAULT_ACCURACY,
            dodge: 0,
            parry: 0,
            armor: 0,
            magic: 0,
            magic_defense: 0,
            ranged: false,
        });
    let (_, mob_dodge, _, mob_resist, _) = world.mob_defense(target);
    if !crate::systems::hit_rolls(combat.accuracy, mob_dodge, world.roll_pct()) {
        return MeleeOutcome::Miss;
    }
    let damage = crate::systems::after_resist(combat.magic.max(1), mob_resist);
    // M48: бонус урона по категории монстра.
    let damage = world.apply_char_vs(char_id, target, damage);
    MeleeOutcome::Hit {
        damage,
        parried: false,
    }
}

/// M32: бросок атаки моба по персонажу: точность моба против уклонения
/// игрока, его парирование (½) и броня.
fn mob_melee_outcome(
    world: &mut World,
    mob_id: &str,
    victim: &str,
    damage_mult: f64,
) -> MeleeOutcome {
    let (_, _, _, _, mob_accuracy) = world.mob_defense(mob_id);
    let combat = world
        .char_combat(victim)
        .unwrap_or(crate::world::CharCombat {
            damage_min: 0,
            damage_max: 0,
            accuracy: DEFAULT_ACCURACY,
            dodge: 0,
            parry: 0,
            armor: 0,
            magic: 0,
            magic_defense: 0,
            ranged: false,
        });
    if !crate::systems::hit_rolls(mob_accuracy, combat.dodge, world.roll_pct()) {
        return MeleeOutcome::Miss;
    }
    let mut amount = ((world.mob_damage(mob_id) as f64) * damage_mult).round() as i64;
    let parried = world.roll_pct() < combat.parry as f64;
    if parried {
        amount = crate::systems::after_parry(amount);
    }
    MeleeOutcome::Hit {
        damage: crate::systems::after_armor(amount, combat.armor),
        parried,
    }
}

pub(super) fn plan_combat(
    world: &mut World,
    now_ms: i64,
    cfg: &CombatSection,
    skills_cfg: &SkillsSection,
) -> Plan {
    let mut plan = Plan::default();
    let attack_interval_ms = ((cfg.attack_interval_s * MS_PER_SECOND_F).round() as i64).max(1);

    plan_char_attacks(
        &mut plan,
        world,
        now_ms,
        cfg,
        skills_cfg,
        attack_interval_ms,
    );
    plan_bleed_ticks(&mut plan, world, now_ms, skills_cfg);
    plan_burn_ticks(&mut plan, world, now_ms, skills_cfg);
    plan_char_bleed_ticks(&mut plan, world, now_ms);
    plan_mob_attacks(&mut plan, world, now_ms, cfg, attack_interval_ms);

    plan
}
/// M37: кровотечение персонажа от приёмов мобов (Белый волк) —
/// раз в секунду урон через общий `MobHit` (HP/смерть/ярость).
fn plan_char_bleed_ticks(plan: &mut Plan, world: &mut World, now_ms: i64) {
    for (char_id, dps) in world.bleeding_chars(now_ms) {
        world.advance_char_bleed(&char_id, now_ms);
        if dps > 0 {
            plan.mob_hits.push(MobHit {
                char_id,
                amount: dps,
            });
        }
    }
}

fn plan_char_attacks(
    plan: &mut Plan,
    world: &mut World,
    now_ms: i64,
    cfg: &CombatSection,
    skills_cfg: &SkillsSection,
    attack_interval_ms: i64,
) {
    for (char_id, target, loc, next_at) in world.combat_list() {
        if now_ms < next_at {
            continue;
        }
        char_attack(
            plan,
            world,
            now_ms,
            cfg,
            skills_cfg,
            attack_interval_ms,
            &char_id,
            &target,
            &loc,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn char_attack(
    plan: &mut Plan,
    world: &mut World,
    now_ms: i64,
    cfg: &CombatSection,
    skills_cfg: &SkillsSection,
    attack_interval_ms: i64,
    char_id: &str,
    target: &str,
    loc: &str,
) {
    let char_id = char_id.to_string();
    let target = target.to_string();
    let loc = loc.to_string();
    // M17/F30g: период атаки — cooldown_s оружия, иначе конфиг.
    let interval = world.char_attack_ms(&char_id).unwrap_or(attack_interval_ms);
    world.set_next_attack(&char_id, now_ms + interval);

    // M45: цель в своей локации — любым оружием; в соседней — только
    // дистанционным (лук/посох/жезл); иначе бой окончен.
    let target_loc = world.mob_location(&target);
    let reachable = match &target_loc {
        Some(tl) if tl == &loc => true,
        Some(tl) => {
            world.char_combat(&char_id).is_some_and(|c| c.ranged) && world.are_adjacent(&loc, tl)
        }
        None => false,
    };
    if !reachable {
        world.end_combat(&char_id);
        push_event(
            plan,
            &char_id,
            names::EVT_COMBAT_END,
            &CombatEnd {
                reason: "цель недоступна".into(),
            },
        );
        return;
    }
    let target_loc = target_loc.unwrap_or_else(|| loc.clone());
    // Наблюдатели удара — в локации стрелка и в локации цели (соседняя).
    let spectators: Vec<String> = {
        let mut list = world.chars_in_location(&loc);
        for addr in world.chars_in_location(&target_loc) {
            if !list.contains(&addr) {
                list.push(addr);
            }
        }
        list
    };
    let mob_name = world
        .mob(&target)
        .map(|m| m.name.clone())
        .unwrap_or_default();
    let source_name = world.char_name(&char_id).unwrap_or_default();
    // M32: бой — реальный урон листа (оружие/навык/сила), точность,
    // уклон/парирование/броня моба (раньше били константой конфига).
    // M45: посох/жезл бьют магией (magic + int/2), цель теряет только
    // магическое сопротивление — броня и парирование не участвуют.
    let hits_as = world.char_hits_as(&char_id);
    let magic = world.char_combat(&char_id).map(|c| c.magic).unwrap_or(0);
    let is_magic = magic > 0;
    let outcome = if is_magic {
        char_magic_outcome(world, &char_id, &target)
    } else {
        char_melee_outcome(world, &char_id, &target, cfg)
    };
    let kind = if is_magic {
        CombatKind::Magic
    } else {
        CombatKind::Melee
    };
    let (damage, parried) = match outcome {
        MeleeOutcome::Miss => {
            let mk = |text: String| CombatHit {
                source: char_id.clone(),
                source_name: source_name.clone(),
                target: target.clone(),
                target_name: mob_name.clone(),
                kind,
                amount: 0,
                crit: false,
                miss: true,
                text,
                extra: Default::default(),
            };
            push_event(
                plan,
                &char_id,
                names::EVT_COMBAT_HIT,
                &mk(format!("Вы промахиваетесь по {mob_name}")),
            );
            for addr in &spectators {
                if addr == &char_id {
                    continue;
                }
                push_event(
                    plan,
                    addr,
                    names::EVT_COMBAT_HIT,
                    &mk(format!("{source_name} промахивается по {mob_name}")),
                );
            }
            return;
        }
        MeleeOutcome::Hit { damage, parried } => (damage, parried),
    };
    let Some(hp) = world.damage_mob(&target, damage) else {
        world.end_combat(&char_id);
        push_event(
            plan,
            &char_id,
            names::EVT_COMBAT_END,
            &CombatEnd {
                reason: "цель недоступна".into(),
            },
        );
        return;
    };
    // M17/F30e: нанесённый урон → ярость (применяется в tick_once).
    plan.char_hits.push((char_id.clone(), damage));
    let mob_max = world.mob_max_hp(&target);

    // M17/F30f: строка удара — «вы» атакующему, имя — наблюдателям;
    // «чем бьёт» — кэш экипированного оружия в мире.
    let mk_hit = |text: String| CombatHit {
        source: char_id.clone(),
        source_name: source_name.clone(),
        target: target.clone(),
        target_name: mob_name.clone(),
        kind,
        amount: damage,
        crit: false,
        miss: false,
        text,
        extra: Default::default(),
    };
    let parry_note = if parried {
        format!(" ({mob_name} парирует)")
    } else {
        String::new()
    };
    let hit_line = |to_caster: bool| {
        if is_magic {
            crate::combat_log::magic_hit_text(&source_name, &mob_name, hits_as, damage, to_caster)
        } else {
            format!(
                "{}{parry_note}",
                crate::combat_log::melee_hit_text(
                    &source_name,
                    &mob_name,
                    hits_as,
                    damage,
                    to_caster,
                )
            )
        }
    };
    push_event(
        plan,
        &char_id,
        names::EVT_COMBAT_HIT,
        &mk_hit(hit_line(true)),
    );
    for addr in &spectators {
        if addr == &char_id {
            continue;
        }
        push_event(plan, addr, names::EVT_COMBAT_HIT, &mk_hit(hit_line(false)));
    }
    // M45: HP цели — стрелку и наблюдателям обеих локаций (моб «рядом»).
    for addr in std::iter::once(&char_id).chain(spectators.iter()) {
        push_event(
            plan,
            addr,
            names::EVT_ENTITY_HP,
            &EntityHp {
                entity_id: target.clone(),
                hp: Hp {
                    cur: hp,
                    max: mob_max,
                },
                effects: Some(world.mob_effects(&target, now_ms)),
            },
        );
    }

    let (mob_hp, killed_by_rune) = rune_procs(
        plan,
        world,
        &char_id,
        &target,
        &target_loc,
        now_ms,
        hp,
        mob_max,
        &source_name,
        &mob_name,
        skills_cfg,
    );
    if mob_hp == 0 && !killed_by_rune {
        // Общий путь смерти моба (атака и заклинания, M12.5b).
        if let Some(kill) = mob_kill_effects(
            world,
            &mut plan.events,
            &target,
            &target_loc,
            &char_id,
            skills_cfg,
        ) {
            plan.xp.push(kill);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn rune_procs(
    plan: &mut Plan,
    world: &mut World,
    char_id: &str,
    target: &str,
    loc: &str,
    now_ms: i64,
    hp: i64,
    mob_max: i64,
    source_name: &str,
    mob_name: &str,
    skills_cfg: &SkillsSection,
) -> (i64, bool) {
    let char_id = char_id.to_string();
    let target = target.to_string();
    let loc = loc.to_string();
    let source_name = source_name.to_string();
    let mob_name = mob_name.to_string();
    // M18/F58d (ADR-012 §5): авто-приёмы рун — шанс при ударе
    // (кэш рун экипированного оружия); урон + отложенная работа
    // (расход зарядов, бафф) в `Plan::rune_work` — БД в `tick_once`.
    let mut mob_hp = hp;
    let mut killed_by_rune = false;
    if mob_hp > 0 {
        let procs = world.char_runes(&char_id).to_vec();
        for rune in procs {
            if rune.charges < rune.cost {
                continue; // нет зарядов → не срабатывает (ADR-012 §5)
            }
            let mut buf = [0u8; RANDOM_BUF_LEN];
            // [0,1): u64::MAX + 1.0 как знаменатель (иначе 1.0 ∈ диапазону).
            let roll = if getrandom::fill(&mut buf).is_ok() {
                (u64::from_le_bytes(buf) as f64) / (u64::MAX as f64 + 1.0)
            } else {
                1.0 // нет CSPRNG → не срабатывает
            };
            if !crate::systems::rune_proc_roll(rune.chance, roll) {
                continue;
            }
            // Сработало: заряды — сразу в кэш, БД/бафф — в tick_once.
            let new_charges = rune.charges - rune.cost;
            world.spend_char_rune(&char_id, rune.socket_index, new_charges);
            plan.rune_work.push(RuneWork {
                char_id: char_id.clone(),
                staff_uid: rune.staff_uid.clone(),
                socket_index: rune.socket_index,
                new_charges,
                buff: rune.buff.clone(),
            });
            // M18/F58d: эффект на цель (стен/кровотечение/корни) —
            // состояние мира, применяется сразу в плане.
            if let Some(effect) = &rune.effect {
                world.apply_rune_effect(&target, effect, &char_id, now_ms);
            }
            let Some(new_hp) = world.damage_mob(&target, rune.damage) else {
                break; // цель исчезла
            };
            mob_hp = new_hp;
            // Строка рунного удара — как при касте (§8).
            let rune_hit = |text: String| CombatHit {
                source: char_id.clone(),
                source_name: source_name.clone(),
                target: target.clone(),
                target_name: mob_name.clone(),
                kind: CombatKind::Rune,
                amount: rune.damage,
                crit: false,
                miss: false,
                text,
                extra: Default::default(),
            };
            push_event(
                plan,
                &char_id,
                names::EVT_COMBAT_HIT,
                &rune_hit(crate::combat_log::spell_hit_text(
                    &rune.spell,
                    &source_name,
                    &mob_name,
                    rune.damage,
                    true,
                )),
            );
            for addr in world.chars_in_location(&loc) {
                if addr == char_id {
                    continue;
                }
                push_event(
                    plan,
                    &addr,
                    names::EVT_COMBAT_HIT,
                    &rune_hit(crate::combat_log::spell_hit_text(
                        &rune.spell,
                        &source_name,
                        &mob_name,
                        rune.damage,
                        false,
                    )),
                );
            }
            push_event(
                plan,
                &char_id,
                names::EVT_ENTITY_HP,
                &EntityHp {
                    entity_id: target.clone(),
                    hp: Hp {
                        cur: mob_hp,
                        max: mob_max,
                    },
                    effects: Some(world.mob_effects(&target, now_ms)),
                },
            );
            if mob_hp == 0 {
                // Руна добила — общий путь смерти (M12.5b).
                killed_by_rune = true;
                if let Some(kill) =
                    mob_kill_effects(world, &mut plan.events, &target, &loc, &char_id, skills_cfg)
                {
                    plan.xp.push(kill);
                }
                break;
            }
        }
    }

    (mob_hp, killed_by_rune)
}

fn plan_bleed_ticks(plan: &mut Plan, world: &mut World, now_ms: i64, skills_cfg: &SkillsSection) {
    for (mob_id, dps, _next_at, src) in world.bleeding_mobs(now_ms) {
        let Some((loc, mob_name)) = world.mob_loc_name(&mob_id) else {
            continue;
        };
        world.advance_bleed_tick(&mob_id, now_ms);
        let Some(hp) = world.damage_mob(&mob_id, dps) else {
            continue;
        };
        // Строка DoT — всем в локации.
        let dot_hit = CombatHit {
            source: src.clone().unwrap_or_default(),
            source_name: src
                .as_ref()
                .and_then(|id| world.char_name(id))
                .unwrap_or_default(),
            target: mob_id.clone(),
            target_name: mob_name.clone(),
            kind: CombatKind::Rune,
            amount: dps,
            crit: false,
            miss: false,
            text: format!("{mob_name} кровоточит: **{dps}**"),
            extra: Default::default(),
        };
        for addr in world.chars_in_location(&loc) {
            push_event(plan, &addr, names::EVT_COMBAT_HIT, &dot_hit);
        }
        push_event(
            plan,
            &src.clone().unwrap_or_default(),
            names::EVT_ENTITY_HP,
            &EntityHp {
                entity_id: mob_id.clone(),
                hp: Hp {
                    cur: hp,
                    max: world.mob_max_hp(&mob_id),
                },
                effects: Some(world.mob_effects(&mob_id, now_ms)),
            },
        );
        if hp == 0 {
            // Добил DoT — XP и квесты источнику руны.
            if let Some(attacker) = src.as_deref() {
                if let Some(kill) =
                    mob_kill_effects(world, &mut plan.events, &mob_id, &loc, attacker, skills_cfg)
                {
                    plan.xp.push(kill);
                }
            }
        }
    }
}

fn plan_burn_ticks(plan: &mut Plan, world: &mut World, now_ms: i64, skills_cfg: &SkillsSection) {
    for (mob_id, dps, src) in world.burning_mobs(now_ms) {
        let Some((loc, mob_name)) = world.mob_loc_name(&mob_id) else {
            continue;
        };
        world.advance_burn_tick(&mob_id, now_ms);
        let Some(hp) = world.damage_mob(&mob_id, dps) else {
            continue;
        };
        let dot_hit = CombatHit {
            source: src.clone().unwrap_or_default(),
            source_name: src
                .as_ref()
                .and_then(|id| world.char_name(id))
                .unwrap_or_default(),
            target: mob_id.clone(),
            target_name: mob_name.clone(),
            kind: CombatKind::Rune,
            amount: dps,
            crit: false,
            miss: false,
            text: format!("{mob_name} горит: **{dps}**"),
            extra: Default::default(),
        };
        for addr in world.chars_in_location(&loc) {
            push_event(plan, &addr, names::EVT_COMBAT_HIT, &dot_hit);
        }
        push_event(
            plan,
            &src.clone().unwrap_or_default(),
            names::EVT_ENTITY_HP,
            &EntityHp {
                entity_id: mob_id.clone(),
                hp: Hp {
                    cur: hp,
                    max: world.mob_max_hp(&mob_id),
                },
                effects: Some(world.mob_effects(&mob_id, now_ms)),
            },
        );
        if hp == 0 {
            // Добил горение — XP источнику руны.
            if let Some(attacker) = src.as_deref() {
                if let Some(kill) =
                    mob_kill_effects(world, &mut plan.events, &mob_id, &loc, attacker, skills_cfg)
                {
                    plan.xp.push(kill);
                }
            }
        }
    }
}

/// M45: бросок магической атаки моба по стрелку из соседней локации:
/// точность моба против уклонения персонажа, урон снижает магическая
/// защита (плоско), броня/парирование не участвуют.
fn mob_magic_outcome(
    world: &mut World,
    mob_id: &str,
    victim: &str,
    damage_mult: f64,
) -> MeleeOutcome {
    let (_, _, _, _, mob_accuracy) = world.mob_defense(mob_id);
    let combat = world
        .char_combat(victim)
        .unwrap_or(crate::world::CharCombat {
            damage_min: 0,
            damage_max: 0,
            accuracy: DEFAULT_ACCURACY,
            dodge: 0,
            parry: 0,
            armor: 0,
            magic: 0,
            magic_defense: 0,
            ranged: false,
        });
    if !crate::systems::hit_rolls(mob_accuracy, combat.dodge, world.roll_pct()) {
        return MeleeOutcome::Miss;
    }
    let amount = ((world.mob_damage(mob_id) as f64) * damage_mult).round() as i64;
    MeleeOutcome::Hit {
        damage: crate::systems::after_armor(amount, combat.magic_defense),
        parried: false,
    }
}

/// M45: дальний моб отвечает стрелку, не сходя с места (дракон из
/// соседней локации). События — обеим локациям: стрелок видит удар,
/// его соседи — бар атаки моба «рядом».
#[allow(clippy::too_many_arguments)]
fn mob_ranged_attack(
    plan: &mut Plan,
    world: &mut World,
    now_ms: i64,
    cfg: &CombatSection,
    attack_interval_ms: i64,
    mob_id: &str,
    mob_loc: &str,
    victim: &str,
    victim_loc: &str,
) {
    let interval_ms = crate::systems::mob_attack_interval(
        attack_interval_ms + world.mob_attack_speed(mob_id),
        1.0,
        (cfg.min_attack_interval_s * MS_PER_SECOND_F).round() as i64,
    );
    world.set_mob_next_attack(mob_id, now_ms + interval_ms);
    world.set_mob_attack_interval(mob_id, interval_ms);
    world.set_mob_target(mob_id, victim);
    let mob_name = world
        .mob(mob_id)
        .map(|m| m.name.clone())
        .unwrap_or_default();
    let victim_name = world.char_name(victim).unwrap_or_default();
    let spectators: Vec<String> = {
        let mut list = world.chars_in_location(mob_loc);
        for addr in world.chars_in_location(victim_loc) {
            if !list.contains(&addr) {
                list.push(addr);
            }
        }
        list
    };
    match mob_magic_outcome(world, mob_id, victim, 1.0) {
        MeleeOutcome::Miss => {
            push_event(
                plan,
                victim,
                names::EVT_COMBAT_HIT,
                &CombatHit {
                    source: mob_id.to_string(),
                    source_name: mob_name.clone(),
                    target: victim.to_string(),
                    target_name: victim_name,
                    kind: CombatKind::Magic,
                    amount: 0,
                    crit: false,
                    miss: true,
                    text: format!("{mob_name} бьёт магией и промахивается"),
                    extra: Default::default(),
                },
            );
        }
        MeleeOutcome::Hit { damage, .. } => {
            for addr in &spectators {
                let text = if addr == victim {
                    format!("{mob_name} бьёт вас магией: **{damage}**")
                } else {
                    format!("{mob_name} бьёт {victim_name} магией: **{damage}**")
                };
                push_event(
                    plan,
                    addr,
                    names::EVT_COMBAT_HIT,
                    &CombatHit {
                        source: mob_id.to_string(),
                        source_name: mob_name.clone(),
                        target: victim.to_string(),
                        target_name: victim_name.clone(),
                        kind: CombatKind::Magic,
                        amount: damage,
                        crit: false,
                        miss: false,
                        text,
                        extra: Default::default(),
                    },
                );
            }
            plan.mob_hits.push(MobHit {
                char_id: victim.to_string(),
                amount: damage,
            });
        }
    }
    for addr in &spectators {
        push_event(
            plan,
            addr,
            names::EVT_MOB_ATTACK,
            &ld2_protocol::evt::MobAttack {
                entity_id: mob_id.to_string(),
                next_attack_at: now_ms + interval_ms,
                interval_ms,
            },
        );
    }
}

fn plan_mob_attacks(
    plan: &mut Plan,
    world: &mut World,
    now_ms: i64,
    cfg: &CombatSection,
    attack_interval_ms: i64,
) {
    let mut targets: Vec<(String, String)> = Vec::new();
    for loc in world.locations_with_players() {
        let mut mobs = world.aggro_mobs_in(&loc);
        // M37: моб, выбранный целью боя, отвечает даже без `aggro`
        // (элита Белый волк); дедуп с агрессивными.
        for mob in world.combat_mobs_in(&loc) {
            if !mobs.contains(&mob) {
                mobs.push(mob);
            }
        }
        for mob in mobs {
            targets.push((mob, loc.clone()));
        }
    }
    // M45: мобы, которых обстреливают из соседней локации. Дальний
    // (content `combat.ranged`, напр. дракон) отвечает на месте; ближний
    // бежит в локацию стрелка — спавн/деспавн видят обе локации.
    let retaliation = world.ranged_attackers();
    for (mob_id, mob_loc, attacker, attacker_loc) in retaliation {
        if world.mob_next_attack(&mob_id).unwrap_or(0) > now_ms {
            continue;
        }
        if world.mob_stunned(&mob_id, now_ms) {
            continue;
        }
        if world.mob_ranged(&mob_id) {
            mob_ranged_attack(
                plan,
                world,
                now_ms,
                cfg,
                attack_interval_ms,
                &mob_id,
                &mob_loc,
                &attacker,
                &attacker_loc,
            );
            continue;
        }
        // M45b: в охраняемую зону монстр не заходит — ближний моб
        // остаётся на месте (стрелок в безопасной локации).
        if world.is_guarded(&attacker_loc) {
            continue;
        }
        let moved = world.move_mob(&mob_id, &attacker_loc);
        if !moved {
            continue;
        }
        // События перехода: деспавн у старых наблюдателей, спавн у новых.
        let mob_name = world
            .mob(&mob_id)
            .map(|m| m.name.clone())
            .unwrap_or_default();
        let entity = world.mob(&mob_id).map(|m| m.entity());
        for loc in std::iter::once(mob_loc.clone()).chain(world.neighbors(&mob_loc).to_vec()) {
            for addr in world.chars_in_location(&loc) {
                push_event(
                    plan,
                    &addr,
                    names::EVT_ENTITY_DESPAWN,
                    &EntityDespawn {
                        entity_id: mob_id.clone(),
                        location_id: mob_loc.clone(),
                        kind: Some(ld2_protocol::types::EntityKind::Monster),
                        picked_by: None,
                        picked_gender: None,
                        text: Some(format!("{mob_name} убегает к вам")),
                    },
                );
            }
        }
        if let Some(entity) = entity {
            for loc in
                std::iter::once(attacker_loc.clone()).chain(world.neighbors(&attacker_loc).to_vec())
            {
                for addr in world.chars_in_location(&loc) {
                    push_event(
                        plan,
                        &addr,
                        names::EVT_ENTITY_SPAWN,
                        &ld2_protocol::evt::EntitySpawn {
                            entity: entity.clone(),
                            location_id: attacker_loc.clone(),
                            text: Some(format!("{mob_name} прибегает к вам")),
                        },
                    );
                }
            }
        }
        // Дальше моб бьёт как обычный ближний — следующий тик.
        world.set_mob_next_attack(&mob_id, 0);
    }
    for (mob_id, loc) in targets {
        if world.mob_next_attack(&mob_id).unwrap_or(0) > now_ms {
            continue;
        }
        // M18/F58d: стан руной — моб не атакует, пока не истёк.
        if world.mob_stunned(&mob_id, now_ms) {
            continue;
        }
        // M25: босс — вступление в бой и переход фазы по времени боя;
        // смена фазы → событие всем в локации (глиф в списке монстров).
        if let Some((_, true)) = world.boss_tick(&mob_id, now_ms) {
            if let Some(state) = world.boss_state(&mob_id) {
                for addr in world.chars_in_location(&loc) {
                    push_event(
                        plan,
                        &addr,
                        names::EVT_MOB_PHASE,
                        &ld2_protocol::evt::MobPhase {
                            entity_id: mob_id.clone(),
                            phase: state.phase,
                            name: state.name.clone(),
                            glyph: state.glyph.clone(),
                        },
                    );
                }
            }
        }
        let (damage_mult, interval_mult) = world.boss_phase_mult(&mob_id, now_ms);
        // M25: интервал — (база конфига + замедление моба
        // `attack_speed`, мс) × множитель фазы/баффа, но не ниже
        // настройки сервера min_attack_interval_s («минимальная
        // скорость атаки») — крупные мобы бьют редко даже в поздних
        // фазах.
        let interval_ms = crate::systems::mob_attack_interval(
            attack_interval_ms + world.mob_attack_speed(&mob_id),
            interval_mult,
            (cfg.min_attack_interval_s * MS_PER_SECOND_F).round() as i64,
        );
        world.set_mob_next_attack(&mob_id, now_ms + interval_ms);
        world.set_mob_attack_interval(&mob_id, interval_ms);
        if apply_boss_skill(plan, world, now_ms, &loc, &mob_id, damage_mult) {
            continue;
        }

        let Some(victim) = world.chars_in_location(&loc).into_iter().next() else {
            continue;
        };
        // M25: цель атаки — для строки «атакует вас/имя» в списке.
        world.set_mob_target(&mob_id, &victim);
        let mob_name = world
            .mob(&mob_id)
            .map(|m| m.name.clone())
            .unwrap_or_default();
        let victim_name = world.char_name(&victim).unwrap_or_default();
        // M32: точность моба против уклонения персонажа; парирование —
        // половина урона, броня персонажа — плоское снижение.
        let (amount, parried) = match mob_melee_outcome(world, &mob_id, &victim, damage_mult) {
            MeleeOutcome::Miss => {
                push_event(
                    plan,
                    &victim,
                    names::EVT_COMBAT_HIT,
                    &CombatHit {
                        source: mob_id.clone(),
                        source_name: mob_name.clone(),
                        target: victim.clone(),
                        target_name: victim_name,
                        kind: CombatKind::Melee,
                        amount: 0,
                        crit: false,
                        miss: true,
                        text: format!("{mob_name} промахивается по вам"),
                        extra: Default::default(),
                    },
                );
                // Бар атаки обновляем и при промахе — моб всё равно бил.
                for addr in world.chars_in_location(&loc) {
                    push_event(
                        plan,
                        &addr,
                        names::EVT_MOB_ATTACK,
                        &ld2_protocol::evt::MobAttack {
                            entity_id: mob_id.clone(),
                            next_attack_at: now_ms + interval_ms,
                            interval_ms,
                        },
                    );
                }
                continue;
            }
            MeleeOutcome::Hit { damage, parried } => (damage, parried),
        };
        if amount <= 0 {
            continue;
        }
        let parry_note = if parried {
            " (вы парируете)"
        } else {
            ""
        };
        push_event(
            plan,
            &victim,
            names::EVT_COMBAT_HIT,
            &CombatHit {
                source: mob_id.clone(),
                source_name: mob_name.clone(),
                target: victim.clone(),
                target_name: victim_name,
                kind: CombatKind::Melee,
                amount,
                crit: false,
                miss: false,
                text: format!("{mob_name} бьёт вас: **{amount}**{parry_note}"),
                extra: Default::default(),
            },
        );
        // M25: бар атаки — клиент узнаёт срок следующей атаки.
        for addr in world.chars_in_location(&loc) {
            push_event(
                plan,
                &addr,
                names::EVT_MOB_ATTACK,
                &ld2_protocol::evt::MobAttack {
                    entity_id: mob_id.clone(),
                    next_attack_at: now_ms + interval_ms,
                    interval_ms,
                },
            );
        }
        plan.mob_hits.push(MobHit {
            char_id: victim,
            amount,
        });
    }
}

/// События смерти моба (деспан/труп всем в локации + бой окончен) и XP
/// убийства — общий путь для атаки и заклинаний (M12.5b). События — в
/// `plan`, XP — возвращается.
pub(crate) fn mob_kill_effects(
    world: &mut World,
    plan: &mut Vec<(String, String)>,
    target: &str,
    loc: &str,
    attacker: &str,
    skills_cfg: &SkillsSection,
) -> Option<KillXp> {
    // M29 (заказчик): гибель моба — строка «{имя} погиб» всем в локации
    // (имя — до kill_mob, тот удаляет моба из реестра).
    let mob_name = world
        .mob(target)
        .map(|m| m.name.clone())
        .unwrap_or_default();
    let died = crate::session::presence::died_line(&mob_name, GENDER_MALE);
    let difficulty = world.mob(target).map(|m| m.difficulty).unwrap_or(1);
    let category = world.mob_category(target).to_string();
    let amount = skills_cfg.kill_xp_base + difficulty * skills_cfg.kill_xp_per_difficulty;
    let corpse_id = world.kill_mob(target, attacker);
    // M45: гибель видят и соседние локации (моб был «рядом» в списке);
    // труп создаётся только в локации моба.
    let watchers: Vec<String> = {
        let mut list = world.chars_in_location(loc);
        for n in world.neighbors(loc).to_vec() {
            for addr in world.chars_in_location(&n) {
                if !list.contains(&addr) {
                    list.push(addr);
                }
            }
        }
        list
    };
    let here = world.chars_in_location(loc);
    for addr in watchers {
        push_text(
            plan,
            &addr,
            names::EVT_ENTITY_DESPAWN,
            &EntityDespawn {
                entity_id: target.to_string(),
                location_id: loc.to_string(),
                kind: Some(ld2_protocol::types::EntityKind::Monster),
                picked_by: None,
                picked_gender: None,
                text: Some(died.clone()),
            },
        );
        if !here.contains(&addr) {
            continue;
        }
        if let Some(corpse_id) = &corpse_id {
            if let Some(corpse) = world.corpse(corpse_id) {
                let loot_count = corpse.loot.iter().filter(|l| l.is_some()).count() as u32;
                push_text(
                    plan,
                    &addr,
                    names::EVT_CORPSE_CREATED,
                    &CorpseCreated {
                        entity: corpse.entity(),
                        loot_count,
                    },
                );
            }
        }
    }
    world.end_combat(attacker);
    push_text(
        plan,
        attacker,
        names::EVT_COMBAT_END,
        &CombatEnd {
            reason: "цель уничтожена".into(),
        },
    );
    Some(KillXp {
        char_id: attacker.to_string(),
        amount,
        skill: None,
        category,
        target: Some(target.to_string()),
    })
}

/// Урон моба персонажу (БД, D27): урон → `evt/char/stats`; 0 hp → общий
/// M17/F30e: прирост ярости воина за нанесённый урон — БД + патч mp
/// адресату; не-воин/без изменений → `None`.
pub(super) async fn apply_rage_dealt(
    state: &SharedState,
    char_id: &str,
    damage: i64,
) -> Option<(String, String)> {
    let row = crate::db::characters::get(&state.pool, char_id)
        .await
        .ok()
        .flatten()?;
    let res = &state.config.gameplay.resource;
    let profile = row.profile.as_str();
    let gain = crate::systems::rage_gain(res, profile, damage);
    if gain <= 0 {
        return None;
    }
    let max = crate::systems::resource_max(profile, res, i64::from(row.mp_max));
    let cur = i64::from(row.mp_cur).min(max);
    let new = (cur + gain).min(max);
    if new <= cur {
        return None;
    }
    if let Err(e) = crate::db::characters::set_mp(&state.pool, char_id, new as i32).await {
        warn!("ярость (нанесённый урон {char_id}): {e}");
        return None;
    }
    let mut patch = serde_json::Map::new();
    patch.insert("mp".into(), json!({ "cur": new, "max": max }));
    let text = crate::session::event_text(
        names::EVT_CHAR_STATS,
        None,
        serde_json::to_value(CharStats { patch }).unwrap_or_default(),
    );
    Some((char_id.to_string(), text))
}

/// поток смерти ФР-06 + синхронизация позиции в мире.
pub(super) async fn apply_mob_hit(state: &SharedState, hit: &MobHit) -> Vec<(String, String)> {
    // M24: «режим бога» — урон не применяется вовсе: ни смерти, ни
    // потери лута, ни ярости за полученный урон.
    {
        let world = state.world.lock().expect("мир");
        if world.is_god(&hit.char_id) {
            return Vec::new();
        }
    }
    // M24/M39: урон прерывает разделку или сбор ресурса — итог
    // `evt/harvest/result` (skin → «шкура испорчена», gather — отмена).
    let harvest_evt = super::jobs::interrupt_on_hit(state, &hit.char_id);
    let pool = &state.pool;
    let row = match crate::db::characters::get(pool, &hit.char_id).await {
        Ok(Some(row)) => row,
        Ok(None) => return Vec::new(),
        Err(e) => {
            warn!("тик (персонаж {}): {e}", hit.char_id);
            return Vec::new();
        }
    };
    // R14: атомарный относительный урон — GREATEST(0, hp_cur - урон)
    // с RETURNING; абсолютная запись (как и зелье) теряла урон/лечение
    // при параллельном применении.
    let (hp_cur, hp_max) =
        match crate::db::characters::damage_hp(pool, &hit.char_id, hit.amount).await {
            Ok(Some(pair)) => pair,
            Ok(None) => return Vec::new(), // персонаж исчез (смерть параллельно)
            Err(e) => {
                warn!("тик (hp {}): {e}", hit.char_id);
                return Vec::new();
            }
        };
    // M43: урон очищает очередь крафта и возвращает входы.
    let queue_evt = crate::tick::cancel_queue(state, &hit.char_id, "damage").await;
    if hp_cur == 0 {
        // Смерть: позиция после респауна — источник истины для мира.
        let mut events = crate::death::kill_character(state, &hit.char_id).await;
        if let Ok(Some(row)) = crate::db::characters::get(pool, &hit.char_id).await {
            let mut world = state.world.lock().expect("мир");
            world.set_char_location(&hit.char_id, &row.location_id);
            world.end_combat(&hit.char_id);
            world.clear_char_bleed(&hit.char_id);
        }
        // M24: прерванная уроном разделка — итог клиенту и при смерти.
        if let Some(text) = harvest_evt {
            events.push((hit.char_id.clone(), text));
        }
        if let Some(evs) = queue_evt {
            events.extend(evs.into_iter().map(|text| (hit.char_id.clone(), text)));
        }
        return events;
    }
    let mut patch = serde_json::Map::new();
    patch.insert("hp".into(), json!({ "cur": hp_cur, "max": hp_max }));
    // M17/F30e: ярость воина за полученный урон — в тот же патч mp.
    if row.profile == PROFILE_WARRIOR {
        let res = &state.config.gameplay.resource;
        let max = crate::systems::resource_max(PROFILE_WARRIOR, res, i64::from(row.mp_max));
        let cur = i64::from(row.mp_cur).min(max);
        let new = (cur + crate::systems::rage_gain(res, PROFILE_WARRIOR, hit.amount)).min(max);
        if new > cur {
            match crate::db::characters::set_mp(pool, &hit.char_id, new as i32).await {
                Ok(()) => {
                    patch.insert("mp".into(), json!({ "cur": new, "max": max }));
                }
                Err(e) => warn!("ярость (полученный урон {}): {e}", hit.char_id),
            }
        }
    }
    let text = crate::session::event_text(
        names::EVT_CHAR_STATS,
        None,
        serde_json::to_value(CharStats { patch }).unwrap_or_default(),
    );
    let mut out = vec![(hit.char_id.clone(), text)];
    // M24: итог прерванной разделки — следом за патчем характеристик.
    if let Some(text) = harvest_evt {
        out.push((hit.char_id.clone(), text));
    }
    if let Some(evs) = queue_evt {
        out.extend(evs.into_iter().map(|text| (hit.char_id.clone(), text)));
    }
    out
}

/// Применить XP убийства: навык оружия персонажа (экипировка → `item_defs.skill`,
/// иначе `unarmed`) либо заданная школа (заклинания); ранг — с ограничением
/// гейтов (systems::apply_kill_xp). `Some(text)` — событие `evt/char/xp`.
pub(crate) async fn grant_kill_xp(state: &SharedState, work: &KillXp) -> Option<String> {
    let pool = &state.pool;
    let skill_id = match &work.skill {
        Some(skill) => skill.clone(),
        None => {
            // Навык: экипированное оружие с `skill` (skills.md §2.3).
            sqlx::query_scalar(
                "SELECT COALESCE( \
                    (SELECT d.skill FROM items i \
                     JOIN item_defs d ON d.id = i.def_id \
                     WHERE i.character_id = $1 AND i.equipped_slot IS NOT NULL \
                       AND d.skill IS NOT NULL \
                     ORDER BY i.created_at LIMIT 1), \
                    'unarmed')",
            )
            .bind(&work.char_id)
            .fetch_one(pool)
            .await
            .unwrap_or_else(|e| {
                warn!("тик (навык оружия {}): {e}", work.char_id);
                SKILL_UNARMED.to_string()
            })
        }
    };

    let (xp, rank, max_attr, total_xp, char_name, gender, attrs, mp_max) = match (
        crate::db::skills::learned_one(pool, &work.char_id, &skill_id).await,
        crate::db::characters::get(pool, &work.char_id).await,
    ) {
        (Ok(learned), Ok(Some(row))) => {
            let attrs: std::collections::BTreeMap<String, i64> =
                serde_json::from_value(row.attrs).unwrap_or_default();
            let max_attr = attrs.values().max().copied().unwrap_or(0);
            let (xp, rank) = learned.unwrap_or((0, 0));
            (
                xp,
                rank,
                max_attr,
                row.total_xp,
                row.name,
                row.gender,
                attrs,
                row.mp_max,
            )
        }
        (Err(e), _) | (_, Err(e)) => {
            warn!("тик (XP {}): {e}", work.char_id);
            return None;
        }
        _ => return None,
    };

    // M33: премиум-аккаунт — +50 % опыта (навык и уровень персонажа).
    let premium =
        crate::db::accounts::premium_for_char(pool, &work.char_id, crate::time::now_epoch())
            .await
            .unwrap_or_else(|e| {
                warn!("премиум (XP {}): {e}", work.char_id);
                false
            });
    let gain = if premium {
        crate::systems::premium_gain(work.amount, state.config.gameplay.premium.xp_mult)
    } else {
        work.amount
    };

    // M31: уровень после начисления — им же ограничен ранг навыка
    // (не более 2 за уровень), он же нужен для анонса level-up.
    let level_cfg = &state.config.gameplay.level;
    let (old_level, ..) = crate::systems::level_for_total(total_xp, level_cfg);
    let (level_after, ..) = crate::systems::level_for_total(total_xp + gain.max(0), level_cfg);

    // M48: знания о монстрах — 20 % опыта убийства идут в «Знание
    // монстров» (все категории) или «Знание животных» (животные);
    // ранг знания даёт +2 % урона по категории (professions.md §10.3).
    grant_lore_xp(state, work, gain, level_after, max_attr).await;

    // M15/F24: общий опыт растёт при каждом убийстве — даже когда
    // навык на гейте и его XP не изменился.
    if work.amount > 0 {
        if let Err(e) = crate::db::characters::add_total_xp(pool, &work.char_id, gain).await {
            warn!("тик (total_xp {}): {e}", work.char_id);
        }
        // M22: новый уровень персонажа — анонс в локации (своему
        // персонажу клиент пишет «Вы получили…» по char_id).
        if level_after > old_level {
            // M30: максимум HP растёт с уровнем (character-params.md
            // §2.1) — пересчёт кэша колонки + границ текущего значения.
            let hp_max = crate::stats::max_hp(&attrs, level_after, &state.config);
            if let Err(e) =
                crate::db::characters::set_max(pool, &work.char_id, hp_max, i64::from(mp_max)).await
            {
                warn!("set_max (level-up {}): {e}", work.char_id);
            }
            let payload = ld2_protocol::evt::CharLevelUp {
                char_id: work.char_id.clone(),
                name: char_name.clone(),
                gender: gender.clone(),
                level: level_after,
            };
            let text = crate::session::event_text(
                names::EVT_CHAR_LEVEL_UP,
                None,
                serde_json::to_value(payload).unwrap_or_default(),
            );
            if !text.is_empty() {
                let world = state.world.lock().expect("мир");
                if let Some(loc) = world.char_location(&work.char_id) {
                    for addr in world.chars_in_location(&loc) {
                        world.send_to_char(&addr, text.clone());
                    }
                }
            }
        }
    }

    // M31: потолок ранга боевых/защитных/магических навыков — не более
    // 2 за уровень персонажа; группа берётся из контента (skills.md §3).
    let group = match crate::db::skills::content_skill(pool, &skill_id).await {
        Ok(Some(row)) => row.skill_group,
        Ok(None) => String::new(),
        Err(e) => {
            warn!("тик (группа навыка {skill_id}): {e}");
            String::new()
        }
    };
    let rank_cap = crate::systems::skill_rank_cap(&state.config.skills, &group, level_after);
    let (new_xp, new_rank) =
        crate::systems::apply_kill_xp(xp, rank, gain, &state.config.skills, max_attr, rank_cap);
    if new_xp == xp && new_rank == rank {
        return None; // без изменений — не пишем
    }
    if let Err(e) =
        crate::db::skills::grant_tx(pool, &work.char_id, &skill_id, new_xp, new_rank).await
    {
        warn!("тик (XP-вклад {}): {e}", work.char_id);
        return None;
    }
    // evt/char/xp — навыку; pool_left не трогаем (вклад идёт напрямую).
    let need = crate::systems::xp_to_next(new_rank.max(0) as u32, &state.config.skills);
    Some(event_text(
        names::EVT_CHAR_XP,
        &ld2_protocol::evt::CharXp {
            skill_id,
            amount: gain,
            skill_xp: new_xp,
            rank: Some(new_rank.max(0) as u32),
            xp_to_next: Some(need),
            pool_left: None,
        },
    ))
}

/// M48: опыт знания о монстрах за убийство (20 % от опыта убийства).
/// «Знание монстров» (bestiary) растёт за все категории, «Знание
/// животных» (animal_lore) — только за животных; при росте ранга
/// кэш мира получает +2 % урона по соответствующей категории.
async fn grant_lore_xp(
    state: &SharedState,
    work: &KillXp,
    gain: i64,
    level_after: u32,
    max_attr: i64,
) {
    let pool = &state.pool;
    let (skill_id, vs_key) = if work.category == "animal" {
        ("animal_lore", "animal")
    } else {
        ("bestiary", "all")
    };
    let group = match crate::db::skills::content_skill(pool, skill_id).await {
        Ok(Some(row)) => row.skill_group,
        Ok(None) => return,
        Err(e) => {
            warn!("тик (знание {skill_id}): {e}");
            return;
        }
    };
    let (xp, rank) = match crate::db::skills::learned_one(pool, &work.char_id, skill_id).await {
        Ok(Some((xp, rank))) => (xp, rank),
        Ok(None) => (0, 0),
        Err(e) => {
            warn!("тик (XP знания {skill_id}): {e}");
            return;
        }
    };
    let lore_gain = (gain / 5).max(1);
    let rank_cap = crate::systems::skill_rank_cap(&state.config.skills, &group, level_after);
    let (new_xp, new_rank) = crate::systems::apply_kill_xp(
        xp,
        rank,
        lore_gain,
        &state.config.skills,
        max_attr,
        rank_cap,
    );
    if new_xp == xp && new_rank == rank {
        return;
    }
    if let Err(e) =
        crate::db::skills::grant_tx(pool, &work.char_id, skill_id, new_xp, new_rank).await
    {
        warn!("тик (XP знания {}): {e}", work.char_id);
        return;
    }
    let delta = i64::from(new_rank - rank) * crate::stats::LORE_DAMAGE_PCT_PER_RANK;
    if delta != 0 {
        state
            .world
            .lock()
            .expect("мир")
            .bump_char_vs(&work.char_id, vs_key, delta);
    }
    let need = crate::systems::xp_to_next(new_rank.max(0) as u32, &state.config.skills);
    let text = event_text(
        names::EVT_CHAR_XP,
        &ld2_protocol::evt::CharXp {
            skill_id: skill_id.to_string(),
            amount: lore_gain,
            skill_xp: new_xp,
            rank: Some(new_rank.max(0) as u32),
            xp_to_next: Some(need),
            pool_left: None,
        },
    );
    if !text.is_empty() {
        state
            .world
            .lock()
            .expect("мир")
            .send_to_char(&work.char_id, text);
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_boss_skill(
    plan: &mut Plan,
    world: &mut World,
    now_ms: i64,
    loc: &str,
    mob_id: &str,
    damage_mult: f64,
) -> bool {
    let mob_id = mob_id.to_string();
    let loc = loc.to_string();
    // M25: навыки босса — каст (подготовка: босс не атакует) либо
    // применение мгновенного/готового каста.
    let (skill_tick, casting) = world.boss_skill_tick(&mob_id, now_ms);
    let boss_name = world
        .mob(&mob_id)
        .map(|m| m.name.clone())
        .unwrap_or_default();
    match &skill_tick {
        crate::world::BossSkillTick::Started(skill) => {
            for addr in world.chars_in_location(&loc) {
                push_event(
                    plan,
                    &addr,
                    names::EVT_MOB_CAST,
                    &ld2_protocol::evt::MobCast {
                        entity_id: mob_id.clone(),
                        source_name: boss_name.clone(),
                        name: skill.name.clone(),
                        glyph: skill.glyph.clone(),
                        ends_at: now_ms + skill.cast_s.max(1) * MS_PER_SECOND,
                    },
                );
            }
        }
        crate::world::BossSkillTick::Applied(skill) => {
            let skill_damage = ((skill.damage as f64) * damage_mult).round() as i64;
            for addr in world.chars_in_location(&loc) {
                push_event(
                    plan,
                    &addr,
                    names::EVT_MOB_SKILL,
                    &ld2_protocol::evt::MobSkill {
                        entity_id: mob_id.clone(),
                        source_name: boss_name.clone(),
                        name: skill.name.clone(),
                        glyph: skill.glyph.clone(),
                    },
                );
                if skill_damage > 0 {
                    plan.mob_hits.push(MobHit {
                        char_id: addr,
                        amount: skill_damage,
                    });
                }
            }
            // M25: эффект приёма — контроль над игроками локации
            // (стан/немота/ослепление) + событие на отображение;
            // M37: кровотечение — периодический урон (Белый волк).
            if let Some(effect) = &skill.effect {
                for addr in world.chars_in_location(&loc) {
                    let until = now_ms + effect.duration_s.max(1) * MS_PER_SECOND;
                    let applied = if effect.kind == EFFECT_BLEED {
                        world.set_char_bleed(&addr, effect.value.unwrap_or(1), until, now_ms);
                        true
                    } else {
                        world.set_char_effect(&addr, &effect.kind, until)
                    };
                    if applied {
                        push_event(
                            plan,
                            &addr,
                            names::EVT_CHAR_AFFLICT,
                            &ld2_protocol::evt::CharAfflict {
                                kind: effect.kind.clone(),
                                title: crate::world::effect_title(&effect.kind),
                                until_ms: until,
                            },
                        );
                    }
                }
            }
            // M37: призыв мобов («Громкий вой»): клоны шаблона в
            // локацию + evt/entity/spawn всем присутствующим.
            if let Some(summon) = &skill.summon {
                let spawned = world.summon_mobs(&summon.mob, summon.count, &loc, now_ms);
                let addrs = world.chars_in_location(&loc);
                for (i, mob) in spawned.into_iter().enumerate() {
                    let spawn = ld2_protocol::evt::EntitySpawn {
                        entity: mob.entity(),
                        location_id: loc.clone(),
                        text: (i == 0).then(|| format!("{boss_name} призывает волков")),
                    };
                    for addr in &addrs {
                        push_event(plan, addr, names::EVT_ENTITY_SPAWN, &spawn);
                    }
                }
            }
        }
        crate::world::BossSkillTick::None => {}
    }
    // Подготовка/применение навыка — без обычной атаки в такт.
    casting
        || matches!(
            skill_tick,
            crate::world::BossSkillTick::Started(_) | crate::world::BossSkillTick::Applied(_)
        )
}
