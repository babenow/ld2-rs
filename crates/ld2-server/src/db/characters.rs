//! Репозиторий персонажей (миграция 0003, ФР-02): живые строки аккаунта,
//! soft delete, монотонный `state_version` (§3).

use sqlx::PgPool;

/// Строка `characters` для сборки §5/§3-состояния.
#[derive(Debug, sqlx::FromRow)]
pub struct CharacterRow {
    pub id: String,
    pub name: String,
    pub profile: String,
    /// M18/F34: пол (`male`/`female`) — из `char.create`.
    pub gender: String,
    pub location_id: String,
    pub hp_cur: i32,
    pub hp_max: i32,
    pub mp_cur: i32,
    pub mp_max: i32,
    /// M96: очки опыта (бывший XP-пул; тратятся у тренеров навыков).
    pub xp_points: i64,
    /// M96: очки талантов (начисляются уровнем, трата — позже).
    pub talent_points: i64,
    /// M102: запас рунной энергии (прок и каст рун).
    pub rune_energy: i32,
    /// M15/F24: весь опыт за убийства и квесты — уровень персонажа.
    pub total_xp: i64,
    pub state_version: i64,
    /// Базовые/квестовые атрибуты (skills.md §1; JSONB, старт — все 10).
    pub attrs: serde_json::Value,
}

/// Живые персонажи аккаунта (для `char.list` и `evt/session.start` §5).
pub async fn list(pool: &PgPool, account_id: i64) -> Result<Vec<CharacterRow>, sqlx::Error> {
    sqlx::query_as::<_, CharacterRow>(
        "SELECT id, name, profile, gender, location_id, hp_cur, hp_max, \
         mp_cur, mp_max, xp_points, talent_points, rune_energy, total_xp, state_version, attrs \
         FROM characters \
         WHERE account_id = $1 AND deleted_at IS NULL ORDER BY created_at",
    )
    .bind(account_id)
    .fetch_all(pool)
    .await
}

/// Сколько живых персонажей у аккаунта (лимит слотов, D25/DoD M2).
pub async fn count_alive(pool: &PgPool, account_id: i64) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM characters \
         WHERE account_id = $1 AND deleted_at IS NULL",
    )
    .bind(account_id)
    .fetch_one(pool)
    .await
}

/// M24: id персонажа по имени (админ-панель: выдача игроку по имени,
/// в т.ч. оффлайн); `None` — нет такого/удалён.
pub async fn id_by_name(pool: &PgPool, name: &str) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT id FROM characters WHERE name = $1 AND deleted_at IS NULL")
        .bind(name)
        .fetch_optional(pool)
        .await
}

/// Новый персонаж; `None` — имя занято среди живых (частичный UNIQUE-индекс
/// → `E_NAME_TAKEN`).
pub async fn create(
    pool: &PgPool,
    account_id: i64,
    name: &str,
    profile: &str,
    gender: &str,
) -> Result<Option<CharacterRow>, sqlx::Error> {
    sqlx::query_as::<_, CharacterRow>(
        "INSERT INTO characters (account_id, name, profile, gender) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (name) WHERE deleted_at IS NULL DO NOTHING \
         RETURNING id, name, profile, gender, location_id, hp_cur, hp_max, \
                  mp_cur, mp_max, xp_points, talent_points, rune_energy, total_xp, state_version, attrs",
    )
    .bind(account_id)
    .bind(name)
    .bind(profile)
    .bind(gender)
    .fetch_optional(pool)
    .await
}

/// Персонаж аккаунта (живой); `None` — не найден/чужой → «персонаж не найден».
pub async fn find(
    pool: &PgPool,
    account_id: i64,
    char_id: &str,
) -> Result<Option<CharacterRow>, sqlx::Error> {
    sqlx::query_as::<_, CharacterRow>(
        "SELECT id, name, profile, gender, location_id, hp_cur, hp_max, \
         mp_cur, mp_max, xp_points, talent_points, rune_energy, total_xp, state_version, attrs \
         FROM characters \
         WHERE id = $1 AND account_id = $2 AND deleted_at IS NULL",
    )
    .bind(char_id)
    .bind(account_id)
    .fetch_optional(pool)
    .await
}

/// Атомарный бамп `state_version` (§3) → новая версия.
pub async fn bump_state_version(pool: &PgPool, char_id: &str) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "UPDATE characters SET state_version = state_version + 1 \
         WHERE id = $1 RETURNING state_version",
    )
    .bind(char_id)
    .fetch_one(pool)
    .await
}

