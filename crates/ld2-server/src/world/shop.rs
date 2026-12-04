//! M70: склад торговцев — остатки партий товара и респавн.
//!
//! Остатки задаются у торговца (`shops.json`: `restock_s`, `stock`),
//! при обновлении количество каждой партии — случайное из `[min, max]`.
//! Обновление ленивое: склад пересобирается при первом обращении после
//! `restock_at` (открытие магазина, покупка/продажа, тик магазина).
//! M75: таймер и остатки общие на весь сервер и хранятся в PostgreSQL —
//! перезапуск процесса не начинает отсчёт заново.

use std::collections::HashMap;

use crate::time::now_ms;

use super::World;

impl World {
    /// M70: применить настройки респавна из контента (старт и hot reload).
    pub fn set_shop_configs(&mut self, shops: &HashMap<String, crate::shops::ShopNpc>) {
        self.set_shop_configs_with(shops, &HashMap::new());
    }

    /// M75: то же, но с восстановлением складов из БД (старт сервера).
    /// Сохранённые таймер и остатки важнее свежего сида: уже живой
    /// склад не пересобирается, недостающие (новые торговцы) — роллятся.
    pub fn set_shop_configs_with(
        &mut self,
        shops: &HashMap<String, crate::shops::ShopNpc>,
        loaded: &HashMap<String, (i64, HashMap<String, i64>)>,
    ) {
        self.shop_configs.clear();
        for (id, npc) in shops {
            self.shop_configs
                .insert(id.clone(), (npc.restock_s, npc.stock.clone()));
        }
        for (id, (at, items)) in loaded {
            if self.shop_configs.contains_key(id) && !self.shop_state.contains_key(id) {
                self.shop_state.insert(id.clone(), (*at, items.clone()));
            }
        }
        let now = now_ms();
        let ids: Vec<String> = self.shop_configs.keys().cloned().collect();
        for id in ids {
            if !self.shop_state.contains_key(&id) {
                self.restock_shop_state(&id, now);
            }
        }
        let configs = &self.shop_configs;
        self.shop_state.retain(|id, _| configs.contains_key(id));
    }

    /// M70: остатки склада — (сек до респавна, партии, был респавн).
    pub fn shop_stock(&mut self, npc_id: &str, now: i64) -> (i64, HashMap<String, i64>, bool) {
        let due = match self.shop_state.get(npc_id) {
            Some((at, _)) => now >= *at,
            None => true,
        };
        let restocked = due && self.restock_shop_state(npc_id, now);
        let Some((at, items)) = self.shop_state.get(npc_id) else {
            return (0, HashMap::new(), false);
        };
        let left_ms = at.saturating_sub(now).max(0);
        ((left_ms + 999) / 1000, items.clone(), restocked)
    }

    /// M75: точный момент следующего респавна склада (epoch, мс).
    pub fn shop_restock_at(&self, npc_id: &str) -> i64 {
        self.shop_state.get(npc_id).map_or(0, |(at, _)| *at)
    }

    /// M73: полный период респавна торговца, сек (0 — нет склада).
    pub fn shop_restock_s(&self, npc_id: &str) -> i64 {
        self.shop_configs
            .get(npc_id)
            .map_or(0, |(period, _)| i64::try_from(*period).unwrap_or(0))
    }

    /// M79: серверный тик — обновляет склады с истёкшим таймером, не
    /// дожидаясь визита игрока (общий график на весь сервер).
    pub fn shop_restock_tick(&mut self, now: i64) -> usize {
        let ids: Vec<String> = self.shop_configs.keys().cloned().collect();
        let mut rolled = 0;
        for id in ids {
            let at = self.shop_state.get(&id).map(|(at, _)| *at).unwrap_or(0);
            if at <= now && self.restock_shop_state(&id, now) {
                rolled += 1;
            }
        }
        rolled
    }

    /// M70: списать партии товара; `false` — не хватило остатка.
    pub fn shop_take(&mut self, npc_id: &str, def_id: &str, qty: i64) -> bool {
        let Some((_, items)) = self.shop_state.get_mut(npc_id) else {
            return false;
        };
        let have = items.get(def_id).copied().unwrap_or(0);
        if qty < 1 || have < qty {
            return false;
        }
        items.insert(def_id.to_string(), have - qty);
        self.shop_dirty.insert(npc_id.to_string());
        true
    }

    /// M85: вернуть ранее зарезервированную партию (покупка не удалась).
    pub fn shop_restore(&mut self, npc_id: &str, def_id: &str, qty: i64) {
        if let Some((_, items)) = self.shop_state.get_mut(npc_id) {
            let have = items.get(def_id).copied().unwrap_or(0);
            items.insert(def_id.to_string(), have + qty.max(0));
            self.shop_dirty.insert(npc_id.to_string());
        }
    }

    /// M75: забрать изменённые склады для сохранения в БД.
    pub fn take_shop_dirty(&mut self) -> Vec<(String, i64, HashMap<String, i64>)> {
        let ids: Vec<String> = self.shop_dirty.drain().collect();
        ids.into_iter()
            .filter_map(|id| {
                self.shop_state
                    .get(&id)
                    .map(|(at, items)| (id.clone(), *at, items.clone()))
            })
            .collect()
    }

