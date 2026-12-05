//! M96: опыт персонажа за сдачу квеста и очки за новые уровни.

use ld2_protocol::evt::CharLevelUp;
use sqlx::{PgPool, Postgres, Transaction};

use super::{Out, Session};
use crate::{db, systems};

impl Session {
    /// M97-fix: предметы целей квеста — причина `Quest`: события уходят до
    /// ack со свежим снапшотом, журнал пишет «Вы потеряли N <имя>».
    pub(super) fn quest_item_events(changes: Vec<(String, Option<i64>)>) -> Vec<Out> {
        Self::money_events_with_reason(changes, ld2_protocol::evt::ItemRemovalReason::Quest)
    }

    /// Уровень до награды и уровень после неё (для очков за новые уровни).
    pub(super) async fn quest_xp_start(
        &self,
        pool: &PgPool,
        char_id: &str,
        xp: i64,
    ) -> (u32, (u32, i64, i64)) {
        let before = db::characters::get(pool, char_id)
            .await
            .ok()
            .flatten()
            .map(|row| row.total_xp)
            .unwrap_or(0);
        let cfg = &self.state.config.gameplay.level;
        let (old_level, ..) = systems::level_for_total(before, cfg);
        let after = systems::level_for_total(before + xp.max(0), cfg);
        (old_level, after)
    }

    /// M97: дельты «очков опыта» и «очков талантов» за закрытые уровни.
    pub(super) fn level_deltas(old_level: u32, new_level: u32) -> (i64, i64) {
        (
            i64::from(new_level.saturating_sub(old_level)),
            i64::from(crate::systems::talents::levels_with_talents(
                old_level, new_level,
            )),
        )
    }

    /// Опыт персонажа и очки за уровни — в транзакции сдачи квеста (R6).
    pub(super) async fn grant_quest_xp(
        tx: &mut Transaction<'_, Postgres>,
        char_id: &str,
        xp: i64,
        levels: i64,
        talent_levels: i64,
    ) -> Result<(), sqlx::Error> {
        if xp > 0 {
            db::characters::add_total_xp(&mut **tx, char_id, xp).await?;
        }
        if levels > 0 {
            db::characters::add_level_points(&mut **tx, char_id, levels, talent_levels).await?;
        }
        Ok(())
    }

    /// M96-фикс: payload события перехода; за сдачу — со свежим листом
    /// персонажа, чтобы HUD обновил опыт/уровень без полного resync.
    pub(super) fn quest_payload(
        quest: ld2_protocol::types::QuestState,
        op: &str,
        ch: Option<&ld2_protocol::types::CharacterState>,
    ) -> serde_json::Value {
        let mut payload = serde_json::json!({ "quest": quest });
        if op == "turn_in" {
            if let Some(ch) = ch {
                payload["char"] = serde_json::to_value(ch).unwrap_or_default();
            }
        }
        payload
    }

    /// Обновить снапшот сессии и вернуть событие уровня (после коммита).
    pub(super) async fn quest_xp_after(
        &mut self,
        char_id: &str,
        level_after: (u32, i64, i64),
    ) -> Option<CharLevelUp> {
        let pool = self.state.pool.clone();
        let row = db::characters::get(&pool, char_id).await.ok().flatten()?;
        let old_level = self.char.as_ref().and_then(|char| char.level).unwrap_or(1);
        let mut level_up = None;
        if let Some(snap) = self.char.as_mut() {
            snap.total_xp = Some(row.total_xp);
            snap.xp_points = row.xp_points;
            snap.talent_points = row.talent_points;
            let (lvl, in_lvl, to_next) = level_after;
            snap.level = Some(lvl);
            snap.xp_in_level = Some(in_lvl);
            snap.xp_to_next = Some(to_next);
            if lvl > old_level {
                level_up = Some(CharLevelUp {
                    char_id: char_id.to_string(),
                    name: snap.name.clone(),
                    gender: snap.gender.clone(),
                    level: lvl,
                    xp_points: Some(row.xp_points),
                    talent_points: Some(row.talent_points),
                    total_xp: Some(row.total_xp),
                    xp_to_next: Some(to_next),
                });
            }
        }
        level_up
    }
}
