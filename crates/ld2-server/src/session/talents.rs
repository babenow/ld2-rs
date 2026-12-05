//! M97: деревья талантов — `cmd/talent.learn` и `cmd/talent.reset`.
//!
//! Очки копятся с 10 уровня (`systems::talents::points_for_level`),
//! тратятся по одному; правила изучения (ярус/ранг/профиль) — в
//! `systems::talents::check_learn`, деревья — в `AppState::content()`.

use tracing::warn;

use ld2_protocol::cmd::{TalentLearn, TalentReset};
use ld2_protocol::{envelope::Envelope, ErrorCode};

use super::Session;
use crate::db;
use crate::systems::talents as rules;

/// Снапшот дерева для окна «Таланты» (клиент рисует по нему сетку).
pub(crate) fn tree_snapshot(
    tree: &ld2_content::ContentTalentTree,
) -> ld2_protocol::types::TalentTreeSnapshot {
    ld2_protocol::types::TalentTreeSnapshot {
        id: tree.id.clone(),
        name: tree.name.clone(),
        talents: tree
            .talents
            .iter()
            .map(|t| ld2_protocol::types::TalentSnapshot {
                id: t.id.clone(),
                name: t.name.clone(),
                max_rank: t.max_rank,
                tier: t.tier,
                requires: t.requires,
                description: t.description.clone(),
                effects: t
                    .effects
                    .iter()
                    .map(|e| ld2_protocol::types::TalentEffectState {
                        param: e.param.clone(),
                        value: e.value,
                        pct: e.pct,
                        extra: Default::default(),
                    })
                    .collect(),
                extra: Default::default(),
            })
            .collect(),
        extra: Default::default(),
    }
}

