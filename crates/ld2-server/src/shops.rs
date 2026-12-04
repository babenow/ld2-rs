//! M18/F39: **торговый магазин NPC** — контент `content/shops.json`
//! (наценка торговца + валютные вкладки с товарами), загрузка в память
//! при старте и чистые функции цены: база `gold_value` предмета ×
//! наценка сервера (конфиг) × наценка торговца (контент) × скидка
//! (аккаунт + навыки, bp с потолком), минимум 1; конвертация в валюту
//! вкладки по `rate`.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::content::ContentError;

/// Корень `content/shops.json` (по образцу прочих файлов каталога).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ShopsRoot {
    #[serde(default)]
    pub npcs: Vec<ShopNpc>,
}

/// Магазин одного NPC.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ShopNpc {
    pub id: String,
    /// Наценка торговца (1.15 = +15% к базовой цене предмета).
    pub markup: f64,
    /// M70: интервал обновления ассортимента, секунды.
    #[serde(default = "crate::shops::default_restock_s")]
    pub restock_s: u64,
    /// M70: разброс количества партий товара `def_id -> [min, max]`.
    #[serde(default)]
    pub stock: HashMap<String, [i64; 2]>,
    /// M83: категории скупки и доля цены покупки (`potion -> 0.95`);
    /// пусто — скупает всё по общей ставке.
    #[serde(default)]
    pub buys: HashMap<String, f64>,
    /// Валютные вкладки: чем и за что торгует.
    #[serde(default)]
    pub currencies: Vec<ShopCurrency>,
}

/// Валютная вкладка магазина.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ShopCurrency {
    /// `def_id` валюты (напр. `gold_coin`, `gem_str`).
    pub currency: String,
    /// Сколько единиц валюты за золотой эквивалент (gold_coin → 1.0;
    /// самоцветы → дробь, если золото дороже).
    #[serde(default = "default_rate")]
    pub rate: f64,
    /// `def_id` товаров этой вкладки.
    #[serde(default)]
    pub items: Vec<String>,
}

fn default_rate() -> f64 {
    1.0
}

/// M70: респавн магазина по умолчанию — 10 минут.
pub fn default_restock_s() -> u64 {
    600
}

/// M18/F39: цена покупки в золотом эквиваленте: база × наценка сервера
/// × наценка торговца × (1 − скидка bp с потолком); минимум 1.
/// Эпсилон перед floor гасит ошибку представления (180 × 1.15 =
/// 206.999… → 207). Чистая функция (юнит-тесты).
pub fn buy_price_gold(
    base: i64,
    server_markup: f64,
    npc_markup: f64,
    discount_bp: i64,
    max_discount_bp: i64,
) -> i64 {
    let discount = discount_bp.clamp(0, max_discount_bp).max(0) as f64 / 10_000.0;
    let price = base as f64 * server_markup * npc_markup * (1.0 - discount);
    (price + 1e-9).floor().max(1.0) as i64
}

/// M18/F39: конвертация золотого эквивалента в валюту вкладки
/// (`rate` — единиц валюты за золото); минимум 1.
pub fn price_in_currency(price_gold: i64, rate: f64) -> i64 {
    ((price_gold as f64) * rate).round().max(1.0) as i64
}

/// M70b: цена выкупа — полученное при продаже × наценка торговца.
pub fn buyback_price(paid: i64, markup: f64) -> i64 {
    let markup = if markup.is_finite() {
        markup.max(1.0)
    } else {
        1.0
    };
    ((paid as f64 * markup).round() as i64).max(1)
}

/// M69: золото, которое торговец платит за предмет, — доля
/// `gold_value` (`sell_ratio` 0..=1); минимум 1 за предмет с ценой > 0.
pub fn sell_price_gold(buy_price: i64, sell_ratio: f64) -> i64 {
    if buy_price <= 0 {
        return 0;
    }
    let ratio = sell_ratio.clamp(0.0, 1.0);
    (buy_price as f64 * ratio).floor().max(1.0) as i64
}

