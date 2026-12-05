//! M92: применение расходников — зелья лечения/маны, бинты и
//! эликсиры мастерства (`stats.heal`/`restore_mp`/`buff`). Методы
//! `impl Session` вынесены из `items.rs` ради бюджета RF0e.
use ld2_protocol::evt::{CharStats, ItemRemovalReason, ItemRemoved, ItemState};
use ld2_protocol::names;
use ld2_protocol::types::BuffState;
use ld2_protocol::ErrorCode;
use tracing::warn;

use super::{out_event, Out, Session};
use crate::consts::{ITEM_TYPE_BANDAGE, ITEM_TYPE_POTION};
use crate::db;

impl Session {
    /// Зелье/бинт/эликсир: сначала списываем, затем атомарно лечим,
    /// восстанавливаем ману или накладываем бафф (M92 — эликсир даёт
    /// свежий снапшот, чтобы атрибуты и derived обновились сразу).
    pub(super) async fn use_consumable(
        &mut self,
        seq: u32,
        char_id: &str,
        item: &db::items::ItemRow,
        def: &db::items::ItemDefRow,
    ) -> Option<Vec<Out>> {
        if def.item_type != ITEM_TYPE_POTION && def.item_type != ITEM_TYPE_BANDAGE {
            return None;
        }
        let heal = def.stats.get("heal").and_then(|v| v.as_i64());
        let mana = def.stats.get("restore_mp").and_then(|v| v.as_i64());
        // M92: `stats.buff {param, value, duration_s, max_stacks, pct}`.
        let buff = def
            .stats
            .get("buff")
            .and_then(|v| v.as_object())
            .and_then(|b| {
                Some((
                    b.get("param")?.as_str()?.to_string(),
                    b.get("value")?.as_i64()?,
                    b.get("duration_s")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(1800),
                    b.get("max_stacks")
                        .or_else(|| b.get("stacks"))
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(1) as i32,
                    b.get("pct")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false),
                ))
            });
        if heal.is_none() && mana.is_none() && buff.is_none() {
            return None;
        }
        let pool = &self.state.pool;
        // R14: сначала тратим, затем LEAST(max, cur + n) атомарно.
        let mut outs = vec![Self::ack_payload(seq, &serde_json::json!({}))];
        if item.qty > 1 {
            let new_qty = i64::from(item.qty) - 1;
            if let Err(e) = db::items::set_qty(pool, &item.uid, new_qty).await {
                warn!("item.use (qty): {e}");
                return Some(vec![Self::err(
                    seq,
                    ErrorCode::Internal,
                    "внутренняя ошибка",
                )]);
            }
            let mut patch = serde_json::Map::new();
            patch.insert("qty".into(), serde_json::json!(new_qty));
            outs.push(out_event(
                names::EVT_ITEM_STATE,
                None,
                serde_json::to_value(ItemState {
                    uid: item.uid.clone(),
                    patch,
                })
                .unwrap_or_default(),
            ));
        } else {
            if let Err(e) = db::items::delete(pool, &item.uid).await {
                warn!("item.use (удаление): {e}");
                return Some(vec![Self::err(
                    seq,
                    ErrorCode::Internal,
                    "внутренняя ошибка",
                )]);
            }
            outs.push(out_event(
                names::EVT_ITEM_REMOVED,
                None,
                serde_json::to_value(ItemRemoved {
                    uid: item.uid.clone(),
                    reason: ItemRemovalReason::Consumed,
                })
                .unwrap_or_default(),
            ));
        }
        let mut patch = serde_json::Map::new();
        if let Some(heal) = heal {
            let Some((cur, max)) = db::characters::heal_hp(pool, char_id, heal)
                .await
                .ok()
                .flatten()
            else {
                warn!("item.use (hp): персонаж не найден");
                return Some(vec![Self::err(
                    seq,
                    ErrorCode::Internal,
                    "внутренняя ошибка",
                )]);
            };
            patch.insert("hp".into(), serde_json::json!({ "cur": cur, "max": max }));
        }
        if let Some(mp) = mana {
            let Some((cur, max)) = db::characters::restore_mp(pool, char_id, mp)
                .await
                .ok()
                .flatten()
            else {
                warn!("item.use (mp): персонаж не найден");
                return Some(vec![Self::err(
                    seq,
                    ErrorCode::Internal,
                    "внутренняя ошибка",
                )]);
            };
            patch.insert("mp".into(), serde_json::json!({ "cur": cur, "max": max }));
        }
        if !patch.is_empty() {
            outs.push(out_event(
                names::EVT_CHAR_STATS,
                None,
                serde_json::to_value(CharStats { patch }).unwrap_or_default(),
            ));
        }
        if let Some((param, value, duration_s, stacks, pct)) = buff {
            if let Err(e) = db::buffs::apply(
                pool,
                char_id,
                &def.id,
                &def.name,
                &param,
                value,
                pct,
                duration_s,
                stacks,
                crate::time::now_epoch(),
            )
            .await
            {
                warn!("item.use (бафф): {e}");
                return Some(vec![Self::err(
                    seq,
                    ErrorCode::Internal,
                    "внутренняя ошибка",
                )]);
            }
            let now = crate::time::now_epoch();
            let rows = db::buffs::active(pool, char_id, now)
                .await
                .unwrap_or_default();
            let list: Vec<BuffState> = rows
                .iter()
                .map(|(kind, title, stacks, expires_at, ..)| BuffState {
                    kind: kind.clone(),
                    title: title.clone(),
                    stacks: (*stacks).max(0) as u32,
                    expires_at: *expires_at,
                    extra: Default::default(),
                })
                .collect();
            outs.push(out_event(
                names::EVT_CHAR_BUFFS,
                None,
                serde_json::to_value(ld2_protocol::evt::CharBuffs { buffs: list })
                    .unwrap_or_default(),
            ));
            if let Some(snap) = self.fresh_snapshot().await {
                outs.push(out_event(
                    names::EVT_STATE_SNAPSHOT,
                    Some(snap.state_version),
                    serde_json::to_value(&snap).unwrap_or_default(),
                ));
            }
        }
        // M17/F30g: кулдаун использования → таймер кнопки.
        outs.push(self.item_cd_started(char_id, def));
        Some(outs)
    }
}