impl Session {
    /// `cmd/talent.learn { talent_id }` — поднять ранг таланта на 1.
    /// Ack несёт обновлённый `char` (очки, изученные таланты, статы).
    pub(super) async fn talent_learn(&mut self, env: &Envelope, seq: u32) -> Vec<super::Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<TalentLearn>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let pool = &self.state.pool;
        let row = match db::characters::get(pool, &char_id).await {
            Ok(Some(row)) => row,
            Ok(None) => {
                return vec![Self::err(seq, ErrorCode::Internal, "персонаж не найден")];
            }
            Err(e) => {
                warn!("talent.learn (персонаж): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let learned = match db::talents::learned(pool, &char_id).await {
            Ok(rows) => rows,
            Err(e) => {
                warn!("talent.learn (изучено): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let content = self.state.content();
        let (tree_id, rank) = match rules::check_learn(
            &content.talents,
            &row.profile,
            row.talent_points,
            &learned,
            &cmd.talent_id,
        ) {
            Ok(found) => found,
            Err(rules::LearnError::Unknown) => {
                return vec![Self::err(seq, ErrorCode::TargetGone, "нет такого таланта")];
            }
            Err(rules::LearnError::Profile) => {
                return vec![Self::err(
                    seq,
                    ErrorCode::RequirementAttr,
                    "талант другого класса",
                )];
            }
            Err(rules::LearnError::NoPoints) => {
                return vec![Self::err(
                    seq,
                    ErrorCode::XpPoints,
                    "нет очков талантов: они начисляются с 10 уровня",
                )];
            }
            Err(rules::LearnError::MaxRank) => {
                return vec![Self::err(
                    seq,
                    ErrorCode::RequirementAttr,
                    "талант уже изучен полностью",
                )];
            }
            Err(rules::LearnError::Tier { need, spent }) => {
                return vec![Self::err(
                    seq,
                    ErrorCode::RequirementAttr,
                    format!("нужно {need} очков в дереве (вложено {spent})"),
                )];
            }
        };
        let mut tx = match pool.begin().await {
            Ok(tx) => tx,
            Err(e) => {
                warn!("talent.learn (tx): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let left = match db::talents::spend_point(&mut *tx, &char_id).await {
            Ok(Some(left)) => left,
            Ok(None) => {
                return vec![Self::err(
                    seq,
                    ErrorCode::XpPoints,
                    "нет очков талантов: они начисляются с 10 уровня",
                )];
            }
            Err(e) => {
                warn!("talent.learn (очки): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        if let Err(e) = db::talents::learn(&mut *tx, &char_id, &cmd.talent_id).await {
            warn!("talent.learn (ранг): {e}");
            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
        }
        if let Err(e) = tx.commit().await {
            warn!("talent.learn (commit): {e}");
            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
        }
        // Пересчёт статов и снапшот целиком: таланты влияют на атрибуты,
        // производные и максимумы — частичный патч здесь не годится.
        let state = match self.reload_char(seq, &char_id).await {
            Ok(state) => state,
            Err(out) => return vec![out],
        };
        tracing::info!(
            "талант: {char_id} {tree_id}/{} → ранг {rank} (осталось {left})",
            cmd.talent_id
        );
        vec![Self::ack_payload(
            seq,
            &serde_json::json!({ "char": state, "talent_id": cmd.talent_id, "rank": rank }),
        )]
    }

    /// `cmd/talent.reset` — сбросить все таланты и вернуть очки по
    /// уровню (бесплатно; очки не «сгорают»).
    pub(super) async fn talent_reset(&mut self, env: &Envelope, seq: u32) -> Vec<super::Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        if Self::payload_of::<TalentReset>(env, seq).is_err() {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        }
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let pool = &self.state.pool;
        let row = match db::characters::get(pool, &char_id).await {
            Ok(Some(row)) => row,
            Ok(None) => {
                return vec![Self::err(seq, ErrorCode::Internal, "персонаж не найден")];
            }
            Err(e) => {
                warn!("talent.reset (персонаж): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let level =
            crate::systems::level_for_total(row.total_xp, &self.state.config.gameplay.level).0;
        let points = rules::points_for_level(i64::from(level));
        let mut tx = match pool.begin().await {
            Ok(tx) => tx,
            Err(e) => {
                warn!("talent.reset (tx): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        if let Err(e) = db::talents::reset(&mut *tx, &char_id).await {
            warn!("talent.reset (сброс): {e}");
            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
        }
        if let Err(e) = db::talents::set_points(&mut *tx, &char_id, points).await {
            warn!("talent.reset (очки): {e}");
            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
        }
        if let Err(e) = tx.commit().await {
            warn!("talent.reset (commit): {e}");
            return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
        }
        let state = match self.reload_char(seq, &char_id).await {
            Ok(state) => state,
            Err(out) => return vec![out],
        };
        tracing::info!("таланты: {char_id} сброшены, очков {points}");
        vec![Self::ack_payload(
            seq,
            &serde_json::json!({ "char": state, "talent_points": points }),
        )]
    }
}

/// M97: части снапшота персонажа — изученные таланты, деревья своего
/// класса и модификаторы статов (для `stats::recalculate_with_talents`).
pub(crate) async fn snapshot_parts(
    pool: &sqlx::PgPool,
    trees: &[ld2_content::ContentTalentTree],
    char_id: &str,
    profile: &str,
) -> (
    Vec<ld2_protocol::types::TalentState>,
    Vec<ld2_protocol::types::TalentTreeSnapshot>,
    crate::systems::talents::TalentMods,
) {
    let learned = match db::talents::learned(pool, char_id).await {
        Ok(rows) => rows,
        Err(e) => {
            warn!("таланты {char_id}: {e}");
            Vec::new()
        }
    };
    let mods = crate::systems::talents::mods(trees, &learned);
    let talents = learned
        .iter()
        .map(|(id, rank)| ld2_protocol::types::TalentState {
            id: id.clone(),
            rank: *rank,
            extra: Default::default(),
        })
        .collect();
    let talent_trees = trees
        .iter()
        .filter(|tree| tree.profile == profile)
        .map(tree_snapshot)
        .collect();
    (talents, talent_trees, mods)
}