    /// M70: торговец с товаром (склад может и не быть — вкладки цен).
    pub fn shop_has(&self, def_id: &str) -> bool {
        self.shop_configs
            .values()
            .any(|(_, stock)| stock.contains_key(def_id))
    }

    /// M70: пересобрать склад и записать момент следующего респавна.
    fn restock_shop_state(&mut self, npc_id: &str, now: i64) -> bool {
        let Some((restock_s, ranges)) = self.shop_configs.get(npc_id).cloned() else {
            return false;
        };
        let at = now + restock_s as i64 * 1000;
        let mut items = HashMap::with_capacity(ranges.len());
        for (def_id, [min, max]) in &ranges {
            let lo = (*min).max(1);
            let hi = (*max).max(lo);
            let span = hi - lo + 1;
            // Свой хеш, а не общий ГПСЧ: склад не сдвигает боевые броски.
            items.insert(def_id.clone(), lo + (stock_roll(npc_id, def_id, at) % span));
        }
        self.shop_state.insert(npc_id.to_string(), (at, items));
        self.shop_dirty.insert(npc_id.to_string());
        true
    }
}

/// M70: стабильный «случайный» остаток от (торговец, товар, цикл респавна).
fn stock_roll(npc_id: &str, def_id: &str, cycle: i64) -> i64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    npc_id.hash(&mut hasher);
    def_id.hash(&mut hasher);
    cycle.hash(&mut hasher);
    (hasher.finish() % 1_000_000) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn npc(stock: &[(&str, [i64; 2])], restock_s: u64) -> crate::shops::ShopNpc {
        crate::shops::ShopNpc {
            id: "npc_test".into(),
            markup: 1.0,
            restock_s,
            stock: stock.iter().map(|(id, r)| (id.to_string(), *r)).collect(),
            buys: HashMap::new(),
            currencies: Vec::new(),
        }
    }

    #[test]
    fn restock_builds_stock_in_range_and_decrements() {
        let mut world = World::default();
        world.seed_rng(Some(7));
        let mut shops = HashMap::new();
        shops.insert("npc_test".into(), npc(&[("potion_heal", [2, 5])], 60));
        world.set_shop_configs(&shops);
        let now = now_ms();
        let (left, items, restocked) = world.shop_stock("npc_test", now);
        assert!(!restocked, "склад открыт при настройке, а не по обращению");
        assert!((1..=60).contains(&left), "секунды до респавна: {left}");
        let stock = items["potion_heal"];
        assert!((2..=5).contains(&stock), "остаток в диапазоне: {stock}");
        assert!(world.shop_take("npc_test", "potion_heal", stock));
        assert!(!world.shop_take("npc_test", "potion_heal", 1));
        let (_, items, again) = world.shop_stock("npc_test", now);
        assert_eq!(items["potion_heal"], 0, "товар закончился");
        assert!(!again, "респавн ещё не наступил");
    }

    /// M75: загруженный из БД склад не пересобирается при старте —
    /// таймер и остатки продолжаются с сохранённого момента.
    #[test]
    fn loaded_stock_keeps_timer_and_items() {
        let mut world = World::default();
        let mut shops = HashMap::new();
        shops.insert("npc_test".into(), npc(&[("potion_heal", [2, 5])], 600));
        let at = now_ms() + 123_000;
        let mut items = HashMap::new();
        items.insert("potion_heal".to_string(), 2);
        let mut loaded = HashMap::new();
        loaded.insert("npc_test".to_string(), (at, items));
        world.set_shop_configs_with(&shops, &loaded);
        let (left, items, restocked) = world.shop_stock("npc_test", now_ms());
        assert!(!restocked, "восстановленный склад уже открыт");
        assert_eq!(items["potion_heal"], 2, "остатки из БД");
        assert!((122..=123).contains(&left), "таймер продолжается: {left}");
        assert!(world.take_shop_dirty().is_empty(), "чужой склад не менялся");
        assert!(world.shop_take("npc_test", "potion_heal", 1));
        let dirty = world.take_shop_dirty();
        assert_eq!(dirty.len(), 1, "покупка помечена к сохранению");
        assert_eq!(dirty[0].2["potion_heal"], 1, "сохраняется новый остаток");
    }

    #[test]
    fn expired_stock_regenerates() {
        let mut world = World::default();
        world.seed_rng(Some(11));
        let mut shops = HashMap::new();
        shops.insert("npc_test".into(), npc(&[("arrow", [1, 1])], 10));
        world.set_shop_configs(&shops);
        let now = now_ms();
        world.shop_stock("npc_test", now);
        assert!(world.shop_take("npc_test", "arrow", 1));
        let (_, items, restocked) = world.shop_stock("npc_test", now + 11_000);
        assert!(restocked, "таймер истёк — склад обновлён");
        assert_eq!(items["arrow"], 1, "ровно одна партия снова в наличии");
    }
}
