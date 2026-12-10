//! M109: `cmd/skill.use` — активные приёмы навыков и талантов.
//!
//! Источник приёмов — контент (`skills.json` и `talents.json`), а не
//! `server.toml`: базовый приём открывается рангом навыка, талантский —
//! рангом активного таланта (`session::talents::available_abilities`).
use std::collections::BTreeMap;

use ld2_protocol::cmd::SkillUse;
use ld2_protocol::envelope::{Ack, Envelope};
use ld2_protocol::evt::{CharStats, CombatCooldown, CombatHit, CombatKind, EntityHp};
use ld2_protocol::names;
use ld2_protocol::types::{AbilitySnapshot, Hp};
use ld2_protocol::ErrorCode;
use tracing::warn;

use super::{out_ack, out_event, push_evt, Out, Session};
use crate::db;

/// Собранный контекст применения: способность, цель и оплаченный ресурс.
struct UseCtx {
    seq: u32,
    char_id: String,
    profile: String,
    active: AbilitySnapshot,
    location: String,
    now_s: i64,
    res_cur: i64,
    res_max: i64,
}

impl Session {
    pub(super) async fn skill_use(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<SkillUse>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let location = self.current_location(&char_id).await;
        let pool = &self.state.pool;
        let Some(crow) = (match db::characters::get(pool, &char_id).await {
            Ok(row) => row,
            Err(e) => {
                warn!("skill.use (персонаж): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        }) else {
            return vec![Self::err(seq, ErrorCode::NameTaken, "персонаж не найден")];
        };
        let content = self.state.content();
        let skill_rows = db::skills::learned(pool, &char_id)
            .await
            .unwrap_or_default();
        let talent_rows = db::talents::learned(pool, &char_id)
            .await
            .unwrap_or_default();
        let skill_ranks: BTreeMap<String, u32> = skill_rows
            .iter()
            .map(|s| (s.skill_id.clone(), s.rank.max(0) as u32))
            .collect();
        let talent_ranks: BTreeMap<String, u32> = talent_rows.into_iter().collect();
        let Some(active) = super::talents::available_abilities(
            &content.skills,
            &content.talents,
            &crow.profile,
            &skill_ranks,
            &talent_ranks,
        )
        .into_iter()
        .find(|a| a.id == cmd.skill_id) else {
            return vec![Self::err(
                seq,
                ErrorCode::TargetGone,
                format!("способность не открыта: {}", cmd.skill_id),
            )];
        };
        let now_s = crate::time::now_epoch();
        let target = if active.kind == "heal" || active.kind == "buff" {
            None
        } else {
            let Some(t) = cmd.target_id.clone() else {
                return vec![Self::err(seq, ErrorCode::TargetGone, "цель не указана")];
            };
            let world = self.state.world.lock().expect("мир");
            if world.mob_location(&t).as_deref() != Some(location.as_str()) {
                return vec![Self::err(seq, ErrorCode::TargetGone, "цель недоступна")];
            }
            Some(t)
        };
        // Серверный кулдаун (§4/E_COOLDOWN + retry_after_s).
        {
            let world = self.state.world.lock().expect("мир");
            if let Some(left) = world.ability_cooldown_left(&char_id, &cmd.skill_id, now_s) {
                let mut ack = Ack::error(
                    seq,
                    None,
                    &ErrorCode::Cooldown,
                    "способность перезаряжается",
                );
                if let Some(err) = ack.error.as_mut() {
                    err.retry_after_s = Some(left.max(1) as u64);
                }
                return vec![out_ack(ack)];
            }
        }
        // M17/F30e: ресурс класса (ярость/энергия/мана).
        let res_cfg = &self.state.config.gameplay.resource;
        let res_max = crate::systems::resource_max(&crow.profile, res_cfg, i64::from(crow.mp_max));
        let mut res_cur = i64::from(crow.mp_cur).min(res_max);
        if active.cost > 0 {
            let cost = active.cost;
            if res_cur < cost {
                return vec![Self::err(
                    seq,
                    ErrorCode::NotEnoughMp,
                    format!(
                        "не хватает {}: {res_cur} < {cost}",
                        crate::systems::resource_name(&crow.profile)
                    ),
                )];
            }
            res_cur -= cost;
            if let Err(e) = db::characters::set_mp(pool, &char_id, res_cur as i32).await {
                warn!("skill.use (списание ресурса): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        }
        // Кулдаун фиксируем ДО эффекта (защита от двойного нажатия).
        let until = now_s + active.cooldown_s.ceil() as i64;
        {
            let mut world = self.state.world.lock().expect("мир");
            world.set_ability_cooldown(&char_id, &cmd.skill_id, until);
        }
        let mut mine: Vec<Out> = vec![Self::ack_payload(seq, &serde_json::json!({}))];
        mine.push(out_event(
            names::EVT_COMBAT_COOLDOWN,
            None,
            serde_json::to_value(CombatCooldown {
                skill_id: Some(cmd.skill_id.clone()),
                until_epoch: until,
                duration_ms: Some((active.cooldown_s * 1000.0).round() as i64),
            })
            .unwrap_or_default(),
        ));
        if active.cost > 0 {
            mine.push(out_event(
                names::EVT_CHAR_STATS,
                None,
                serde_json::to_value(CharStats {
                    patch: mp_patch(res_cur, res_max),
                })
                .unwrap_or_default(),
            ));
        }
        let ctx = UseCtx {
            seq,
            char_id: char_id.clone(),
            profile: crow.profile.clone(),
            active,
            location,
            now_s,
            res_cur,
            res_max,
        };
        match ctx.active.kind.as_str() {
            "heal" => {
                self.ability_heal(
                    &ctx,
                    &mut mine,
                    i64::from(crow.hp_cur),
                    i64::from(crow.hp_max),
                )
                .await
            }
            "buff" => self.ability_buff(&ctx, &mut mine).await,
            _ => self.ability_strike(&ctx, &mut mine, target).await,
        }
        mine
    }

    /// Лечение: `%` от максимума HP (+ прирост за ранг таланта).
    async fn ability_heal(&mut self, ctx: &UseCtx, mine: &mut Vec<Out>, hp_cur: i64, hp_max: i64) {
        let add = ctx.active.heal_pct + ctx.active.per_rank_heal * i64::from(ctx.active.rank - 1);
        let healed = (hp_cur + hp_max * add / 100).min(hp_max);
        if healed <= hp_cur {
            mine.push(Self::err(
                ctx.seq,
                ErrorCode::TargetGone,
                "здоровье уже полное",
            ));
            return;
        }
        if let Err(e) = db::characters::set_hp(&self.state.pool, &ctx.char_id, healed as i32).await
        {
            warn!("skill.use (лечение): {e}");
            mine.push(Self::err(ctx.seq, ErrorCode::Internal, "внутренняя ошибка"));
            return;
        }
        mine.push(out_event(
            names::EVT_CHAR_STATS,
            None,
            serde_json::to_value(CharStats {
                patch: hp_patch(healed, hp_max),
            })
            .unwrap_or_default(),
        ));
    }

    /// Бафф на себя: `%` урона на `buff_s` секунд (общий механизм баффов).
    async fn ability_buff(&mut self, ctx: &UseCtx, mine: &mut Vec<Out>) {
        let kind = format!("ability:{}", ctx.active.id);
        if let Err(e) = db::buffs::apply(
            &self.state.pool,
            &ctx.char_id,
            &kind,
            &ctx.active.name,
            "damage",
            ctx.active.buff_pct,
            true,
            ctx.active.buff_s,
            1,
            ctx.now_s,
        )
        .await
        {
            warn!("skill.use (бафф): {e}");
            return;
        }
        if let Some(snapshot) = self.fresh_snapshot().await {
            let version = snapshot.state_version;
            mine.push(out_event(
                names::EVT_STATE_SNAPSHOT,
                Some(version),
                serde_json::to_value(&snapshot).unwrap_or_default(),
            ));
        }
    }

    /// Урон/оглушение по цели (M32: бросок урона листа × множитель).
    async fn ability_strike(&mut self, ctx: &UseCtx, mine: &mut Vec<Out>, target: Option<String>) {
        let Some(target) = target else {
            mine.push(Self::err(ctx.seq, ErrorCode::TargetGone, "цель не указана"));
            return;
        };
        let mult = ctx.active.damage_mult
            + ctx.active.per_rank_damage * (ctx.active.rank.saturating_sub(1) as f64);
        let res_cfg = &self.state.config.gameplay.resource;
        let (damage, miss) = {
            let mut world = self.state.world.lock().expect("мир");
            let combat = world
                .char_combat(&ctx.char_id)
                .unwrap_or(crate::world::CharCombat {
                    damage_min: self.state.config.gameplay.combat.base_damage,
                    damage_max: self.state.config.gameplay.combat.base_damage,
                    accuracy: 80,
                    dodge: 0,
                    parry: 0,
                    armor: 0,
                    magic: 0,
                    magic_defense: 0,
                    ranged: false,
                });
            let (mob_armor, mob_dodge, mob_parry, _, _) = world.mob_defense(&target);
            let (roll_hit, roll_dmg, roll_parry) =
                (world.roll_pct(), world.roll01(), world.roll_pct());
            match crate::systems::ability_damage(
                combat.accuracy,
                mob_dodge,
                combat.damage_min,
                combat.damage_max,
                mob_armor,
                mob_parry,
                mult,
                roll_hit,
                roll_dmg,
                roll_parry,
            ) {
                Some(dmg) => (dmg, false),
                None => (0, true),
            }
        };
        let rage = crate::systems::rage_gain(res_cfg, &ctx.profile, damage);
        let by_name = self
            .char
            .as_ref()
            .map(|c| c.name.clone())
            .or_else(|| {
                let world = self.state.world.lock().expect("мир");
                world.char_name(&ctx.char_id)
            })
            .unwrap_or_default();
        let mut others: Vec<(String, String)> = Vec::new();
        let mut xp_work: Option<crate::tick::KillXp> = None;
        let mut hit_done = false;
        {
            let mut world = self.state.world.lock().expect("мир");
            if miss {
                let mob_name = world
                    .mob(&target)
                    .map(|m| m.name.clone())
                    .unwrap_or_default();
                let hit = CombatHit {
                    source: ctx.char_id.clone(),
                    source_name: by_name.clone(),
                    target: target.clone(),
                    target_name: mob_name,
                    kind: CombatKind::Skill,
                    amount: 0,
                    crit: false,
                    miss: true,
                    text: format!("«{}»: промах", ctx.active.name),
                    extra: Default::default(),
                };
                for addr in world.chars_in_location(&ctx.location) {
                    push_evt(&mut others, &addr, names::EVT_COMBAT_HIT, &hit);
                }
            } else {
                let dmg = world.apply_char_vs(&ctx.char_id, &target, damage);
                if let Some(hp) = world.damage_mob(&target, dmg) {
                    hit_done = true;
                    if ctx.active.stun_chance > 0
                        && world.roll_pct() < ctx.active.stun_chance as f64
                        && ctx.active.stun_s > 0.0
                    {
                        let until = ctx.now_s * 1_000 + (ctx.active.stun_s * 1_000.0) as i64;
                        world.stun_mob(&target, until);
                    }
                    let mob_name = world
                        .mob(&target)
                        .map(|m| m.name.clone())
                        .unwrap_or_default();
                    let mob_max = world.mob_max_hp(&target);
                    let hit = CombatHit {
                        source: ctx.char_id.clone(),
                        source_name: by_name.clone(),
                        target: target.clone(),
                        target_name: mob_name,
                        kind: CombatKind::Skill,
                        amount: damage,
                        crit: false,
                        miss: false,
                        text: format!("«{}»: **−{damage}**", ctx.active.name),
                        extra: Default::default(),
                    };
                    for addr in world.chars_in_location(&ctx.location) {
                        push_evt(&mut others, &addr, names::EVT_COMBAT_HIT, &hit);
                        push_evt(
                            &mut others,
                            &addr,
                            names::EVT_ENTITY_HP,
                            &EntityHp {
                                entity_id: target.clone(),
                                hp: Hp {
                                    cur: hp,
                                    max: mob_max,
                                },
                                effects: None,
                            },
                        );
                    }
                    if hp == 0 {
                        let skills_cfg = &self.state.config.skills;
                        xp_work = crate::tick::mob_kill_effects(
                            &mut world,
                            &mut others,
                            &target,
                            &ctx.location,
                            &ctx.char_id,
                            skills_cfg,
                        );
                    }
                }
            }
        }
        // M17/F30e: прирост ярости за нанесённый урон (воин).
        if rage > 0 && hit_done {
            let new_rage = (ctx.res_cur + rage).min(ctx.res_max);
            if new_rage > ctx.res_cur {
                match db::characters::set_mp(&self.state.pool, &ctx.char_id, new_rage as i32).await
                {
                    Ok(()) => mine.push(out_event(
                        names::EVT_CHAR_STATS,
                        None,
                        serde_json::to_value(CharStats {
                            patch: mp_patch(new_rage, ctx.res_max),
                        })
                        .unwrap_or_default(),
                    )),
                    Err(e) => warn!("skill.use (ярость {}): {e}", ctx.char_id),
                }
            }
        }
        for (addr, text) in others {
            if text.is_empty() {
                continue;
            }
            if addr == ctx.char_id {
                mine.push(Out::Text(text));
            } else {
                let world = self.state.world.lock().expect("мир");
                world.send_to_char(&addr, text);
            }
        }
        if let Some(work) = &xp_work {
            if let Some(text) = crate::tick::grant_kill_xp(&self.state, work).await {
                mine.push(Out::Text(text));
            }
            if let Some(target) = &work.target {
                for (_, text) in
                    crate::tick::quest_kill_progress(&self.state, &ctx.char_id, target).await
                {
                    if !text.is_empty() {
                        mine.push(Out::Text(text));
                    }
                }
            }
        }
    }
}

fn mp_patch(cur: i64, max: i64) -> serde_json::Map<String, serde_json::Value> {
    let mut patch = serde_json::Map::new();
    patch.insert("mp".into(), serde_json::json!({ "cur": cur, "max": max }));
    patch
}

fn hp_patch(cur: i64, max: i64) -> serde_json::Map<String, serde_json::Value> {
    let mut patch = serde_json::Map::new();
    patch.insert("hp".into(), serde_json::json!({ "cur": cur, "max": max }));
    patch
}