/// Строка персонажа без проверки владельца (внутренние нужды сессии:
/// перезагрузка состояния после мутаций).
pub async fn get(pool: &PgPool, char_id: &str) -> Result<Option<CharacterRow>, sqlx::Error> {
    sqlx::query_as::<_, CharacterRow>(
        "SELECT id, name, profile, gender, location_id, hp_cur, hp_max, \
         mp_cur, mp_max, xp_points, talent_points, rune_energy, total_xp, state_version, attrs \
         FROM characters WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(char_id)
    .fetch_optional(pool)
    .await
}

/// Текущее HP персонажа (зелья, ФР-07).
pub async fn set_hp(pool: &PgPool, char_id: &str, hp_cur: i32) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE characters SET hp_cur = $2 WHERE id = $1")
        .bind(char_id)
        .bind(hp_cur)
        .execute(pool)
        .await?;
    Ok(())
}

/// R14: атомарный относительный урон — `GREATEST(0, hp_cur - $1)`
/// с RETURNING (гонка тик-урона и лечения больше не теряет урон —
/// обе стороны писали абсолютное значение). `None` — персонажа нет.
pub async fn damage_hp(
    pool: &PgPool,
    char_id: &str,
    amount: i64,
) -> Result<Option<(i32, i32)>, sqlx::Error> {
    sqlx::query_as::<_, (i32, i32)>(
        "UPDATE characters SET hp_cur = GREATEST(0, hp_cur - $2) \
         WHERE id = $1 AND deleted_at IS NULL RETURNING hp_cur, hp_max",
    )
    .bind(char_id)
    .bind(i32::try_from(amount.max(0)).unwrap_or(i32::MAX))
    .fetch_optional(pool)
    .await
}

/// M30: пересчёт максимумов HP/MP (формулы `character-params.md` §2.1/§1.1)
/// — кэш колонок `hp_max`/`mp_max`; текущие значения клампятся к новым
/// границам. `None` — персонажа нет.
pub async fn set_max(
    pool: &PgPool,
    char_id: &str,
    hp_max: i64,
    mp_max: i64,
) -> Result<bool, sqlx::Error> {
    let hp = i32::try_from(hp_max.clamp(1, i64::from(i32::MAX))).unwrap_or(i32::MAX);
    let mp = i32::try_from(mp_max.clamp(0, i64::from(i32::MAX))).unwrap_or(i32::MAX);
    let affected = sqlx::query(
        "UPDATE characters SET hp_max = $2, mp_max = $3, \
         hp_cur = LEAST(hp_cur, $2), mp_cur = LEAST(mp_cur, $3) \
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(char_id)
    .bind(hp)
    .bind(mp)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(affected > 0)
}

/// R14: атомарное относительное лечение — `LEAST(hp_max, hp_cur + $1)`
/// с RETURNING (клампится к максимуму). `None` — персонажа нет.
pub async fn heal_hp(
    pool: &PgPool,
    char_id: &str,
    amount: i64,
) -> Result<Option<(i32, i32)>, sqlx::Error> {
    sqlx::query_as::<_, (i32, i32)>(
        "UPDATE characters SET hp_cur = LEAST(hp_max, hp_cur + $2) \
         WHERE id = $1 AND deleted_at IS NULL RETURNING hp_cur, hp_max",
    )
    .bind(char_id)
    .bind(i32::try_from(amount.max(0)).unwrap_or(i32::MAX))
    .fetch_optional(pool)
    .await
}

/// M87: относительное восстановление маны зельем — `LEAST(mp_max, mp_cur + $2)`
/// с RETURNING (клампится к максимуму). `None` — персонажа нет.
pub async fn restore_mp(
    pool: &PgPool,
    char_id: &str,
    amount: i64,
) -> Result<Option<(i32, i32)>, sqlx::Error> {
    sqlx::query_as::<_, (i32, i32)>(
        "UPDATE characters SET mp_cur = LEAST(mp_max, mp_cur + $2) \
         WHERE id = $1 AND deleted_at IS NULL RETURNING mp_cur, mp_max",
    )
    .bind(char_id)
    .bind(i32::try_from(amount.max(0)).unwrap_or(i32::MAX))
    .fetch_optional(pool)
    .await
}

/// Текущая мана (реген по тику, §2.4; M12.5b).
pub async fn set_mp(pool: &PgPool, char_id: &str, mp_cur: i32) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE characters SET mp_cur = $2 WHERE id = $1")
        .bind(char_id)
        .bind(mp_cur)
        .execute(pool)
        .await?;
    Ok(())
}

