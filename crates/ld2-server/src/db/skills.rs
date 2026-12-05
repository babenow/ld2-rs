//! Навыки: контент и вложенные строки персонажа (skills.md §2, M12.4).

use sqlx::PgPool;

/// Навык из сида (`content/skills.json` → таблица `skills`).
#[derive(Debug, sqlx::FromRow)]
pub struct SkillContentRow {
    pub id: String,
    pub name: String,
    /// M14/F17: описание из контента — уходит в SkillSnapshot.
    pub description: String,
    /// M15/F28: группа из контента (skills.md §3) — группировка UI.
    /// COALESCE: колонка могла быть NULL у строк старого сида.
    pub skill_group: String,
}

/// Вложенный навык персонажа.
#[derive(Debug, sqlx::FromRow)]
pub struct SkillRow {
    pub skill_id: String,
    pub xp: i64,
    pub rank: i32,
}

/// Все навыки контента (снапшот §6 отдаёт их всех — у невложенных нули).
pub async fn content_skills(pool: &PgPool) -> Result<Vec<SkillContentRow>, sqlx::Error> {
    sqlx::query_as::<_, SkillContentRow>(
        "SELECT id, name, COALESCE(skill_group, '') AS skill_group, description \
         FROM skills ORDER BY id",
    )
    .fetch_all(pool)
    .await
}

/// Один навык контента (валидация `char.xp_invest`); `None` — нет в сиде.
pub async fn content_skill(
    pool: &PgPool,
    skill_id: &str,
) -> Result<Option<SkillContentRow>, sqlx::Error> {
    sqlx::query_as::<_, SkillContentRow>(
        "SELECT id, name, COALESCE(skill_group, '') AS skill_group, description \
         FROM skills WHERE id = $1",
    )
    .bind(skill_id)
    .fetch_optional(pool)
    .await
}

/// Вложенные навыки персонажа.
pub async fn learned(pool: &PgPool, char_id: &str) -> Result<Vec<SkillRow>, sqlx::Error> {
    sqlx::query_as::<_, SkillRow>(
        "SELECT skill_id, xp, rank FROM character_skills WHERE character_id = $1",
    )
    .bind(char_id)
    .fetch_all(pool)
    .await
}

/// Текущие очки опыта персонажа (вклад — списание очков, §2.1).
pub async fn xp_points(pool: &PgPool, char_id: &str) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>("SELECT xp_points FROM characters WHERE id = $1")
        .bind(char_id)
        .fetch_one(pool)
        .await
}

/// Вклад одной транзакцией (D27: «транзакционный флаш XP»): апсерт навыка
/// + списание пула. Атомарно — либо всё, либо ничего.
pub async fn invest_tx(
    pool: &PgPool,
    char_id: &str,
    skill_id: &str,
    xp: i64,
    rank: i32,
    points_left: i64,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    invest_core(&mut tx, char_id, skill_id, xp, rank, points_left).await?;
    tx.commit().await?;
    Ok(())
}

/// R6: ядро вклада на внешней транзакции (skill.train: плата и вклад
/// одной транзакцией); пара к `invest_tx`.
pub async fn invest_core(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    char_id: &str,
    skill_id: &str,
    xp: i64,
    rank: i32,
    points_left: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO character_skills (character_id, skill_id, xp, rank) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (character_id, skill_id) DO UPDATE SET \
           xp = EXCLUDED.xp, rank = EXCLUDED.rank",
    )
    .bind(char_id)
    .bind(skill_id)
    .bind(xp)
    .bind(rank)
    .execute(&mut **tx)
    .await?;
    sqlx::query("UPDATE characters SET xp_points = $2 WHERE id = $1")
        .bind(char_id)
        .bind(points_left)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Прогресс одного навыка персонажа; `None` — ещё не вложен.
pub async fn learned_one(
    pool: &PgPool,
    char_id: &str,
    skill_id: &str,
) -> Result<Option<(i64, i32)>, sqlx::Error> {
    sqlx::query_as::<_, (i64, i32)>(
        "SELECT xp, rank FROM character_skills          WHERE character_id = $1 AND skill_id = $2",
    )
    .bind(char_id)
    .bind(skill_id)
    .fetch_optional(pool)
    .await
}

/// M98: ранг навыка не ниже `min_rank` (навык «Парное оружие» в левой руке).
pub async fn has_rank(
    pool: &PgPool,
    char_id: &str,
    skill_id: &str,
    min_rank: i32,
) -> Result<bool, sqlx::Error> {
    let rank: Option<i32> = sqlx::query_scalar(
        "SELECT rank FROM character_skills WHERE character_id = $1 AND skill_id = $2",
    )
    .bind(char_id)
    .bind(skill_id)
    .fetch_optional(pool)
    .await?;
    Ok(rank.is_some_and(|rank| rank >= min_rank))
}

/// Вклад XP убийства (без пула, D27): апсерт прогресса навыка.
pub async fn grant_tx(
    pool: &PgPool,
    char_id: &str,
    skill_id: &str,
    xp: i64,
    rank: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO character_skills (character_id, skill_id, xp, rank) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (character_id, skill_id) DO UPDATE SET \
           xp = EXCLUDED.xp, rank = EXCLUDED.rank",
    )
    .bind(char_id)
    .bind(skill_id)
    .bind(xp)
    .bind(rank)
    .execute(pool)
    .await?;
    Ok(())
}