/// M83: торговец не скупает эту категорию (сообщение `shop.sell`).
pub const NOT_BOUGHT: &str = "торговец не покупает такие предметы";

/// M83: цена продажи за штуку или `None`, если торговец не скупает категорию.
pub fn sell_unit_for(
    cfg: &crate::config::ShopSection,
    shop: &ShopNpc,
    def: &crate::db::items::ItemDefRow,
) -> Option<i64> {
    let category = ld2_protocol::trade::trade_category(&def.item_type);
    let ratio = sell_ratio_for(shop, category, cfg.sell_ratio)?;
    Some(sell_unit_gold(cfg, shop.markup, def.gold_value, ratio))
}

/// M83: цена продажи с проверкой; `Err` — текст отказа `shop.sell`.
pub fn sell_price_checked(
    cfg: &crate::config::ShopSection,
    shop: &ShopNpc,
    def: &crate::db::items::ItemDefRow,
) -> Result<i64, &'static str> {
    let unit = sell_unit_for(cfg, shop, def).ok_or(NOT_BOUGHT)?;
    if unit <= 0 {
        return Err("этот предмет не покупают");
    }
    Ok(unit)
}

/// M83: доля продажи категории у торговца (`None` — не скупает).
pub fn sell_ratio_for(shop: &ShopNpc, category: &str, default_ratio: f64) -> Option<f64> {
    match shop.buys.get(category) {
        Some(ratio) => Some(*ratio),
        None if shop.buys.is_empty() => Some(default_ratio),
        None => None,
    }
}

/// M70e/M83: цена продажи за штуку с учётом наценки торговца и доли
/// категории (не выше базовой цены покупки).
pub fn sell_unit_gold(
    cfg: &crate::config::ShopSection,
    npc_markup: f64,
    gold_value: i32,
    ratio: f64,
) -> i64 {
    let buy = buy_price_gold(
        i64::from(gold_value),
        cfg.server_markup,
        npc_markup,
        0,
        cfg.max_discount_bp,
    );
    sell_price_gold(buy, ratio)
}

/// M70e/M83: цена продажи за штуку по каждому `def_id` в валюте с курсом
/// `rate`; для торговца с `buys` — только его категории и по своей доле,
/// иначе общая `sell_ratio`. Нулевые цены не включаются.
pub async fn sell_prices(
    pool: &sqlx::PgPool,
    cfg: &crate::config::ShopSection,
    shop: &ShopNpc,
    rate: f64,
) -> std::collections::HashMap<String, i64> {
    let mut out = std::collections::HashMap::new();
    let rows: Vec<(String, i32, String)> =
        match sqlx::query_as("SELECT id, gold_value, item_type FROM item_defs")
            .fetch_all(pool)
            .await
        {
            Ok(rows) => rows,
            Err(e) => {
                tracing::warn!("shop.list (цены продажи): {e}");
                return out;
            }
        };
    for (def_id, gold_value, item_type) in rows {
        let category = ld2_protocol::trade::trade_category(&item_type);
        let ratio = match shop.buys.get(category) {
            Some(ratio) => *ratio,
            None if shop.buys.is_empty() => cfg.sell_ratio,
            None => continue,
        };
        let buy = buy_price_gold(
            i64::from(gold_value),
            cfg.server_markup,
            shop.markup,
            0,
            cfg.max_discount_bp,
        );
        let unit = price_in_currency(sell_price_gold(buy, ratio), rate);
        if unit > 0 {
            out.insert(def_id, unit);
        }
    }
    out
}

/// Скидка навыков в bp: Σ(rank × множитель_за_ранг × 10 000) —
/// множители из `[gameplay.shop].skill_discounts` (напр. haggle 0.02
/// = 2% за ранг). Чистая функция (юнит-тесты).
pub fn skill_discount_bp(
    skill_discounts: &HashMap<String, f64>,
    ranks: &HashMap<String, i64>,
) -> i64 {
    skill_discounts
        .iter()
        .map(|(skill, per_rank)| {
            let rank = ranks.get(skill).copied().unwrap_or(0).max(0);
            (*per_rank * 10_000.0 * rank as f64) as i64
        })
        .sum()
}

