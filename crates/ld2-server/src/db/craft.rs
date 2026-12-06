//! Крафт-джобы (M12.6, D27): ингредиенты списываются при старте, джоб
//! в БД — рестарт сервера не теряет материалы.

use sqlx::PgPool;

/// Рецепт из сида (payload `cmd/craft.recipes`, skills.md §5.4).
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct RecipeRow {
    pub id: String,
    pub name: String,
    pub profession: String,
    pub rank: i32,
    /// M43e: минимальный уровень профессии (аналог `required_level`
    /// ресурсной жилы).
    pub required_level: i32,
    pub station: Option<String>,
    pub tool_type: Option<String>,
    pub requires: serde_json::Value,
    pub inputs: serde_json::Value,
    pub time_s: i32,
    pub xp_profession: i32,
    pub output_type: String,
    pub output_qty: i32,
    pub station_label: Option<String>,
    /// M42: q1-выход при крите базового рецепта.
    pub crit_output: Option<String>,
    /// M42: целевая ступень качества (1–4) для перекрафта.
    pub quality_target: Option<i16>,
    /// M42: провал уничтожает входы.
    pub destroy_on_fail: bool,
    /// M43e: рецепт известен всем с начала.
    pub learned_by_default: bool,
}

/// Все рецепты (или одной профессии).
pub async fn recipes(
    pool: &PgPool,
    profession: Option<&str>,
) -> Result<Vec<RecipeRow>, sqlx::Error> {
    match profession {
        Some(p) => {
            sqlx::query_as::<_, RecipeRow>(
                "SELECT id, name, profession, rank, required_level, station, tool_type, requires, inputs, \
                 time_s, xp_profession, output_type, output_qty, station_label, \
                 crit_output, quality_target, destroy_on_fail, learned_by_default \
                 FROM recipes WHERE profession = $1 ORDER BY rank, id",
            )
            .bind(p)
            .fetch_all(pool)
            .await
        }
        None => {
            sqlx::query_as::<_, RecipeRow>(
                "SELECT id, name, profession, rank, required_level, station, tool_type, requires, inputs, \
                 time_s, xp_profession, output_type, output_qty, station_label, \
                 crit_output, quality_target, destroy_on_fail, learned_by_default \
                 FROM recipes ORDER BY profession, rank, id",
            )
            .fetch_all(pool)
            .await
        }
    }
}

/// Один рецепт; `None` — неизвестный id.
/// M60: название выходного предмета рецепта — для строки журнала
/// «Изготовление … прервано» (`None` — рецепт/предмет неизвестен).
pub async fn output_name(pool: &PgPool, recipe_id: &str) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT d.name FROM recipes r JOIN item_defs d ON d.id = r.output_type \
         WHERE r.id = $1",
    )
    .bind(recipe_id)
    .fetch_optional(pool)
    .await
}

pub async fn recipe(pool: &PgPool, recipe_id: &str) -> Result<Option<RecipeRow>, sqlx::Error> {
    sqlx::query_as::<_, RecipeRow>(
        "SELECT id, name, profession, rank, required_level, station, tool_type, requires, inputs, \
         time_s, xp_profession, output_type, output_qty, station_label, \
         crit_output, quality_target, destroy_on_fail, learned_by_default \
         FROM recipes WHERE id = $1",
    )
    .bind(recipe_id)
    .fetch_optional(pool)
    .await
}

/// M43e: рецепты, выученные персонажем (тренер/свитки).
pub async fn learned_recipes(pool: &PgPool, char_id: &str) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT recipe_id FROM character_recipes WHERE character_id = $1 ORDER BY recipe_id",
    )
    .bind(char_id)
    .fetch_all(pool)
    .await
}

/// M43e: выучить рецепт; `false` — уже известен.
pub async fn learn_recipe<'e, E: sqlx::Executor<'e, Database = sqlx::Postgres>>(
    exec: E,
    char_id: &str,
    recipe_id: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO character_recipes (character_id, recipe_id) \
         VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(char_id)
    .bind(recipe_id)
    .execute(exec)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// M43e: сброс профессии — забыть её рецепты (базовые остаются видны).
pub async fn forget_recipes(
    pool: &PgPool,
    char_id: &str,
    profession: &str,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "DELETE FROM character_recipes cr USING recipes r \
         WHERE cr.recipe_id = r.id AND cr.character_id = $1 AND r.profession = $2",
    )
    .bind(char_id)
    .bind(profession)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Активные джобы персонажа (для UI/проверки).
pub async fn active_jobs(pool: &PgPool, char_id: &str) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM craft_jobs WHERE character_id = $1")
        .bind(char_id)
        .fetch_one(pool)
        .await
}

