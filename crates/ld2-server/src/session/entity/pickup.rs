//! Подбор наземного предмета (M20/F20c). Вынесено из entity.rs
//! (бюджет RF0e); M43f: после подбора пересчитываются цели
//! `collect`/`deliver` поручений — трекер обновляется сразу.

use crate::consts::GENDER_MALE;
use crate::db;
use ld2_protocol::evt::{EntityDespawn, ItemAdded, ItemState};
use ld2_protocol::names;
use ld2_protocol::ErrorCode;
use tracing::warn;

use super::super::rules::item_snapshot;
use super::super::{event_payload_text, out_event, Out, Session};

impl Session {
    /// `cmd/item.drop` (§7): полный выброс → `evt/item/removed`
    /// (reason=dropped), частичный → `evt/item/state` с новым qty.
    /// M20/F20c: подобрать наземный предмет — место в инвентаре
    /// проверяется до изъятия (паритет `take_loot`), изъятие из мира
    /// атомарно (гонка двух подбирающих → `E_ITEM_GONE`).
    pub(crate) async fn ground_pickup(
        &mut self,
        seq: u32,
        char_id: &str,
        ground: crate::world::GroundItem,
    ) -> Vec<Out> {
        let current = self.current_location(char_id).await;
        if ground.location_id != current {
            return vec![Self::err(seq, ErrorCode::TargetGone, "предмета нет")];
        }
        let pool = self.state.pool.clone();
        let Some(def) = (match db::items::def(&pool, &ground.def_id).await {
            Ok(def) => def,
            Err(e) => {
                warn!("подбор (определение): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        }) else {
            return vec![Self::err(seq, ErrorCode::Internal, "нет определения")];
        };
        let slots = self.state.config.gameplay.inventory.slots;
        // R-dnd: предмет с состоянием (заточка/камни/бонусы) занимает
        // отдельную строку — место проверяем строго (в «простой» стак
        // не складывается, иначе камни теряются — заказчик).
        let stateful = ground.stateful();
        let fits = if stateful {
            match db::items::has_space(&pool, char_id, i64::from(slots)).await {
                Ok(fits) => fits,
                Err(e) => {
                    warn!("подбор (слоты): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            }
        } else {
            match Self::take_loot_fits(&pool, char_id, &ground.def_id, slots).await {
                Ok(fits) => fits,
                Err(e) => {
                    warn!("подбор (слоты): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            }
        };
        if !fits {
            return vec![Self::err(
                seq,
                ErrorCode::InventoryFull,
                "инвентарь заполнен",
            )];
        }
        let taken = {
            let mut world = self.state.world.lock().expect("мир");
            world.take_ground(&ground.id)
        };
        let Some(taken) = taken else {
            return vec![Self::err(seq, ErrorCode::ItemGone, "уже подобрано")];
        };
        let (row, stacked) = if stateful {
            // Восстановление состояния — отдельная запись (M18: в
            // «простой» стак не складывается).
            match db::items::insert_stateful(
                &pool,
                char_id,
                &taken.def_id,
                taken.qty,
                i32::try_from(taken.upgrade).unwrap_or(i32::MAX),
                &taken.sockets,
                taken.bonuses.clone(),
            )
            .await
            {
                Ok(r) => (r, false),
                Err(e) => {
                    warn!("подбор (восстановление): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            }
        } else {
            match db::items::grant_stacking(&pool, char_id, &taken.def_id, taken.qty).await {
                Ok(v) => v,
                Err(e) => {
                    warn!("подбор (выдача): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            }
        };
        // Снять с земли — всем в локации (объект исчезает).
        // R-dnd: подбор — в despawn имя/пол подобрал(а) для журнала
        // («Вы подняли…» / «{имя} подобрал(а)…»).
        let (picked_name, picked_gender) = self
            .char
            .as_ref()
            .map(|c| (c.name.clone(), c.gender.clone()))
            .unwrap_or_else(|| ("Игрок".into(), GENDER_MALE.into()));
        let despawn_text = event_payload_text(
            names::EVT_ENTITY_DESPAWN,
            &EntityDespawn {
                entity_id: taken.id.clone(),
                location_id: taken.location_id.clone(),
                kind: Some(ld2_protocol::types::EntityKind::Object),
                picked_by: Some(picked_name),
                picked_gender: Some(picked_gender),
                text: None,
            },
        );
        {
            let world = self.state.world.lock().expect("мир");
            for addr in world.chars_in_location(&taken.location_id) {
                if let Some(text) = &despawn_text {
                    world.send_to_char(&addr, text.clone());
                }
            }
        }
        // Выдача себе — стак → патч qty, иначе added (паритет take_loot).
        let mut item = item_snapshot(&row, &def);
        let ev = if stacked {
            let mut patch = serde_json::Map::new();
            patch.insert("qty".into(), serde_json::json!(row.qty));
            out_event(
                names::EVT_ITEM_STATE,
                None,
                serde_json::to_value(ItemState {
                    uid: row.uid.clone(),
                    patch,
                })
                .unwrap_or_default(),
            )
        } else {
            // Унификация журнала (заказчик): подбор — строку даёт
            // despawn («Вы подняли…»); added с маркером picked стор
            // не дублирует.
            item.extra.insert("picked".into(), serde_json::json!(true));
            out_event(
                names::EVT_ITEM_ADDED,
                None,
                serde_json::to_value(ItemAdded { item }).unwrap_or_default(),
            )
        };
        // M43f: поручения (collect/deliver) — прогресс после подбора.
        let mut outs = vec![Self::ack_payload(seq, &serde_json::json!({})), ev];
        outs.extend(Self::quest_errand_outs(self, &pool, char_id).await);
        outs
    }
}