/// Загрузка `shops.json`: файла нет → пусто (магазины опциональны),
/// сломанный JSON → ошибка (в `AppState::new` — warn + пусто;
/// валидность ловят контент-тесты в CI).
pub fn load(dir: &Path) -> Result<HashMap<String, ShopNpc>, ContentError> {
    let path = dir.join("shops.json");
    if !path.exists() {
        return Ok(HashMap::new());
    }
    let raw = std::fs::read_to_string(&path).map_err(|e| ContentError::Io(path.clone(), e))?;
    let root: ShopsRoot = serde_json::from_str(&raw).map_err(|e| ContentError::Json(path, e))?;
    Ok(root
        .npcs
        .into_iter()
        .map(|shop| (shop.id.clone(), shop))
        .collect())
}

/// M72: снапшот предмета из магазина с меткой `extra.shop`
/// (`buy`/`sell`) — клиент по ней не дублирует строку журнала.
pub(crate) fn marked_item(
    row: &crate::db::items::ItemRow,
    def: &crate::db::items::ItemDefRow,
    kind: &str,
) -> ld2_protocol::types::ItemSnapshot {
    let mut item = crate::session::rules::item_snapshot(row, def);
    item.extra.insert(
        "shop".to_string(),
        serde_json::Value::String(kind.to_string()),
    );
    item
}

/// M72: событие выдачи помеченного предмета — патч стака либо добавление.
pub(crate) fn marked_item_event(
    row: &crate::db::items::ItemRow,
    def: &crate::db::items::ItemDefRow,
    kind: &str,
    stacked: bool,
) -> crate::session::Out {
    use ld2_protocol::evt::{ItemAdded, ItemState};
    let item = marked_item(row, def, kind);
    let (name, payload) = if stacked {
        let mut patch = serde_json::Map::new();
        patch.insert(
            "item".into(),
            serde_json::to_value(&item).unwrap_or_default(),
        );
        (
            ld2_protocol::names::EVT_ITEM_STATE,
            serde_json::to_value(ItemState {
                uid: row.uid.clone(),
                patch,
            }),
        )
    } else {
        (
            ld2_protocol::names::EVT_ITEM_ADDED,
            serde_json::to_value(ItemAdded { item }),
        )
    };
    crate::session::out_event(name, None, payload.unwrap_or_default())
}

/// M72: строка журнала покупки.
pub(crate) fn buy_line(unit_qty: i64, item: &str, total: i64, currency: &str) -> String {
    format!("Вы купили {unit_qty} {item} за {total} {currency}")
}

/// M82: строка журнала выкупа.
pub(crate) fn buyback_line(qty: i64, item: &str, total: i64, currency: &str) -> String {
    format!("Вы выкупили {qty} {item} за {total} {currency}")
}

/// M72: строка журнала продажи.
pub(crate) fn sell_line(qty: i64, item: &str, total: i64, currency: &str) -> String {
    format!("Вы продали {qty} {item} за {total} {currency}")
}

