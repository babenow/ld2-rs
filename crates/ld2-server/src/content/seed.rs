//! Сид, догрузка и горячая перезагрузка контента (D26/M27).

use super::*;

/// Сид контента в PostgreSQL (D26). Вызывается при старте сервера и
/// подкомандой `seed` (M27): перечитывает каталог и применяет изменения.
pub async fn seed(pool: &PgPool, dir: impl AsRef<Path>) -> Result<SeedReport, ContentError> {
    let dir = dir.as_ref();
    let content = load(dir)?;
    validate(&content)?;
    // E6: версия — по всем 8 файлам (включая dialogs/shops), а не только
    // по типизированному сиду: правка диалогов/магазинов меняет версию.
    let raw = ld2_content::RawContent::load(dir)?;
    let version = content_version(&raw)?;
    seed_content(pool, &content, version).await
}

/// Загрузка контента через общую схему (`ld2-content`): типы/чтение —
/// одни для сервера и редактора (E1).
pub fn load(dir: &Path) -> Result<GameContent, ContentError> {
    ld2_content::load(dir).map_err(ContentError::Load)
}

/// Структурная валидация контента — общая с редактором (`ld2-content`).
pub fn validate(content: &GameContent) -> Result<(), ContentError> {
    match ld2_content::validate(content) {
        Ok(()) => Ok(()),
        // Фатальные проблемы остаются серверным variant'ом (тесты/сообщения).
        Err(ld2_content::ContentError::Invalid(problems)) => Err(ContentError::Invalid(problems)),
        Err(e) => Err(ContentError::Load(e)),
    }
}

/// Дешёвый отпечаток каталога (имя + размер + mtime файлов
/// [`CONTENT_FILES`]): poll сравнивает отпечаток и делает полную
/// загрузку/парсинг только при изменении. `None` — каталог/файлы не
/// читаются (watcher молчит и повторит на следующем тике).
pub fn fingerprint(dir: &Path) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for name in CONTENT_FILES {
        let meta = std::fs::metadata(dir.join(name)).ok()?;
        name.hash(&mut hasher);
        meta.len().hash(&mut hasher);
        let modified = meta.modified().ok()?;
        modified
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos()
            .hash(&mut hasher);
    }
    Some(hasher.finish())
}

/// Горячая перезагрузка (M27 фаза 1): перечитать каталог, провалидировать,
/// идемпотентно применить сид и вернуть части, которые сервер держит в
/// памяти. При ошибке (JSON/валидация/БД) текущее состояние сервера не
/// меняется — вызывающий решает, что делать (см. `reload::reload_state`).
pub async fn reload(pool: &PgPool, dir: impl AsRef<Path>) -> Result<ReloadReport, ContentError> {
    let dir = dir.as_ref();
    let content = load(dir)?;
    validate(&content)?;
    let raw = ld2_content::RawContent::load(dir)?;
    let version = content_version(&raw)?;
    let dialogs = crate::dialogs::load(dir)?;
    let shops = crate::shops::load(dir)?;
    let seeded = seed_content(pool, &content, version).await?;
    Ok(ReloadReport {
        version: seeded.version,
        applied: seeded.applied,
        locations: content.locations.len(),
        items: content.items.len(),
        dialogs,
        shops,
    })
}

/// sha256-версия контента (реализация — в `ld2-content`); E6: по сырым
/// 8 файлам, поэтому включает dialogs/shops.
fn content_version(raw: &ld2_content::RawContent) -> Result<String, ContentError> {
    ld2_content::version_raw(raw).map_err(ContentError::Load)
}

/// M105 (#164): удалить из БД сущности, исчезнувшие из контента.
///
/// Ссылки персонажей закрываются каскадами (`character_quests`,
/// `character_recipes`, `craft_jobs`, `character_professions`); предметы
/// и локации, на которые ещё ссылаются живые строки, **сохраняются** —
/// иначе сид уронил бы FK `items.def_id` или оставил персонажа в
/// несуществующей локации. Вызывается в транзакции сида до коммита.
pub(super) async fn sync_missing(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    content: &GameContent,
) -> Result<(), sqlx::Error> {
    let quests: Vec<String> = content.quests.iter().map(|q| q.id.clone()).collect();
    let recipes: Vec<String> = content.recipes.iter().map(|r| r.id.clone()).collect();
    let professions: Vec<String> = content.professions.iter().map(|p| p.id.clone()).collect();
    let skills: Vec<String> = content.skills.iter().map(|s| s.id.clone()).collect();
    let items: Vec<String> = content.items.iter().map(|i| i.id.clone()).collect();
    let locations: Vec<String> = content.locations.iter().map(|l| l.id.clone()).collect();

    let deleted = sqlx::query("DELETE FROM quests WHERE NOT (id = ANY($1))")
        .bind(&quests)
        .execute(&mut **tx)
        .await?
        .rows_affected();
    tracing::info!(table = "quests", deleted, "сид: удалены исчезнувшие строки");

    let deleted = sqlx::query("DELETE FROM recipes WHERE NOT (id = ANY($1))")
        .bind(&recipes)
        .execute(&mut **tx)
        .await?
        .rows_affected();
    tracing::info!(
        table = "recipes",
        deleted,
        "сид: удалены исчезнувшие строки"
    );

    let deleted = sqlx::query("DELETE FROM character_skills WHERE NOT (skill_id = ANY($1))")
        .bind(&skills)
        .execute(&mut **tx)
        .await?
        .rows_affected();
    if deleted > 0 {
        tracing::warn!(rows = deleted, "сид: удалён прогресс исчезнувших навыков");
    }

    let deleted = sqlx::query("DELETE FROM professions WHERE NOT (id = ANY($1))")
        .bind(&professions)
        .execute(&mut **tx)
        .await?
        .rows_affected();
    tracing::info!(
        table = "professions",
        deleted,
        "сид: удалены исчезнувшие строки"
    );

    let deleted = sqlx::query("DELETE FROM skills WHERE NOT (id = ANY($1))")
        .bind(&skills)
        .execute(&mut **tx)
        .await?
        .rows_affected();
    tracing::info!(table = "skills", deleted, "сид: удалены исчезнувшие строки");

    let deleted = sqlx::query(
        "DELETE FROM item_defs d WHERE NOT (d.id = ANY($1)) \
         AND NOT EXISTS (SELECT 1 FROM items i WHERE i.def_id = d.id)",
    )
    .bind(&items)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    tracing::info!(
        table = "item_defs",
        deleted,
        "сид: удалены исчезнувшие строки"
    );

    let deleted = sqlx::query(
        "DELETE FROM locations l WHERE NOT (l.id = ANY($1)) \
         AND NOT EXISTS (SELECT 1 FROM characters c WHERE c.location_id = l.id)",
    )
    .bind(&locations)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    tracing::info!(
        table = "locations",
        deleted,
        "сид: удалены исчезнувшие строки"
    );

    let kept: Vec<String> =
        sqlx::query_scalar("SELECT id FROM item_defs WHERE NOT (id = ANY($1)) ORDER BY id")
            .bind(&items)
            .fetch_all(&mut **tx)
            .await?;
    if !kept.is_empty() {
        tracing::warn!(?kept, "сид: предметы сохранены — на них ссылаются инстансы");
    }
    let kept: Vec<String> =
        sqlx::query_scalar("SELECT id FROM locations WHERE NOT (id = ANY($1)) ORDER BY id")
            .bind(&locations)
            .fetch_all(&mut **tx)
            .await?;
    if !kept.is_empty() {
        tracing::warn!(?kept, "сид: локации сохранены — в них стоят персонажи");
    }
    Ok(())
}
