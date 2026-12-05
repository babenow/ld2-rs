//! RF1m: экономика (M14/M16) — витрина магазина, покупка с учётом скидки
//! и события изменения золота/инвентаря; поля `Session` приватны для модуля.

use ld2_protocol::names;

use ld2_protocol::cmd::{ShopBuy, ShopBuyback, ShopList, ShopSell};
use ld2_protocol::envelope::Envelope;
use ld2_protocol::evt::{ItemAdded, ItemRemovalReason, ItemRemoved, ItemState};
use ld2_protocol::ErrorCode;
use tracing::warn;

use super::rules::item_snapshot;
use super::{out_event, Out, Session};
use crate::db;

impl Session {
    /// F29a: события списания стаков монет — патч `qty` уцелевшего
    /// стака либо `evt/item/removed` опустевшего (Consumed).
    pub(super) fn money_events(changes: Vec<(String, Option<i64>)>) -> Vec<Out> {
        Self::money_events_with_reason(changes, ItemRemovalReason::Consumed)
    }
    /// M97-fix: то же с явной причиной убыли (квест → `Quest`).
    pub(super) fn money_events_with_reason(
        changes: Vec<(String, Option<i64>)>,
        reason: ItemRemovalReason,
    ) -> Vec<Out> {
        changes
            .into_iter()
            .map(|(uid, new_qty)| match new_qty {
                Some(qty) => {
                    let mut patch = serde_json::Map::new();
                    patch.insert("qty".into(), serde_json::json!(qty));
                    out_event(
                        names::EVT_ITEM_STATE,
                        None,
                        serde_json::to_value(ItemState { uid, patch }).unwrap_or_default(),
                    )
                }
                None => out_event(
                    names::EVT_ITEM_REMOVED,
                    None,
                    serde_json::to_value(ItemRemoved { uid, reason }).unwrap_or_default(),
                ),
            })
            .collect()
    }

