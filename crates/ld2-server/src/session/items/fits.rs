//! Проверка места под подбор (M18/F58f, M28). Вынесено из items.rs
//! (бюджет RF0e).

use crate::db;

use super::{Out, Session};

impl Session {
    /// M18/F58f: поместится ли подбираемое в рюкзак — **по стакам**:
    /// «простой» однотипный стак есть → место не нужно (складываем);
    /// иначе — свободный слот. `false` — инвентарь заполнен (вызывающий
    /// возвращает `InventoryFull`), `Err` — ошибка БД.
    pub(crate) async fn take_loot_fits(
        pool: &sqlx::PgPool,
        char_id: &str,
        def_id: &str,
        slots: u32,
    ) -> Result<bool, sqlx::Error> {
        if db::items::stackable_exists(pool, char_id, def_id).await? {
            return Ok(true);
        }
        // M28: ёмкость = база + надетые сумки; надетое место не занимает.
        db::items::has_space(pool, char_id, i64::from(slots)).await
    }

    /// M43f: Out-события `evt/quest/progress|updated` по изменившимся
    /// целям `collect`/`deliver` после изменения инвентаря (подбор лута).
    pub(crate) async fn quest_errand_outs(
        session: &mut Session,
        pool: &sqlx::PgPool,
        char_id: &str,
    ) -> Vec<Out> {
        let location = session.current_location(char_id).await;
        crate::session::quests::errand::quest_errand_updates(pool, char_id, &location)
            .await
            .into_iter()
            .map(|(ty, payload)| super::out_event(&ty, None, payload))
            .collect()
    }
}