/// M24: снимок админского оверлея магазина — надстройки и удалённые строки.
/// Снимается под блокировкой мира, до async-запросов витрины.
pub(crate) fn shop_overlay(
    world: &crate::world::World,
    npc_id: &str,
    shop: &ShopNpc,
) -> (
    Vec<Option<String>>,
    std::collections::HashSet<(usize, usize)>,
) {
    let mut removed = std::collections::HashSet::new();
    for (tab, currency) in shop.currencies.iter().enumerate() {
        for idx in 0..currency.items.len() {
            if world.shop_content_removed(npc_id, tab, idx) {
                removed.insert((tab, idx));
            }
        }
    }
    (world.shop_extra(npc_id), removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M18/F39: формула цены — наценки умножаются, скидка bp с
    /// потолком, минимум 1.
    #[test]
    fn price_applies_markups_and_capped_discount() {
        // База 100: наценки 1.1 (сервер) × 1.15 (торговец) → 126.5 → 126.
        assert_eq!(buy_price_gold(100, 1.1, 1.15, 0, 5000), 126);
        // Скидка 10% (1000 bp) → 126 × 0.9 = 113.4 → 113.
        assert_eq!(buy_price_gold(100, 1.1, 1.15, 1000, 5000), 113);
        // Потолок скидки: 80% требуют, потолок 30% (3000 bp).
        assert_eq!(buy_price_gold(100, 1.0, 1.0, 8000, 3000), 70);
        // Отрицательная/нулевая скидка не поднимает цену.
        assert_eq!(buy_price_gold(100, 1.0, 1.0, -500, 5000), 100);
        // Крошечная база × скидка 100% потолком 100% → минимум 1.
        assert_eq!(buy_price_gold(1, 1.0, 1.0, 10_000, 10_000), 1);
        // Без наценок — ровно база.
        assert_eq!(buy_price_gold(42, 1.0, 1.0, 0, 5000), 42);
        // Регрессия IEEE: 180 × 1.15 = 206.999… → 207 (эпсилон).
        assert_eq!(buy_price_gold(180, 1.0, 1.15, 0, 5000), 207);
    }

    /// M18/F39: конвертация валюты — rate, округление, минимум 1.
    #[test]
    fn currency_rate_converts_and_keeps_minimum() {
        assert_eq!(price_in_currency(100, 1.0), 100);
        // Золото дороже самоцвета: 100г → 2 самоцвета (rate 0.02).
        assert_eq!(price_in_currency(100, 0.02), 2);
        assert_eq!(price_in_currency(10, 0.04), 1);
        // Дробная цена валюты не опускается ниже 1.
        assert_eq!(price_in_currency(1, 0.01), 1);
    }

    /// M70b: наценка торговца на выкуп — множитель к полученной сумме.
    #[test]
    fn buyback_price_applies_npc_markup() {
        assert_eq!(buyback_price(60, 1.15), 69);
        assert_eq!(buyback_price(12, 1.1), 13);
        assert_eq!(buyback_price(1, 1.05), 1);
        assert_eq!(buyback_price(0, 1.15), 1, "минимум 1");
        assert_eq!(buyback_price(60, 0.5), 60, "наценка не ниже 1.0");
    }

    /// M69/M70e: продажа — 80% цены покупки, минимум 1; цена 0 — не покупают.
    #[test]
    fn sell_price_is_eighty_percent_and_never_free() {
        assert_eq!(sell_price_gold(120, 0.8), 96);
        // 25 × 0.8 = 20 (floor).
        assert_eq!(sell_price_gold(25, 0.8), 20);
        // Минимум 1 за предмет с положительной ценой.
        assert_eq!(sell_price_gold(1, 0.8), 1);
        // Полная цена и бесплатный выкуп.
        assert_eq!(sell_price_gold(80, 1.0), 80);
        assert_eq!(sell_price_gold(80, 0.0), 1);
        // Нулевая цена — торговец не покупает.
        assert_eq!(sell_price_gold(0, 0.8), 0);
    }

    /// M18/F39: скидка навыков — bp за ранг по каждому навыку из
    /// конфига, только изученные ранги.
    #[test]
    fn skill_discount_sums_learned_ranks() {
        let mut cfg = HashMap::new();
        cfg.insert("haggle".to_string(), 0.02); // 2% за ранг
        cfg.insert("lore".to_string(), 0.01); // 1% за ранг
        let mut ranks = HashMap::new();
        ranks.insert("haggle".to_string(), 3i64); // 6%
        ranks.insert("lore".to_string(), 0i64); // не изучен
                                                // 3 × 0.02 × 10000 = 600 bp.
        assert_eq!(skill_discount_bp(&cfg, &ranks), 600);
        ranks.insert("lore".to_string(), 2i64); // +200 bp
        assert_eq!(skill_discount_bp(&cfg, &ranks), 800);
        // Незнакомый навык ранга 0 даёт 0.
        let empty = HashMap::new();
        assert_eq!(skill_discount_bp(&empty, &ranks), 0);
    }
}