    /// Скидка персонажа в bp: аккаунт (премиум — SQL,
    /// `accounts.shop_discount_bp`) + навыки из
    /// `[gameplay.shop].skill_discounts` (множитель за ранг); потолок
    /// применяет `shops::buy_price_gold`.
    pub(super) async fn shop_discount_bp(&self, char_id: &str, seq: u32) -> Result<i64, Out> {
        let pool = &self.state.pool;
        let account_id = self.account_id.expect("require_auth выше");
        let account_bp = match db::accounts::shop_discount_bp(pool, account_id).await {
            Ok(bp) => bp,
            Err(e) => {
                warn!("shop (скидка аккаунта): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        };
        let mut ranks = std::collections::HashMap::new();
        match db::skills::learned(pool, char_id).await {
            Ok(rows) => {
                for skill in rows {
                    ranks.insert(skill.skill_id, i64::from(skill.rank));
                }
            }
            Err(e) => {
                warn!("shop (навыки): {e}");
                return Err(Self::err(seq, ErrorCode::Internal, "внутренняя ошибка"));
            }
        }
        let skills_bp = crate::shops::skill_discount_bp(
            &self.state.config.gameplay.shop.skill_discounts,
            &ranks,
        );
        Ok(account_bp + skills_bp)
    }

    /// `cmd/shop.list` (M18/F39): товары NPC с ценами (база `gold_value`
    /// × наценки × скидка bp → `rate`); ack `{shop: {tabs, buyback, sell}}`.
    pub(super) async fn shop_list(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<ShopList>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let entity = match self.require_npc(seq, &cmd.entity_id).await {
            Ok(entity) => entity,
            Err(out) => return vec![out],
        };
        let Some(shop) = self.state.content().shops.get(&entity.id).cloned() else {
            return vec![Self::err(seq, ErrorCode::TargetGone, "нет магазина")];
        };
        let discount_bp = match self.shop_discount_bp(&char_id, seq).await {
            Ok(bp) => bp,
            Err(out) => return vec![out],
        };
        // M70: остатки склада торговца (респавн — лениво при обращении).
        let (restock_in_s, restock_s, restock_at, stock, shop_dirty) = {
            let mut world = self.state.world.lock().expect("мир");
            let (left, items, _restocked) = world.shop_stock(&entity.id, crate::time::now_ms());
            (
                left,
                world.shop_restock_s(&entity.id),
                // M75: один точный таймер на торговца для всех игроков.
                world.shop_restock_at(&entity.id),
                items,
                world.take_shop_dirty(),
            )
        };
        let cfg = &self.state.config.gameplay.shop;
        let pool = &self.state.pool;
        // M75: склад общий и переживает перезапуск — сохраняем изменения.
        crate::db::shop::save_quiet(pool, shop_dirty).await;

        // M24: надстройки/удаления магазина — снимок под блокировкой мира.
        let (extra_slots, removed) = {
            let world = self.state.world.lock().expect("мир");
            crate::shops::shop_overlay(&world, &entity.id, &shop)
        };
        let mut tabs = Vec::new();
        for (tab_idx, currency) in shop.currencies.iter().enumerate() {
            let cur_def = match db::items::def(pool, &currency.currency).await {
                Ok(Some(def)) => def,
                Ok(None) => {
                    warn!("shop.list (валюта {}): нет определения", currency.currency);
                    continue;
                }
                Err(e) => {
                    warn!("shop.list (валюта): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            };
            let mut items = Vec::new();
            // M24: контент без удалённых админом + надстройка (таб0).
            let mut entries: Vec<String> = currency
                .items
                .iter()
                .enumerate()
                .filter(|(idx, _)| !removed.contains(&(tab_idx, *idx)))
                .map(|(_, id)| id.clone())
                .collect();
            if tab_idx == 0 {
                entries.extend(extra_slots.iter().flatten().cloned());
            }
            for item_id in entries {
                // M70c: распроданный товар остаётся с нулём — «Все раскупили».
                let left = stock.get(&item_id).copied().unwrap_or(1);
                let Some(def) = (match db::items::def(pool, &item_id).await {
                    Ok(Some(def)) => Some(def),
                    Ok(None) => None,
                    Err(e) => {
                        warn!("shop.list (товар {item_id}): {e}");
                        return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                    }
                }) else {
                    warn!("shop.list (товар {item_id}): нет определения");
                    continue;
                };
                let gold = crate::shops::buy_price_gold(
                    i64::from(def.gold_value),
                    cfg.server_markup,
                    shop.markup,
                    discount_bp,
                    cfg.max_discount_bp,
                );
                let unit = i64::from(def.qty).max(1);
                // M18/F40: полный снапшот на виртуальной строке.
                let virtual_row = virtual_shop_row(&def, unit);
                let item_value =
                    serde_json::to_value(item_snapshot(&virtual_row, &def)).unwrap_or_default();
                items.push(serde_json::json!({
                    "def_id": def.id,
                    "name": def.name,
                    "rarity": def.rarity,
                    "price": crate::shops::price_in_currency(gold, currency.rate),
                    "qty": unit,
                    "stock": left,
                    "item": item_value,
                }));
            }
            tabs.push(serde_json::json!({
                "currency": currency.currency,
                "currency_name": cur_def.name,
                "rate": currency.rate,
                "items": items,
            }));
        }
        // M70b: лоты выкупа — что персонаж продал этому торговцу.
        let buyback = match db::buyback::list(pool, &char_id, &entity.id).await {
            Ok(rows) => {
                let mut lots = Vec::with_capacity(rows.len());
                for lot in rows {
                    let Some(def_id) = lot.item.get("def_id").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let def_id = def_id.to_string();
                    let Some(def) = (match db::items::def(pool, &def_id).await {
                        Ok(def) => def,
                        Err(e) => {
                            warn!("shop.list (выкуп {def_id}): {e}");
                            None
                        }
                    }) else {
                        continue;
                    };
                    let row = buyback_item_row(&lot.item, &def_id, &lot.id);
                    lots.push(serde_json::json!({
                        "id": lot.id,
                        "currency": lot.currency,
                        "name": def.name,
                        "rarity": def.rarity,
                        "price": crate::shops::buyback_price(lot.paid, shop.markup),
                        "qty": row.qty,
                        "item": serde_json::to_value(item_snapshot(&row, &def))
                            .unwrap_or_default(),
                    }));
                }
                lots
            }
            Err(e) => {
                warn!("shop.list (выкуп): {e}");
                Vec::new()
            }
        };
        // M70e: цены продажи — 80% от цены покупки у этого торговца.
        let first_rate = shop.currencies.first().map_or(1.0, |cur| cur.rate);
        let sell = crate::shops::sell_prices(pool, cfg, &shop, first_rate).await;
        let sell = serde_json::to_value(sell).unwrap_or_default();
        vec![Self::ack_payload(
            seq,
            &serde_json::json!({ "shop": {
                "tabs": tabs,
                "buyback": buyback,
                "sell": sell,
                "sell_ratio": self.state.config.gameplay.shop.sell_ratio,
                "restock_in_s": restock_in_s,
                "restock_s": restock_s,
                "restock_at": restock_at,
            } }),
        )]
    }

    /// `cmd/shop.buy` (M18/F39): покупка одной партии — списание
    /// валюты (события стаков, паттерн F29a) + выдача товара
    /// (стак → `evt/item/state`, новый стак → `evt/item/added`).
    /// ack `{}` — изменения уходят событиями.
    pub(super) async fn shop_buy(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<ShopBuy>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let entity = match self.require_npc(seq, &cmd.entity_id).await {
            Ok(entity) => entity,
            Err(out) => return vec![out],
        };
        let Some(shop) = self.state.content().shops.get(&entity.id).cloned() else {
            return vec![Self::err(seq, ErrorCode::TargetGone, "нет магазина")];
        };
        let Some(tab) = shop.currencies.iter().find(|c| c.currency == cmd.currency) else {
            return vec![Self::err(seq, ErrorCode::TargetGone, "нет такой валюты")];
        };
        if !tab.items.contains(&cmd.def_id) {
            return vec![Self::err(seq, ErrorCode::TargetGone, "нет такого товара")];
        }
        let pool = &self.state.pool;
        let currency_def = match db::items::def(pool, &cmd.currency).await {
            Ok(Some(def)) => def,
            _ => {
                return vec![Self::err(
                    seq,
                    ErrorCode::Internal,
                    "нет определения валюты",
                )];
            }
        };
        let item_def = match db::items::def(pool, &cmd.def_id).await {
            Ok(Some(def)) => def,
            _ => {
                return vec![Self::err(
                    seq,
                    ErrorCode::Internal,
                    "нет определения товара",
                )];
            }
        };
        let discount_bp = match self.shop_discount_bp(&char_id, seq).await {
            Ok(bp) => bp,
            Err(out) => return vec![out],
        };
        let cfg = &self.state.config.gameplay.shop;
        let gold = crate::shops::buy_price_gold(
            i64::from(item_def.gold_value),
            cfg.server_markup,
            shop.markup,
            discount_bp,
            cfg.max_discount_bp,
        );
        let price = crate::shops::price_in_currency(gold, tab.rate);
        // M70: количество партий (None — одна) и проверка остатка.
        let qty = cmd.qty.unwrap_or(1).clamp(1, 99);
        let total = price * qty;
        // Партия = qty стака из контента (нужно и в журнале покупки).
        let unit_qty = i64::from(item_def.qty).max(1) * qty;
        // M85: резервируем партии до оплаты — иначе двое покупателей
        // последней партии получали товар, а склад уходил в ноль.
        let (reserved, left, shop_dirty) = {
            let mut world = self.state.world.lock().expect("мир");
            let (_, items, _) = world.shop_stock(&entity.id, crate::time::now_ms());
            let available = items.get(&cmd.def_id).copied().unwrap_or(1);
            let taken = available >= qty && world.shop_take(&entity.id, &cmd.def_id, qty);
            let left = if taken { available - qty } else { available };
            (taken, left, world.take_shop_dirty())
        };
        // M75: реролл и резерв склада сохраняем сразу.
        crate::db::shop::save_quiet(pool, shop_dirty).await;
        if !reserved {
            return vec![Self::err(
                seq,
                ErrorCode::TargetGone,
                format!("товар распродан: в наличии {left}"),
            )];
        }

        // R6: списание валюты и выдача товара — одной транзакцией;
        // ошибка выдачи откатывает списание (дюп/потеря невозможны).
        let (money_events, row, stacked) = {
            let mut tx = match pool.begin().await {
                Ok(tx) => tx,
                Err(e) => {
                    warn!("shop.buy (tx): {e}");
                    self.shop_give_back(&entity.id, &cmd.def_id, qty).await;
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            };
            // M85: покупки персонажа сериализуем (лимит слотов в tx).
            if let Err(e) = db::items::lock_character_tx(&mut tx, &char_id).await {
                warn!("shop.buy (лок): {e}");
                self.shop_give_back(&entity.id, &cmd.def_id, qty).await;
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
            let changes =
                match db::items::consume_by_def_tx(&mut tx, &char_id, &cmd.currency, total).await {
                    Ok(Some(changes)) => changes,
                    Ok(None) => {
                        self.shop_give_back(&entity.id, &cmd.def_id, qty).await;
                        return vec![Self::err(
                            seq,
                            ErrorCode::NotEnoughMoney,
                            format!("не хватает {}: {total}", currency_def.name),
                        )];
                    }
                    Err(e) => {
                        warn!("shop.buy (валюта): {e}");
                        self.shop_give_back(&entity.id, &cmd.def_id, qty).await;
                        return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                    }
                };
            // Выдача товара (партия = qty стака из контента).
            let slots = i64::from(self.state.config.gameplay.inventory.slots);
            let (row, stacked) = match db::items::grant_stacking_tx_limited(
                &mut tx,
                &char_id,
                &cmd.def_id,
                unit_qty,
                slots,
            )
            .await
            {
                Ok(Some(pair)) => pair,
                Ok(None) => {
                    self.shop_give_back(&entity.id, &cmd.def_id, qty).await;
                    return vec![Self::err(
                        seq,
                        ErrorCode::InventoryFull,
                        "инвентарь заполнен",
                    )];
                }
                Err(e) => {
                    warn!("shop.buy (выдача): {e}");
                    self.shop_give_back(&entity.id, &cmd.def_id, qty).await;
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            };
            if let Err(e) = tx.commit().await {
                warn!("shop.buy (commit): {e}");
                self.shop_give_back(&entity.id, &cmd.def_id, qty).await;
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
            (Self::money_events(changes), row, stacked)
        };

        // M72: покупка — своя строка журнала вместо «Вы получили…».
        {
            let world = self.state.world.lock().expect("мир");
            let line = crate::shops::buy_line(unit_qty, &item_def.name, total, &currency_def.name);
            crate::journal::to_char(&world, &char_id, line);
        }
        let mut outs = vec![Self::ack_payload(
            seq,
            &serde_json::json!({
                "qty": qty,
                "price": total,
                "def_id": cmd.def_id,
                "stock": left,
            }),
        )];
        outs.extend(money_events);
        // M72: помеченный снапшот — клиент не пишет «Вы получили…».
        outs.push(crate::shops::marked_item_event(
            &row, &item_def, "buy", stacked,
        ));
        outs
    }
    /// M69: продажа предмета торговцу — доля `gold_value`
    /// (`[gameplay.shop].sell_ratio`) в валюте золотой вкладки магазина.
    /// Персональные предметы продавать можно (передача/аукцион — нет).
    pub(super) async fn shop_sell(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<ShopSell>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let entity = match self.require_npc(seq, &cmd.entity_id).await {
            Ok(entity) => entity,
            Err(out) => return vec![out],
        };
        let Some(shop) = self.state.content().shops.get(&entity.id).cloned() else {
            return vec![Self::err(seq, ErrorCode::TargetGone, "нет магазина")];
        };
        let Some(tab) = shop.currencies.first().cloned() else {
            return vec![Self::err(seq, ErrorCode::TargetGone, "нет валюты")];
        };
        let pool = &self.state.pool;
        let currency_def = match db::items::def(pool, &tab.currency).await {
            Ok(Some(def)) => def,
            Ok(None) => {
                return vec![Self::err(
                    seq,
                    ErrorCode::Internal,
                    "нет определения валюты",
                )];
            }
            Err(e) => {
                warn!("shop.sell (валюта): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let item = match db::items::find(pool, &cmd.item_uid, &char_id).await {
            Ok(Some(item)) => item,
            Ok(None) => return vec![Self::err(seq, ErrorCode::ItemGone, "нет предмета")],
            Err(e) => {
                warn!("shop.sell (предмет): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        if item.equipped_slot.is_some() {
            return vec![Self::err(seq, ErrorCode::ItemGone, "снимите предмет")];
        }
        let def = match db::items::def(pool, &item.def_id).await {
            Ok(Some(def)) => def,
            Ok(None) => return vec![Self::err(seq, ErrorCode::ItemGone, "нет определения")],
            Err(e) => {
                warn!("shop.sell (определение): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let unit_gold =
            match crate::shops::sell_price_checked(&self.state.config.gameplay.shop, &shop, &def) {
                Ok(unit) => unit,
                Err(message) => return vec![Self::err(seq, ErrorCode::ItemGone, message)],
            };
        let qty = cmd
            .qty
            .unwrap_or(i64::from(item.qty))
            .clamp(1, i64::from(item.qty));
        let unit = crate::shops::price_in_currency(unit_gold, tab.rate);
        let total = unit * qty;
        // M70b: лот выкупа — предмет со всем состоянием.
        let lot_item = serde_json::json!({
            "def_id": item.def_id,
            "qty": qty,
            "upgrade": item.upgrade,
            "personal": item.personal,
            "owner": item.owner,
            "history": item.history,
            "sockets": item.sockets,
            "bonuses": item.bonuses,
        });

        let (change, gold_row, stacked) = {
            let mut tx = match pool.begin().await {
                Ok(tx) => tx,
                Err(e) => {
                    warn!("shop.sell (tx): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            };
            let change =
                match db::items::consume_by_uid_tx(&mut tx, &char_id, &cmd.item_uid, qty).await {
                    Ok(Some(change)) => change,
                    _ => {
                        return vec![Self::err(seq, ErrorCode::ItemGone, "нет предмета")];
                    }
                };
            let (gold_row, stacked) =
                match db::items::grant_stacking_tx(&mut tx, &char_id, &tab.currency, total).await {
                    Ok(pair) => pair,
                    Err(e) => {
                        warn!("shop.sell (валюта): {e}");
                        return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                    }
                };
            if let Err(e) = tx.commit().await {
                warn!("shop.sell (commit): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
            (change, gold_row, stacked)
        };

        if let Err(e) =
            db::buyback::add(pool, &char_id, &entity.id, &tab.currency, &lot_item, total).await
        {
            warn!("shop.sell (выкуп): {e}");
        }
        // M72: продажа — «Вы продали N имя за K валюта».
        {
            let world = self.state.world.lock().expect("мир");
            crate::journal::to_char(
                &world,
                &char_id,
                crate::shops::sell_line(qty, &def.name, total, &currency_def.name),
            );
        }
        let mut outs = vec![Self::ack_payload(
            seq,
            &serde_json::json!({ "gold": total }),
        )];
        match change {
            Some(left) => {
                let patch = serde_json::json!({ "qty": left });
                outs.push(out_event(
                    names::EVT_ITEM_STATE,
                    None,
                    serde_json::to_value(ItemState {
                        uid: cmd.item_uid.clone(),
                        patch: patch.as_object().cloned().unwrap_or_default(),
                    })
                    .unwrap_or_default(),
                ));
            }
            None => outs.push(out_event(
                names::EVT_ITEM_REMOVED,
                None,
                serde_json::to_value(ItemRemoved {
                    uid: cmd.item_uid.clone(),
                    reason: ItemRemovalReason::Sold,
                })
                .unwrap_or_default(),
            )),
        }
        // M72: полученная валюта не пишет «Вы получили…» — журналирует сервер.
        let gold = crate::shops::marked_item_event(&gold_row, &currency_def, "sell", stacked);
        outs.push(gold);
        outs
    }

    /// M70b: выкупить проданный лот — полученная при продаже сумма ×
    /// наценка торговца (`shops.json` → `markup`).
    pub(super) async fn shop_buyback(&mut self, env: &Envelope, seq: u32) -> Vec<Out> {
        if let Some(err) = self.require_auth(seq) {
            return vec![err];
        }
        let Ok(cmd) = Self::payload_of::<ShopBuyback>(env, seq) else {
            return vec![Self::err(seq, ErrorCode::Internal, "некорректный payload")];
        };
        let char_id = match self.require_char_id(seq) {
            Ok(id) => id,
            Err(out) => return vec![out],
        };
        let entity = match self.require_npc(seq, &cmd.entity_id).await {
            Ok(entity) => entity,
            Err(out) => return vec![out],
        };
        let Some(shop) = self.state.content().shops.get(&entity.id).cloned() else {
            return vec![Self::err(seq, ErrorCode::TargetGone, "нет магазина")];
        };
        let pool = &self.state.pool;
        let lots = match db::buyback::list(pool, &char_id, &entity.id).await {
            Ok(rows) => rows,
            Err(e) => {
                warn!("shop.buyback (лоты): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
        };
        let Some(lot) = lots.into_iter().find(|lot| lot.id == cmd.lot_id) else {
            return vec![Self::err(seq, ErrorCode::ItemGone, "лот уже выкуплен")];
        };
        let Some(def_id) = lot
            .item
            .get("def_id")
            .and_then(|v| v.as_str())
            .map(str::to_string)
        else {
            return vec![Self::err(seq, ErrorCode::ItemGone, "нет предмета")];
        };
        let def = match db::items::def(pool, &def_id).await {
            Ok(Some(def)) => def,
            _ => return vec![Self::err(seq, ErrorCode::ItemGone, "нет предмета")],
        };
        let price = crate::shops::buyback_price(lot.paid, shop.markup);
        if !db::items::has_space(
            pool,
            &char_id,
            i64::from(self.state.config.gameplay.inventory.slots),
        )
        .await
        .unwrap_or(false)
        {
            return vec![Self::err(
                seq,
                ErrorCode::InventoryFull,
                "инвентарь заполнен",
            )];
        }
        let saved = buyback_item_row(&lot.item, &def_id, &lot.id);
        let currency_def = match db::items::def(pool, &lot.currency).await {
            Ok(Some(def)) => def,
            _ => {
                return vec![Self::err(
                    seq,
                    ErrorCode::Internal,
                    "нет определения валюты",
                )]
            }
        };
        let (money_events, row) = {
            let mut tx = match pool.begin().await {
                Ok(tx) => tx,
                Err(e) => {
                    warn!("shop.buyback (tx): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            };
            let changes =
                match db::items::consume_by_def_tx(&mut tx, &char_id, &lot.currency, price).await {
                    Ok(Some(changes)) => changes,
                    Ok(None) => {
                        return vec![Self::err(
                            seq,
                            ErrorCode::NotEnoughMoney,
                            format!("не хватает {}: {price}", currency_def.name),
                        )];
                    }
                    Err(e) => {
                        warn!("shop.buyback (валюта): {e}");
                        return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                    }
                };
            let restored = db::items::insert_restored_tx(
                &mut tx,
                &char_id,
                &def_id,
                i64::from(saved.qty),
                saved.upgrade,
                saved.personal,
                saved.owner.as_deref(),
                &saved.history,
                &saved.sockets,
                saved.bonuses.as_ref(),
            )
            .await;
            let row = match restored {
                Ok(row) => row,
                Err(e) => {
                    warn!("shop.buyback (выдача): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            };
            match db::buyback::remove_tx(&mut tx, &lot.id, &char_id, &entity.id).await {
                Ok(true) => {}
                Ok(false) => return vec![Self::err(seq, ErrorCode::ItemGone, "лот уже выкуплен")],
                Err(e) => {
                    warn!("shop.buyback (лот): {e}");
                    return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
                }
            }
            if let Err(e) = tx.commit().await {
                warn!("shop.buyback (commit): {e}");
                return vec![Self::err(seq, ErrorCode::Internal, "внутренняя ошибка")];
            }
            (Self::money_events(changes), row)
        };
        // M82: выкуп — «Вы выкупили N имя за K валюта».
        {
            let world = self.state.world.lock().expect("мир");
            crate::journal::to_char(
                &world,
                &char_id,
                crate::shops::buyback_line(
                    i64::from(saved.qty),
                    &def.name,
                    price,
                    &currency_def.name,
                ),
            );
        }
        let mut outs = vec![Self::ack_payload(
            seq,
            &serde_json::json!({ "price": price, "lot_id": lot.id }),
        )];
        outs.extend(money_events);
        outs.push(out_event(
            names::EVT_ITEM_ADDED,
            None,
            serde_json::to_value(ItemAdded {
                item: crate::shops::marked_item(&row, &def, "buyback"),
            })
            .unwrap_or_default(),
        ));
        outs
    }
}

/// M70b: состояние лота выкупа → `ItemRow` (снапшот и возврат предмета).
fn buyback_item_row(item: &serde_json::Value, def_id: &str, lot_id: &str) -> db::items::ItemRow {
    let qty = item["qty"]
        .as_i64()
        .unwrap_or(1)
        .clamp(1, i64::from(i32::MAX));
    db::items::ItemRow {
        uid: format!("buyback:{lot_id}"),
        def_id: def_id.to_string(),
        qty: qty as i32,
        upgrade: item["upgrade"].as_i64().unwrap_or(0) as i32,
        personal: item["personal"].as_bool().unwrap_or(false),
        owner: item["owner"].as_str().map(str::to_string),
        history: item
            .get("history")
            .cloned()
            .unwrap_or_else(|| serde_json::json!([])),
        equipped_slot: None,
        sockets: item
            .get("sockets")
            .cloned()
            .unwrap_or_else(|| serde_json::json!([])),
        bonuses: item.get("bonuses").cloned().filter(|v| !v.is_null()),
        container: "backpack".into(),
        slot_index: None,
    }
}

/// M85: если покупка не состоялась — вернуть зарезервированные партии.
impl Session {
    async fn shop_give_back(&self, npc_id: &str, def_id: &str, qty: i64) {
        let dirty = {
            let mut world = self.state.world.lock().expect("мир");
            world.shop_restore(npc_id, def_id, qty);
            world.take_shop_dirty()
        };
        crate::db::shop::save_quiet(&self.state.pool, dirty).await;
    }
}

/// M18/F40: виртуальная строка товара — снапшот для карточки в витрине.
fn virtual_shop_row(def: &db::items::ItemDefRow, unit: i64) -> db::items::ItemRow {
    db::items::ItemRow {
        uid: format!("shop:{}", def.id),
        def_id: def.id.clone(),
        qty: crate::db::items::qty_i32(unit),
        upgrade: 0,
        personal: false,
        owner: None,
        history: serde_json::json!([]),
        equipped_slot: None,
        sockets: serde_json::json!([]),
        container: "backpack".into(),
        slot_index: None,
        bonuses: def.bonuses.clone(),
    }
}