/// M17/F30e: ресурс персонажа (cur/max) — старт по профилю и боевые
/// изменения (ярость/энергия используют те же колонки mp_*).
pub async fn set_resource(
    pool: &PgPool,
    char_id: &str,
    cur: i32,
    max: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE characters SET mp_cur = $2, mp_max = $3 WHERE id = $1")
        .bind(char_id)
        .bind(cur)
        .bind(max)
        .execute(pool)
        .await
        .map(|_| ())
}
/// Респаун (смерть, ФР-06): hp полное + позиция = спавн + бамп версии
/// одним UPDATE (D27) → `(hp_cur, hp_max, state_version)`.
pub async fn respawn(
    pool: &PgPool,
    char_id: &str,
    location_id: &str,
) -> Result<Option<(i32, i32, i64)>, sqlx::Error> {
    sqlx::query_as::<_, (i32, i32, i64)>(
        "UPDATE characters SET hp_cur = hp_max, location_id = $2, \
         state_version = state_version + 1 WHERE id = $1 \
         RETURNING hp_cur, hp_max, state_version",
    )
    .bind(char_id)
    .bind(location_id)
    .fetch_optional(pool)
    .await
}

/// Soft delete (имя освобождается через частичный индекс).
pub async fn soft_delete(
    pool: &PgPool,
    account_id: i64,
    char_id: &str,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE characters SET deleted_at = now() \
         WHERE id = $1 AND account_id = $2 AND deleted_at IS NULL",
    )
    .bind(char_id)
    .bind(account_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// M96: начислить общий опыт персонажа (убийства и квесты) — растёт всегда,
/// даже когда навык на гейте/потолке и его XP не изменился.
/// R6: исполнитель — параметр (pool или внешняя транзакция).
pub async fn add_total_xp<'e, E: sqlx::Executor<'e, Database = sqlx::Postgres>>(
    exec: E,
    char_id: &str,
    amount: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE characters SET total_xp = total_xp + $2 \
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(char_id)
    .bind(amount)
    .execute(exec)
    .await?;
    Ok(())
}

/// M96: очки опыта за каждый новый уровень; M97: очки талантов — только
/// за уровни начиная с 10-го. Возвращает новые остатки
/// `(xp_points, talent_points)`.
pub async fn add_level_points<'e, E: sqlx::Executor<'e, Database = sqlx::Postgres>>(
    exec: E,
    char_id: &str,
    xp_levels: i64,
    talent_levels: i64,
) -> Result<(i64, i64), sqlx::Error> {
    sqlx::query_as::<_, (i64, i64)>(
        "UPDATE characters SET xp_points = xp_points + $2, \
                talent_points = talent_points + $3 \
         WHERE id = $1 RETURNING xp_points, talent_points",
    )
    .bind(char_id)
    .bind(xp_levels.max(0))
    .bind(talent_levels.max(0))
    .fetch_one(exec)
    .await
}

/// M102: списать рунную энергию (атомарно); `None` — не хватает.
pub async fn spend_rune_energy(
    pool: &PgPool,
    char_id: &str,
    cost: i32,
) -> Result<Option<i32>, sqlx::Error> {
    sqlx::query_scalar(
        "UPDATE characters SET rune_energy = rune_energy - $2 \
         WHERE id = $1 AND rune_energy >= $2 RETURNING rune_energy",
    )
    .bind(char_id)
    .bind(cost)
    .fetch_optional(pool)
    .await
}

/// M102: восстановить рунную энергию до `max`; возвращает новое значение.
pub async fn add_rune_energy(
    pool: &PgPool,
    char_id: &str,
    amount: i32,
    max: i32,
) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar(
        "UPDATE characters SET rune_energy = LEAST($3, rune_energy + $2) \
         WHERE id = $1 RETURNING rune_energy",
    )
    .bind(char_id)
    .bind(amount)
    .bind(max)
    .fetch_one(pool)
    .await
}

/// M102: установить рунную энергию (тесты/админ).
pub async fn set_rune_energy(pool: &PgPool, char_id: &str, energy: i32) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE characters SET rune_energy = $2 WHERE id = $1")
        .bind(char_id)
        .bind(energy)
        .execute(pool)
        .await?;
    Ok(())
}
