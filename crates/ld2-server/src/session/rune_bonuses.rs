//! M102: бонусы сокетов (самоцветы и руны) и процентные пулы баффов.
use std::collections::BTreeMap;

use ld2_protocol::types::ItemBonus;
use serde_json::Value;

use crate::db;

/// Бонусы самоцветов и пассивные бонусы рун из сокетов надетых
/// предметов, сгруппированные по uid предмета (attr/param).
pub(super) async fn socket_bonuses(
    pool: &sqlx::PgPool,
    equipped_sockets: &[(String, Value)],
) -> BTreeMap<String, Vec<ItemBonus>> {
    let mut out: BTreeMap<String, Vec<ItemBonus>> = BTreeMap::new();
    for (uid, sockets_json) in equipped_sockets {
        let sockets: Vec<Value> = serde_json::from_value(sockets_json.clone()).unwrap_or_default();
        for socket in sockets {
            // M104: копии слова в занятых им сокетах — бонус один раз.
            if socket
                .get("rune")
                .and_then(|r| r.get("word_owner"))
                .and_then(|v| v.as_bool())
                == Some(false)
            {
                continue;
            }
            let Some(gem_id) = socket.get("def_id").and_then(|v| v.as_str()) else {
                continue;
            };
            let Ok(Some(gem)) = db::items::def(pool, gem_id).await else {
                continue;
            };
            if !matches!(
                gem.item_type.as_str(),
                crate::consts::ITEM_TYPE_GEM
                    | crate::consts::ITEM_TYPE_RUNE
                    | crate::consts::ITEM_TYPE_RUNE_WORD
            ) {
                continue;
            }
            let mut bonuses = super::rules::content_bonuses(&gem);
            for row in gem
                .stats
                .get("bonuses")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
            {
                let Some(param) = row.get("param").and_then(|v| v.as_str()) else {
                    continue;
                };
                let value = row.get("value").and_then(|v| v.as_i64()).unwrap_or(0);
                if value == 0 {
                    continue;
                }
                let kind = if matches!(param, "str" | "dex" | "vit" | "int" | "spir") {
                    "attr"
                } else {
                    "param"
                };
                bonuses.push(ItemBonus {
                    kind: kind.into(),
                    id: param.to_string(),
                    value,
                    pct: row.get("pct").and_then(|v| v.as_bool()).unwrap_or(false),
                });
            }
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

/// Суммарный процентный бафф пула (`hp`/`mp`) из строк `char_buffs`.
pub(super) fn pool_pct(rows: &[crate::db::buffs::BuffRow], pool: &str) -> i64 {
    rows.iter()
        .filter(|row| row.6 && row.4 == pool)
        .map(|row| row.5)
        .sum()
}

/// M102: максимумы пулов с процентными баффами рун поверх пересчёта.
pub(super) fn pool_maxes(
    recalc: &crate::stats::Recalc,
    rows: &[crate::db::buffs::BuffRow],
) -> (i64, i64, i64) {
    let with = |value, pool| crate::systems::talents::with_pool_pct(value, pool_pct(rows, pool));
    (
        with(recalc.hp_max, "hp"),
        with(recalc.mp_max, "mp"),
        with(recalc.resource_max, "mp"),
    )
}
