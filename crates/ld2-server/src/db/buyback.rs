//! M70b: выкуп проданных вещей у торговца.
//!
//! Лот — то, что было продано за один раз (предмет с полным состоянием:
//! заточка, камни, бонусы, персональность, история изготовления). Цена
//! выкупа — полученная при продаже сумма × наценка торговца (`markup`).

use serde_json::Value;
use sqlx::{PgPool, Postgres, Transaction};

/// M70b: сколько последних лотов хранить на персонажа и торговца.
pub const LOTS_PER_NPC: i64 = 20;

/// M70b: строка выкупа.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct BuybackRow {
    pub id: String,
    pub currency: String,
    /// Состояние предмета: `{def_id, qty, upgrade, personal, owner,
    /// history, sockets, bonuses}`.
    pub item: Value,
    /// Сколько валюты получил игрок при продаже (до наценки).
    pub paid: i64,
}

/// M70b: запомнить проданный лот и обрезать историю до [`LOTS_PER_NPC`].
pub async fn add(
    pool: &PgPool,
    char_id: &str,
    npc_id: &str,
    currency: &str,
    item: &Value,
    paid: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO shop_buyback (character_id, npc_id, currency, item, paid) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(char_id)
    .bind(npc_id)
    .bind(currency)
    .bind(item)
    .bind(paid)
    .execute(pool)
    .await?;
    sqlx::query(
        "DELETE FROM shop_buyback WHERE character_id = $1 AND npc_id = $2 AND id IN ( \
             SELECT id FROM shop_buyback WHERE character_id = $1 AND npc_id = $2 \
             ORDER BY created_at DESC, id DESC OFFSET $3)",
    )
    .bind(char_id)
    .bind(npc_id)
    .bind(LOTS_PER_NPC)
    .execute(pool)
    .await?;
    Ok(())
}

/// M70b: лоты выкупа персонажа у торговца (свежие первыми).
pub async fn list(
    pool: &PgPool,
    char_id: &str,
    npc_id: &str,
) -> Result<Vec<BuybackRow>, sqlx::Error> {
    sqlx::query_as::<_, BuybackRow>(
        "SELECT id, currency, item, paid FROM shop_buyback \
         WHERE character_id = $1 AND npc_id = $2 ORDER BY created_at DESC, id DESC",
    )
    .bind(char_id)
    .bind(npc_id)
    .fetch_all(pool)
    .await
}

/// M70b: забрать лот (в транзакции выкупа).
pub async fn remove_tx(
    tx: &mut Transaction<'_, Postgres>,
    lot_id: &str,
    char_id: &str,
    npc_id: &str,
) -> Result<bool, sqlx::Error> {
    let res =
        sqlx::query("DELETE FROM shop_buyback WHERE id = $1 AND character_id = $2 AND npc_id = $3")
            .bind(lot_id)
            .bind(char_id)
            .bind(npc_id)
            .execute(&mut **tx)
            .await?;
    Ok(res.rows_affected() > 0)
}
