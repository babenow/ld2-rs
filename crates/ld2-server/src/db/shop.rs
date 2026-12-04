//! M75: склад торговцев в PostgreSQL — общий таймер респавна на весь
//! сервер, переживающий перезапуск процесса.
//!
//! Одна строка на торговца: `restock_at` (epoch, мс) и остатки партий
//! `{def_id: qty}`. Ленивый реролл по-прежнему делает [`crate::world`],
//! но результат сразу сохраняется здесь; при старте мир загружает
//! склады обратно, поэтому таймер не начинается заново.

use std::collections::HashMap;

use sqlx::PgPool;

/// Загрузить все склады: `npc_id → (restock_at, остатки)`.
pub async fn load_all(
    pool: &PgPool,
) -> Result<HashMap<String, (i64, HashMap<String, i64>)>, sqlx::Error> {
    let rows: Vec<(String, i64, serde_json::Value)> =
        sqlx::query_as("SELECT npc_id, restock_at, stock FROM shop_stock")
            .fetch_all(pool)
            .await?;
    let mut out = HashMap::with_capacity(rows.len());
    for (id, restock_at, stock) in rows {
        let stock = match serde_json::from_value::<HashMap<String, i64>>(stock) {
            Ok(stock) => stock,
            Err(e) => {
                tracing::warn!("shop_stock ({id}): остатки не разобраны: {e}");
                HashMap::new()
            }
        };
        out.insert(id, (restock_at, stock));
    }
    Ok(out)
}

/// Сохранить склад торговца (upsert).
pub async fn save(
    pool: &PgPool,
    npc_id: &str,
    restock_at: i64,
    stock: &HashMap<String, i64>,
) -> Result<(), sqlx::Error> {
    let stock = serde_json::to_value(stock).unwrap_or_default();
    sqlx::query(
        "INSERT INTO shop_stock (npc_id, restock_at, stock, updated_at) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (npc_id) DO UPDATE SET \
         restock_at = EXCLUDED.restock_at, stock = EXCLUDED.stock, \
         updated_at = EXCLUDED.updated_at",
    )
    .bind(npc_id)
    .bind(restock_at)
    .bind(stock)
    .bind(crate::time::now_ms())
    .execute(pool)
    .await?;
    Ok(())
}

/// M75: сохранить изменённые склады (реролл/покупки); ошибка — в журнал,
/// ответ игроку из-за неё не падает.
pub async fn save_quiet(pool: &PgPool, dirty: Vec<(String, i64, HashMap<String, i64>)>) {
    for (npc_id, restock_at, stock) in dirty {
        if let Err(e) = save(pool, &npc_id, restock_at, &stock).await {
            tracing::warn!("shop_stock ({npc_id}): не сохранён: {e}");
        }
    }
}