/// Создать джоб (ингредиенты уже списаны) → id.
pub async fn enqueue(
    pool: &PgPool,
    char_id: &str,
    recipe: &RecipeRow,
    qty: i64,
    finishes_at: f64,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO craft_jobs \
           (character_id, recipe_id, qty, output_type, output_qty, finishes_at) \
         VALUES ($1, $2, $3, $4, $5, to_timestamp($6)) RETURNING id",
    )
    .bind(char_id)
    .bind(&recipe.id)
    .bind(crate::db::items::qty_i32(qty))
    .bind(&recipe.output_type)
    .bind(recipe.output_qty)
    .bind(finishes_at)
    .fetch_one(pool)
    .await
}

/// Готовые джобы (finishes_at ≤ now) с данными выдачи.
pub async fn ready_jobs(
    pool: &PgPool,
    now: f64,
) -> Result<Vec<(i64, String, String, i64, i64)>, sqlx::Error> {
    // (id, character_id, recipe_id, total_output_qty, profession_xp)
    sqlx::query_as::<_, (i64, String, String, i64, i64)>(
        "SELECT j.id, j.character_id, j.recipe_id, \
                (j.output_qty::BIGINT) * j.qty, (r.xp_profession::BIGINT) * j.qty \
         FROM craft_jobs j JOIN recipes r ON r.id = j.recipe_id \
         WHERE j.finishes_at <= to_timestamp($1) ORDER BY j.id",
    )
    .bind(now)
    .fetch_all(pool)
    .await
}

/// Забрать готовый джоб; `false` — уже забран.
pub async fn take_job(pool: &PgPool, job_id: i64) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM craft_jobs WHERE id = $1")
        .bind(job_id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() == 1)
}

/// M43: сохранить входы активного крафта (возврат при рестарте).
pub async fn set_active_inputs(
    pool: &PgPool,
    char_id: &str,
    inputs: &serde_json::Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO craft_active (character_id, inputs) VALUES ($1, $2) \
         ON CONFLICT (character_id) DO UPDATE SET inputs = EXCLUDED.inputs",
    )
    .bind(char_id)
    .bind(inputs)
    .execute(pool)
    .await?;
    Ok(())
}

/// M43: входы активного крафта персонажа.
pub async fn active_inputs(
    pool: &PgPool,
    char_id: &str,
) -> Result<Option<serde_json::Value>, sqlx::Error> {
    sqlx::query_scalar("SELECT inputs FROM craft_active WHERE character_id = $1")
        .bind(char_id)
        .fetch_optional(pool)
        .await
}

/// M43: убрать запись активного крафта.
pub async fn clear_active(pool: &PgPool, char_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM craft_active WHERE character_id = $1")
        .bind(char_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// M100: выдать свитки за старые изученные рецепты (миграция 0052).
/// В одной транзакции: каждому персонажу — по свитку из `item_defs`,
/// затем маркеры удаляются. `Ok(0)` — конвертировать нечего.
pub async fn grant_migrated_scrolls(pool: &PgPool) -> Result<u64, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let rows = sqlx::query_as::<_, (String, String)>(
        "SELECT m.character_id, d.id \
         FROM recipe_scroll_migration m \
         JOIN item_defs d ON d.stats->>'recipe_id' = m.recipe_id \
         ORDER BY m.character_id, m.recipe_id",
    )
    .fetch_all(&mut *tx)
    .await?;
    for (char_id, def_id) in &rows {
        sqlx::query(
            "INSERT INTO items (character_id, def_id, qty, sort_order) \
             VALUES ($1, $2, 1, COALESCE((SELECT MAX(sort_order) + 1 \
             FROM items WHERE character_id = $1), 0))",
        )
        .bind(char_id)
        .bind(def_id)
        .execute(&mut *tx)
        .await?;
    }
    if !rows.is_empty() {
        sqlx::query("DELETE FROM recipe_scroll_migration")
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(rows.len() as u64)
}
