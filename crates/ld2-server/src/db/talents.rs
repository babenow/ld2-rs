//! M97: изученные таланты персонажа (`character_talents`).
//!
//! Деревья — контент (in-memory), поэтому таблица хранит только
//! `(character_id, talent_id, rank)`; валидация/гейты — в
//! `systems::talents`.

use sqlx::PgPool;

/// Изученные таланты: `(talent_id, rank)` в стабильном порядке id.
pub async fn learned(pool: &PgPool, char_id: &str) -> Result<Vec<(String, u32)>, sqlx::Error> {
    let rows: Vec<(String, i32)> = sqlx::query_as(
        "SELECT talent_id, rank FROM character_talents \
         WHERE character_id = $1 ORDER BY talent_id",
    )
    .bind(char_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, rank)| (id, rank.max(0) as u32))
        .collect())
}

/// Поднять ранг таланта на 1 (контент уже проверил max_rank) и вернуть
/// новый ранг.
pub async fn learn<'e, E: sqlx::Executor<'e, Database = sqlx::Postgres>>(
    exec: E,
    char_id: &str,
    talent_id: &str,
) -> Result<u32, sqlx::Error> {
    let (rank,): (i32,) = sqlx::query_as(
        "INSERT INTO character_talents (character_id, talent_id, rank) VALUES ($1, $2, 1) \
         ON CONFLICT (character_id, talent_id) \
         DO UPDATE SET rank = character_talents.rank + 1 \
         RETURNING rank",
    )
    .bind(char_id)
    .bind(talent_id)
    .fetch_one(exec)
    .await?;
    Ok(rank.max(0) as u32)
}

/// Сбросить все таланты персонажа; возвращает число удалённых строк.
pub async fn reset<'e, E: sqlx::Executor<'e, Database = sqlx::Postgres>>(
    exec: E,
    char_id: &str,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM character_talents WHERE character_id = $1")
        .bind(char_id)
        .execute(exec)
        .await?;
    Ok(result.rows_affected())
}

/// Списать одно очко талантов; `None` — очков не было (гонка/повтор).
pub async fn spend_point<'e, E: sqlx::Executor<'e, Database = sqlx::Postgres>>(
    exec: E,
    char_id: &str,
) -> Result<Option<i64>, sqlx::Error> {
    let row: Option<(i64,)> = sqlx::query_as(
        "UPDATE characters SET talent_points = talent_points - 1 \
         WHERE id = $1 AND talent_points > 0 RETURNING talent_points",
    )
    .bind(char_id)
    .fetch_optional(exec)
    .await?;
    Ok(row.map(|(left,)| left))
}

/// Вернуть очки по уровню (при сбросе): `GREATEST(0, level − 9)`.
pub async fn set_points<'e, E: sqlx::Executor<'e, Database = sqlx::Postgres>>(
    exec: E,
    char_id: &str,
    points: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE characters SET talent_points = GREATEST(0, $2) WHERE id = $1")
        .bind(char_id)
        .bind(points)
        .execute(exec)
        .await?;
    Ok(())
}
